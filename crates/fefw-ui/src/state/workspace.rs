//! Central AppState, workspace stores, and reactive projections.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use tracing::{error, warn};

use crate::application::history::HistoryStore;
use crate::application::workspace::{
    DiscardScope, DocumentBuffer, EditIntent, EditResult, EditorIntent, EditorOutcome, FieldId,
    FileId, FileSnapshot, NumericBatchOutcome, NumericField, OpaqueRecordId, OpenJob,
    OpenedWorkspace, StructureChangeInfo, WorkspaceActionError, WorkspaceApplication, project_file,
};
use fefw_assets::CatalogResolver;
use fefw_core::domain::SaveFile;
use fefw_core::domain::convoy_topology::ConvoyTopology;
use fefw_core::error::SaveError;

use crate::config::AppConfig;
use crate::i18n::UiI18n;
use crate::paths::AppPaths;
use crate::state::drafts::{DraftLocateTarget, DraftTable};
use crate::state::history::HistoryViewState;
use crate::state::lifetime::AppLifetimeGuard;
use crate::theme::ThemeMode;

pub const NO_UI_LOCALES_MESSAGE: &str =
    "No UI locale packs found. Check the locales/ directory or set FEFW_LOCALES_DIR.";

/// Central state container for the FEFW Save Editor application.
pub struct AppState {
    pub(super) workspace: Option<WorkspaceApplication>,
    pub history_repo: Option<HistoryStore>,
    pub current_file_id: Option<FileId>,

    pub drafts: DraftTable,
    pub history_view: HistoryViewState,

    pub(crate) startup_error: Option<String>,
    /// The workspace operation currently holding the disk/history path, if any.
    ///
    /// Save, restore and open mutate the same files, history database and pending marker, so
    /// they run one at a time. A second request while one is in flight is refused with a
    /// visible busy status instead of racing the first one's plan.
    pub busy_operation: Rc<Cell<Option<WorkspaceOperation>>>,
    pub i18n: Arc<UiI18n>,
    pub catalog: CatalogResolver,
    pub(super) catalog_root: Option<PathBuf>,
    pub current_language: String,
    pub theme_mode: Cell<ThemeMode>,
    pub config: AppConfig,
    pub config_save_error: Option<String>,
    pub language_pair_error: Option<String>,
    /// Why file logging is unavailable, when initialization failed.
    pub log_error: Option<String>,
    pub pending_locate: Option<DraftLocateTarget>,
    /// Where this app keeps its configuration and history.
    ///
    /// Captured when the state is built so a running app never reads the process environment
    /// again: one process can host several apps, each with its own directory, which is what
    /// lets the integration tests run in parallel.
    paths: AppPaths,

    pub selected_unit_idx: usize,
    // Rust drops fields in declaration order. Release embedded host storage only after
    // the session, history database and other state above have closed their resources.
    pub(crate) lifetime_guard: Option<AppLifetimeGuard>,
}

/// A long-running workspace operation that must not overlap another.
///
/// Open, save, restore, export and history delete all own the workspace for their whole
/// duration, including the blocking-worker leg: a delete collects unreferenced history
/// objects, so it must never run while a save or restore is staging new ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceOperation {
    Open,
    Save,
    Restore,
    Export,
    Delete,
}

impl WorkspaceOperation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Save => "save",
            Self::Restore => "restore",
            Self::Export => "export",
            Self::Delete => "delete",
        }
    }
}

impl AppState {
    /// The localized "another operation owns the workspace" message, when one does.
    fn busy_message(&self) -> Option<String> {
        self.busy_operation.get().map(|busy| {
            self.t("status.operation_busy")
                .replace("{operation}", busy.as_str())
        })
    }

    /// Refuses an application mutation while another operation owns the disk/history.
    ///
    /// A save freezes the application revision and builds its plan from the accepted
    /// baseline; an edit or discard in that window would reject the committed
    /// completion and leave the baseline behind the bytes on disk.
    pub(crate) fn refuse_when_busy(&self) -> Result<(), String> {
        self.busy_message().map_or(Ok(()), Err)
    }

    /// Claims the workspace for `operation`, or reports the owner in the status strip.
    ///
    /// Every adapter must pair this with [`Self::end_operation`] on each completion path,
    /// including a worker failure: a guard left set refuses every later save and open.
    pub fn begin_operation(&mut self, operation: WorkspaceOperation) -> Result<(), String> {
        match self.busy_message() {
            Some(message) => Err(message),
            None => {
                self.busy_operation.set(Some(operation));
                Ok(())
            }
        }
    }

    /// Releases the workspace after the operation's completion is installed.
    pub fn end_operation(&self) {
        self.busy_operation.set(None);
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        Self::new_in(AppPaths::discover().into_root())
    }

    /// Builds the state for an app that keeps its files in `app_dir`.
    pub fn new_in(app_dir: PathBuf) -> Self {
        Self::new_in_with_catalog(app_dir, None)
    }

    /// Builds isolated application state using a fixed optional game-catalog directory.
    pub fn new_in_with_catalog(app_dir: PathBuf, catalog_root: Option<PathBuf>) -> Self {
        let paths = AppPaths::new(app_dir);
        let config = AppConfig::load_from(&paths.config_file());
        let i18n = Arc::new(UiI18n::new());
        let mut startup_error = if i18n.list_locales().is_empty() {
            Some(NO_UI_LOCALES_MESSAGE.to_string())
        } else {
            None
        };
        if let Some(requested) = config.current_language.as_deref()
            && !i18n.set_locale(requested)
        {
            warn!(locale = requested, "configured UI locale is unavailable");
            startup_error = Some(i18n.t("status.language_switch_failed").to_string());
        }
        let current_language = i18n.current_locale();

        let mut catalog = CatalogResolver::new();
        if let Some(locale) = i18n.active_locale()
            && let Err(error) = match &catalog_root {
                Some(root) => catalog.load_language(root, locale.catalog_code()),
                None => catalog.load_active_language(locale.catalog_code()),
            }
        {
            warn!(
                locale = %locale.code,
                catalog = locale.catalog_code(),
                error = %error,
                "failed to load the initial language catalog"
            );
            startup_error = Some(i18n.t("status.language_catalog_failed").to_string());
        }

        let theme_mode = config
            .theme_mode
            .as_deref()
            .and_then(ThemeMode::from_config)
            .unwrap_or_default();

        Self {
            workspace: None,
            history_repo: None,
            current_file_id: None,

            drafts: DraftTable::new(),
            history_view: HistoryViewState::default(),

            startup_error,
            busy_operation: Rc::new(Cell::new(None)),
            i18n,
            catalog,
            catalog_root,
            current_language,
            theme_mode: Cell::new(theme_mode),
            config,
            config_save_error: None,
            language_pair_error: None,
            log_error: None,
            pending_locate: None,
            paths,

            selected_unit_idx: 0,
            lifetime_guard: None,
        }
    }

    pub(super) fn history_dir(&self) -> PathBuf {
        self.paths.history_dir()
    }

    /// The active log file, always derived from this app's own root.
    pub fn log_file(&self) -> PathBuf {
        self.paths.log_file()
    }

    /// Persists the current preferences into the app's own directory.
    pub fn save_config(&mut self) -> Result<(), String> {
        let result = self.config.save_to(&self.paths.config_file());
        self.config_save_error = result.as_ref().err().cloned();
        result
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode) {
        self.theme_mode.replace(mode);
        self.config.theme_mode = Some(mode.config_value().to_string());
        let _ = self.save_config();
    }

    pub fn t(&self, key: &str) -> String {
        self.i18n.t(key).to_string()
    }

    pub fn is_dirty(&self) -> bool {
        self.workspace
            .as_ref()
            .is_some_and(WorkspaceApplication::has_pending_changes)
            || !self.drafts.is_empty()
    }

    /// Borrows the active workspace application for read-only projection.
    #[must_use]
    pub fn workspace(&self) -> Option<&WorkspaceApplication> {
        self.workspace.as_ref()
    }

    /// Composes one open synchronously; tests and non-UI adapters use this form.
    ///
    /// The editor dispatches [`Self::begin_open`] on a blocking worker instead, so the
    /// folder capture and baseline publish never hold the engine turn.
    pub fn load_folder(&mut self, folder: PathBuf) -> Result<(), String> {
        let job = self.begin_open(folder)?;
        match job.execute() {
            Ok(opened) => {
                self.finish_open(opened);
                Ok(())
            }
            Err(error) => {
                self.abort_open();
                error!(%error, "failed to open save folder");
                Err(self.t("status.open_failed"))
            }
        }
    }

    /// Starts one open and marks the workspace busy until [`Self::finish_open`] or
    /// [`Self::abort_open`] runs.
    ///
    /// # Errors
    ///
    /// Returns the localized busy message when another operation owns the workspace, or the
    /// localized open failure when the path is not a directory.
    pub fn begin_open(&mut self, folder: PathBuf) -> Result<OpenJob, String> {
        self.begin_operation(WorkspaceOperation::Open)?;
        match OpenJob::new(folder, &self.history_dir()) {
            Ok(job) => Ok(job),
            Err(error) => {
                // A rejected path never owned the workspace, so release the claim.
                self.end_operation();
                warn!(%error, "the save folder could not be opened");
                Err(self.t("status.open_failed"))
            }
        }
    }

    /// Installs an opened workspace and records the folder as the last successful open.
    pub fn finish_open(&mut self, opened: OpenedWorkspace) {
        self.end_operation();
        self.config
            .remember_game_folder(opened.application.root_path().to_path_buf());
        self.apply_open(opened);
        let _ = self.save_config();
    }

    /// Clears the open busy marker after a worker failure or a cancelled open.
    pub fn abort_open(&mut self) {
        self.end_operation();
    }

    /// Selects a document by its stable identity.
    pub fn select_file(&mut self, file_id: FileId) {
        self.current_file_id = Some(file_id);
    }

    pub fn active_slot_name(&self) -> String {
        if let Some(fid) = self.current_file_id {
            self.workspace()
                .and_then(|s| s.document(fid))
                .map(|document| document.entry().display_path.clone())
                .unwrap_or_else(|| self.t("files.unknown"))
        } else {
            self.t("status.no_file")
        }
    }

    pub fn discard_scope(&mut self, scope: DiscardScope) -> Result<(), String> {
        self.refuse_when_busy()?;
        let result = self
            .workspace
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No active workspace application".to_string()))
            .and_then(|workspace| workspace.discard_pending(scope.clone()));
        match result {
            Ok(_) => {
                match &scope {
                    DiscardScope::Workspace => {
                        self.drafts.clear();
                    }
                    DiscardScope::Document { file_id } => self.drafts.clear_file(*file_id),
                    DiscardScope::Field {
                        file_id,
                        field_id,
                        record_id,
                    } => self.drafts.remove_field(*file_id, field_id, *record_id),
                    DiscardScope::Record { file_id, record_id } => {
                        self.drafts.remove_unit(*file_id, *record_id)
                    }
                }
                Ok(())
            }
            Err(e) => {
                error!(error = %e, "failed to discard pending changes");
                Err(
                    if matches!(e, fefw_core::SaveError::DuplicateCharacter(_)) {
                        self.t("status.discard_duplicate_identity")
                    } else {
                        self.t("status.discard_failed")
                    },
                )
            }
        }
    }

    /// Borrows the selected document's working save, the sole active domain state.
    #[must_use]
    pub fn active_save(&self) -> Option<&SaveFile> {
        self.workspace()?
            .document(self.current_file_id?)?
            .working_save()
    }

    /// Reports whether the selected document can receive domain edits.
    #[must_use]
    pub fn active_file_editable(&self) -> bool {
        self.current_file_id
            .and_then(|file_id| self.workspace()?.document(file_id))
            .is_some_and(DocumentBuffer::is_domain_editable)
    }

    pub fn apply_numeric_edits(
        &mut self,
        edits: &[(NumericField, i64)],
    ) -> std::result::Result<NumericBatchOutcome, String> {
        self.apply_numeric_field_edits(None, edits)
    }

    pub fn apply_record_numeric_edits(
        &mut self,
        record_id: OpaqueRecordId,
        edits: &[(NumericField, i64)],
    ) -> std::result::Result<NumericBatchOutcome, String> {
        self.apply_numeric_field_edits(Some(record_id), edits)
    }

    /// Applies one intent built from the active file identity.
    fn apply_active_intent(
        &mut self,
        build: impl FnOnce(FileId) -> EditIntent,
    ) -> Result<EditResult, String> {
        let file_id = self.active_file_id()?;
        self.apply_intent(build(file_id))
            .map_err(|error| error.to_string())
    }

    /// Replaces one skill list entry on a unit record through the workspace application.
    ///
    /// The target is the record's stable identity plus list and entry indexes, so a record that
    /// moved in the pool is still edited correctly. A slot that no longer exists is an error, not
    /// an append.
    pub fn set_unit_skill(
        &mut self,
        record_id: OpaqueRecordId,
        list_idx: usize,
        entry_idx: usize,
        skill_id: u32,
    ) -> Result<(), String> {
        self.apply_active_intent(|file_id| EditIntent::SetUnitSkill {
            file_id,
            record_id,
            list_idx,
            entry_idx,
            skill_id,
        })
        .map(|_| ())
    }

    /// Appends one combat art or passive skill to a unit record's learned list.
    pub fn add_unit_skill(
        &mut self,
        record_id: OpaqueRecordId,
        list_idx: usize,
        skill_id: u32,
    ) -> Result<(), String> {
        self.apply_active_intent(|file_id| EditIntent::AddUnitSkill {
            file_id,
            record_id,
            list_idx,
            skill_id,
        })
        .map(|_| ())
    }

    /// Removes one entry from a unit record's learned skill list.
    pub fn remove_unit_skill(
        &mut self,
        record_id: OpaqueRecordId,
        list_idx: usize,
        entry_idx: usize,
    ) -> Result<(), String> {
        self.apply_active_intent(|file_id| EditIntent::RemoveUnitSkill {
            file_id,
            record_id,
            list_idx,
            entry_idx,
        })
        .map(|_| ())
    }

    /// Appends one carried item to a unit record's inventory.
    pub fn add_unit_item(&mut self, record_id: OpaqueRecordId, item_id: u32) -> Result<(), String> {
        self.apply_active_intent(|file_id| EditIntent::AddUnitItem {
            file_id,
            record_id,
            item_id,
        })
        .map(|_| ())
    }

    /// Replaces one carried item of a unit record's inventory.
    pub fn replace_unit_item(
        &mut self,
        record_id: OpaqueRecordId,
        entry_idx: usize,
        item_id: u32,
    ) -> Result<(), String> {
        self.apply_active_intent(|file_id| EditIntent::ReplaceUnitItem {
            file_id,
            record_id,
            entry_idx,
            item_id,
        })
        .map(|_| ())
    }

    /// Removes one carried item from a unit record's inventory.
    pub fn remove_unit_item(
        &mut self,
        record_id: OpaqueRecordId,
        entry_idx: usize,
    ) -> Result<(), String> {
        self.apply_active_intent(|file_id| EditIntent::RemoveUnitItem {
            file_id,
            record_id,
            entry_idx,
        })
        .map(|_| ())
    }

    pub fn unit_record_id(&self, unit_idx: usize) -> Option<OpaqueRecordId> {
        let file_id = self.current_file_id?;
        self.workspace()?.document(file_id)?.record_id_at(unit_idx)
    }

    /// Person ids already present in the active save file.
    ///
    /// A save holds one record per character identity; the new-record dialog filters these out and
    /// the domain rejects a duplicate before writing any byte.
    pub fn existing_unit_person_ids(&self) -> Vec<u32> {
        self.active_save()
            .and_then(|save| save.units().ok())
            .map(|units| units.iter().map(|unit| unit.person_id).collect())
            .unwrap_or_default()
    }

    pub fn create_unit(
        &mut self,
        template_idx: usize,
        person_id: u32,
        class_id: u32,
    ) -> Result<usize, String> {
        let file_id = self.active_file_id()?;
        let result = self
            .apply_intent(EditIntent::CreateUnit {
                file_id,
                template_idx,
                pid: person_id,
                class_jid: class_id,
            })
            .map_err(|error| error.to_string())?;
        self.select_structural_result(result)
    }

    pub fn delete_unit(&mut self, record_id: OpaqueRecordId) -> Result<usize, String> {
        let file_id = self.active_file_id()?;
        let previous_index = self.selected_unit_idx;
        let result = self
            .apply_intent(EditIntent::DeleteUnit { file_id, record_id })
            .map_err(|error| {
                tracing::warn!(%error, "delete character failed");
                self.t("status.command_failed")
            })?;
        if !matches!(result, EditResult::Applied { .. }) {
            return Err(self.t("units.delete_no_change"));
        }

        self.drafts.remove_unit(file_id, record_id);
        let remaining = self.active_save().map_or(0, SaveFile::unit_count);
        let selected_index = previous_index.min(remaining.saturating_sub(1));
        self.selected_unit_idx = selected_index;
        Ok(selected_index)
    }

    fn active_file_id(&self) -> Result<FileId, String> {
        self.current_file_id
            .ok_or_else(|| self.t("status.no_file_open"))
    }

    fn select_structural_result(&mut self, result: EditResult) -> Result<usize, String> {
        let added_record_id = match result {
            EditResult::Applied {
                structure_change:
                    Some(StructureChangeInfo {
                        added_record_id: Some(record_id),
                        ..
                    }),
                ..
            } => record_id,
            _ => return Err(self.t("units.new_unit_missing_record")),
        };
        let file_id = self.active_file_id()?;
        let selected_index = self
            .workspace()
            .and_then(|session| session.document(file_id))
            .and_then(|document| document.record_position(added_record_id))
            .ok_or_else(|| self.t("units.new_unit_missing_index"))?;
        self.selected_unit_idx = selected_index;
        Ok(selected_index)
    }

    fn apply_numeric_field_edits(
        &mut self,
        record_id: Option<OpaqueRecordId>,
        edits: &[(NumericField, i64)],
    ) -> std::result::Result<NumericBatchOutcome, String> {
        self.refuse_when_busy()?;
        let file_id = self.active_file_id()?;
        let missing_workspace = self.t("status.no_workspace");
        let outcome = self
            .workspace
            .as_mut()
            .ok_or(missing_workspace)?
            .apply_numeric_batch(file_id, record_id, edits)
            .map_err(|error| error.to_string())?;
        Ok(outcome)
    }

    pub fn current_gold(&self) -> u32 {
        self.economy(|economy| economy.gold)
    }

    fn economy(&self, field: impl FnOnce(&fefw_core::domain::EconomyAggregate) -> u32) -> u32 {
        self.active_save()
            .and_then(|save| save.economy().ok().flatten())
            .map_or(0, |economy| field(&economy))
    }

    /// Set a specific duplicate-hash flag occurrence through the typed intent.
    pub fn set_flag_at(
        &mut self,
        map_index: usize,
        entry_index: usize,
        hash: u32,
        value: i32,
    ) -> Result<(), String> {
        let file_id = self.active_file_id()?;
        let intent = EditIntent::SetFlag {
            file_id,
            flag_hash: hash,
            value,
            occurrence: Some((map_index, entry_index)),
        };
        let result = self
            .apply_intent(intent)
            .map_err(|error| error.to_string())?;
        let _ = matches!(result, EditResult::Applied { .. });
        Ok(())
    }

    pub fn set_support_points(&mut self, pair_hash: u32, points: u32) -> Result<(), String> {
        let file_id = self.active_file_id()?;
        let known_hashes = self.catalog.support_point_hashes().clone();
        let result = self
            .apply_intent(EditIntent::SetSupportPairPoints {
                file_id,
                pair_hash,
                points: points.min(fefw_core::domain::MAX_SUPPORT_POINTS),
                known_hashes,
            })
            .map_err(|error| error.to_string())?;
        if matches!(result, EditResult::NoChange { .. }) {
            return Ok(());
        }
        Ok(())
    }

    pub fn set_support_points_batch(&mut self, points: &[(u32, u32)]) -> Result<(), String> {
        if points.is_empty() {
            return Ok(());
        }
        let file_id = self.active_file_id()?;
        let known_hashes = self.catalog.support_point_hashes().clone();
        let points = points
            .iter()
            .map(|&(hash, value)| (hash, value.min(fefw_core::domain::MAX_SUPPORT_POINTS)))
            .collect();
        self.apply_intent(EditIntent::SetSupportPairPointsBatch {
            file_id,
            points,
            known_hashes,
        })
        .map_err(|error| error.to_string())?;
        Ok(())
    }

    /// Projects the active save and catalog into the canonical `ConvoyTopology`.
    ///
    /// The bridge owns the save-derived rule projection, so this adapter only gathers the
    /// parsed save and the active catalog. A projection failure stays read-only instead of
    /// guessing rules.
    #[must_use]
    pub fn convoy_topology_for(&self, file_id: FileId) -> ConvoyTopology {
        let Some(session) = self.workspace() else {
            return ConvoyTopology::unknown();
        };
        let Some(doc) = session.document(file_id) else {
            return ConvoyTopology::unknown();
        };
        let Some(save) = doc.working_save() else {
            return ConvoyTopology::unknown();
        };
        let catalog = &self.catalog;
        match fefw_catalog_bridge::project_save_topology(
            catalog.catalog_capabilities(),
            catalog.known_item_ids().iter().copied(),
            save,
        ) {
            Ok(output) => output.topology,
            Err(error) => {
                warn!(%error, "catalog bridge could not project the save convoy topology");
                ConvoyTopology::unknown()
            }
        }
    }

    /// Reads an owned, immutable snapshot of the active file with bridged convoy topology.
    #[must_use]
    pub fn active_file_snapshot(&self) -> Option<FileSnapshot> {
        let session = self.workspace()?;
        let file_id = self.current_file_id?;
        let topology = self.convoy_topology_for(file_id);
        let doc = session.document(file_id)?;
        Some(project_file(session, doc, Some(&topology)))
    }

    /// Submits a typed [`EditorIntent`] through [`WorkspaceApplication`] with the
    /// active bridged topology and synchronizes UI state on commit.
    pub fn submit_editor_intent(
        &mut self,
        intent: EditorIntent,
    ) -> std::result::Result<EditorOutcome, WorkspaceActionError> {
        if let Some(busy) = self.busy_operation.get() {
            return Err(WorkspaceActionError::Busy {
                operation: busy.as_str(),
            });
        }
        let file_id = intent.binding().file_id();
        let topology = self.convoy_topology_for(file_id);
        let workspace = self
            .workspace
            .as_mut()
            .ok_or(WorkspaceActionError::MissingFile { file_id })?;
        workspace.set_topology(topology);
        workspace.submit_intent(intent)
    }

    /// Atomically applies multi-slot convoy updates (multi-copy regular adds or batch stack Q).
    pub fn apply_convoy_batch_slots(
        &mut self,
        file_id: FileId,
        updates: BTreeMap<usize, (u32, u16)>,
    ) -> Result<EditResult, String> {
        let result = self
            .apply_intent(EditIntent::ReplaceConvoySlots { file_id, updates })
            .map_err(|error| error.to_string())?;
        Ok(result)
    }

    /// Navigates to the view/tab/record owning a draft or pending field key.
    pub fn locate_field(
        &mut self,
        file_id: Option<FileId>,
        field_id: Option<&FieldId>,
        record_id: Option<OpaqueRecordId>,
    ) {
        if let Some(target_file) = file_id
            && self.current_file_id != Some(target_file)
        {
            self.select_file(target_file);
        }
        let target = field_id.and_then(|id| DraftLocateTarget::from_field(id, record_id));
        if let Some(
            DraftLocateTarget::Units { record_id }
            | DraftLocateTarget::Skills { record_id }
            | DraftLocateTarget::Inventory { record_id },
        ) = target.as_ref()
            && let Some(index) = self.record_index_for(*record_id)
        {
            self.selected_unit_idx = index;
        }
        self.pending_locate = target;
    }

    fn record_index_for(&self, record_id: OpaqueRecordId) -> Option<usize> {
        let fid = self.current_file_id?;
        self.workspace()?.document(fid)?.record_position(record_id)
    }
}
