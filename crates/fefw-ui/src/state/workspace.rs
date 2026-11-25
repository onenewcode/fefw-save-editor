//! Central AppState, workspace stores, and reactive projections.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use tracing::{error, info, warn};

use crate::application::history::HistoryStore;
use crate::application::history::{VersionId, VersionRecord, VersionSourceKind};
use crate::application::workspace::changes::DiscardScope;
use crate::application::workspace::editor_actions::{EditorIntent, WorkspaceActionError};
use crate::application::workspace::identity::{
    FieldId, FileId, OpaqueRecordId, SessionId, WorkspaceId,
};
use crate::application::workspace::operations::{EditorOutcome, WorkspaceApplication};
use crate::application::workspace::read_model::FileSnapshot;
use crate::application::workspace::session::WorkspaceSession;
use crate::application::workspace::{
    EditIntent, EditResult, NumericBatchOutcome, NumericEdit, NumericField, StructureChangeInfo,
};
use crate::application::workspace::{OpenJob, OpenedWorkspace, SlotInfo};
use fefw_assets::{CatalogResolver, FlagCategory, ItemKind, JobChoice, UnitChoice};
use fefw_core::domain::SaveFile;
use fefw_core::domain::convoy_topology::ConvoyTopology;
use fefw_core::error::SaveError;

use crate::config::{AppConfig, ConfigSaveOutcome};
use crate::i18n::UiI18n;
use crate::state::drafts::{DraftLocateTarget, DraftTable};
use crate::state::history::HistoryViewState;
use crate::state::navigation::{ActiveView, NavigationState, Tab};
use crate::state::operations::WorkspaceCoordinator;
use crate::theme::ThemeMode;

pub const NO_UI_LOCALES_MESSAGE: &str =
    "No UI locale packs found. Check the locales/ directory or set FEFW_LOCALES_DIR.";

/// A consistent directory-level snapshot consumed without borrowing the mutable app state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ToolbarSnapshot {
    pub pending_count: usize,
    pub draft_count: usize,
    pub slots: Vec<ToolbarSlot>,
}

/// One stable document identity and its status in the save-slot selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolbarSlot {
    pub file_id: FileId,
    pub path: String,
    pub changed: bool,
    pub has_drafts: bool,
    pub editable: bool,
}

/// Central state container for the FEFW Save Editor application.
pub struct AppState {
    pub workspace_root: Option<PathBuf>,
    pub workspace_id: Option<WorkspaceId>,
    pub session_id: Option<SessionId>,
    pub session: Option<WorkspaceSession>,
    pub history_repo: Option<HistoryStore>,
    pub current_file_id: Option<FileId>,

    pub is_dirty: bool,
    pub active_view: ActiveView,
    pub active_tab: Tab,
    pub drafts: DraftTable,
    pub navigation: NavigationState,
    pub history_view: HistoryViewState,

    pub status_message: Option<(String, bool)>,
    /// The workspace operation currently holding the disk/history path, if any.
    ///
    /// Save, restore and open mutate the same files, history database and pending marker, so
    /// they run one at a time. A second request while one is in flight is refused with a
    /// visible busy status instead of racing the first one's plan.
    pub busy_operation: Option<WorkspaceOperation>,
    /// Toolbar projection of pending domain changes and drafts across the directory.
    pub toolbar_snapshot: Option<nsh_core::prelude::Signal<ToolbarSnapshot>>,
    pub i18n: Arc<UiI18n>,
    pub catalog: Arc<RwLock<CatalogResolver>>,
    pub current_language: String,
    pub theme_mode: ThemeMode,
    pub game_folder: Option<PathBuf>,
    pub available_slots: Vec<SlotInfo>,
    pub active_slot_idx: usize,
    pub config: AppConfig,
    pub config_save_error: Option<String>,
    pub language_pair_error: Option<String>,
    pub pending_locate: Option<DraftLocateTarget>,
    /// Where this app keeps its configuration and history.
    ///
    /// Captured when the state is built so a running app never reads the process environment
    /// again: one process can host several apps, each with its own directory, which is what
    /// lets the integration tests run in parallel.
    pub app_dir: PathBuf,

    // Active domain working copy for views
    pub save_file: Option<SaveFile>,
    pub selected_unit_idx: usize,
    pub convoy_search: String,
    pub flag_search: String,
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
        self.busy_operation.map(|busy| {
            self.t("status.operation_busy")
                .replace("{operation}", busy.as_str())
        })
    }

    /// Refuses a session mutation while another operation owns the disk/history.
    ///
    /// A save freezes the session revision and builds its plan from the accepted
    /// baseline; an edit or discard in that window would reject the committed
    /// completion and leave the baseline behind the bytes on disk.
    pub(crate) fn refuse_when_busy(&mut self) -> Result<(), String> {
        let Some(message) = self.busy_message() else {
            return Ok(());
        };
        let operation = self
            .busy_operation
            .map(WorkspaceOperation::as_str)
            .unwrap_or_default();
        self.status_message = Some((message, true));
        Err(format!("a workspace {operation} is in progress"))
    }

    /// Claims the workspace for `operation`, or reports the owner in the status strip.
    ///
    /// Every adapter must pair this with [`Self::end_operation`] on each completion path,
    /// including a worker failure: a guard left set refuses every later save and open.
    pub fn begin_operation(&mut self, operation: WorkspaceOperation) -> Result<(), String> {
        let Some(message) = self.busy_message() else {
            self.busy_operation = Some(operation);
            return Ok(());
        };
        self.status_message = Some((message.clone(), true));
        Err(message)
    }

    /// Releases the workspace after the operation's completion is installed.
    pub fn end_operation(&mut self) {
        self.busy_operation = None;
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        Self::new_in(crate::paths::AppPaths::app_dir())
    }

    /// Builds the state for an app that keeps its files in `app_dir`.
    pub fn new_in(app_dir: PathBuf) -> Self {
        let config = AppConfig::load_from(&app_dir.join("config.json"));
        let i18n = Arc::new(UiI18n::new());
        let mut status_message = if i18n.list_locales().is_empty() {
            Some((NO_UI_LOCALES_MESSAGE.to_string(), true))
        } else {
            None
        };
        if let Some(requested) = config.current_language.as_deref()
            && !i18n.set_locale(requested)
        {
            warn!(locale = requested, "configured UI locale is unavailable");
            status_message = Some((i18n.t("status.language_switch_failed").to_string(), true));
        }
        let current_language = i18n.current_locale();

        let mut catalog = CatalogResolver::new();
        if let Some(locale) = i18n.active_locale()
            && let Err(error) = catalog.load_active_language(locale.catalog_code())
        {
            warn!(
                locale = %locale.code,
                catalog = locale.catalog_code(),
                error = %error,
                "failed to load the initial language catalog"
            );
            status_message = Some((i18n.t("status.language_catalog_failed").to_string(), true));
        }

        let theme_mode = config
            .theme_mode
            .as_deref()
            .and_then(ThemeMode::from_config)
            .unwrap_or_default();

        Self {
            workspace_root: None,
            workspace_id: None,
            session_id: None,
            session: None,
            history_repo: None,
            current_file_id: None,

            is_dirty: false,
            active_view: ActiveView::Editor(Tab::Units),
            active_tab: Tab::Units,
            drafts: DraftTable::new(),
            navigation: NavigationState::new(),
            history_view: HistoryViewState::default(),

            status_message,
            busy_operation: None,
            toolbar_snapshot: None,
            i18n,
            catalog: Arc::new(RwLock::new(catalog)),
            current_language,
            theme_mode,
            game_folder: None,
            available_slots: Vec::new(),
            active_slot_idx: 0,
            config,
            config_save_error: None,
            language_pair_error: None,
            pending_locate: None,
            app_dir,

            save_file: None,
            selected_unit_idx: 0,
            convoy_search: String::new(),
            flag_search: String::new(),
        }
    }

    /// Where this app keeps its configuration file.
    pub fn config_file(&self) -> PathBuf {
        self.app_dir.join("config.json")
    }

    /// Persists the current preferences into the app's own directory.
    pub fn save_config(&mut self) -> ConfigSaveOutcome {
        let outcome = self.config.save_to(&self.config_file());
        self.config_save_error = outcome.error_message().map(ToOwned::to_owned);
        outcome
    }

    pub fn load_last_session(&mut self) -> bool {
        if let Some(last_folder) = self.config.last_game_folder.clone()
            && last_folder.is_dir()
        {
            return self.load_folder(last_folder);
        }
        false
    }

    /// Switch the UI bundle and the game catalog together.
    ///
    /// Both sides are validated before anything is committed: a missing or corrupt catalog
    /// must leave the previous, confirmed language pair (UI strings, catalog, preference and
    /// the settings selection) untouched instead of persisting a half-switched state.
    pub fn set_app_language(&mut self, code: &str) -> bool {
        let Some(locale) = self.i18n.locale_meta(code) else {
            let message = self.t("status.language_switch_failed");
            self.language_pair_error = Some(message.clone());
            self.status_message = Some((message, true));
            return false;
        };
        // Validate the UI bundle for the requested locale before committing anything.
        if !self.i18n.bundle_available(code) {
            let message = self.t("status.language_switch_failed");
            self.language_pair_error = Some(message.clone());
            self.status_message = Some((message, true));
            return false;
        }
        // Validate the catalog for the requested pair in a private resolver before touching
        // live state, so a failure leaves the current UI/catalog pair intact.
        let mut probe = CatalogResolver::new();
        if let Err(error) = probe.load_active_language(locale.catalog_code()) {
            warn!(
                locale = %code,
                catalog = locale.catalog_code(),
                error = %error,
                "refusing to switch: catalog for the requested language is unavailable"
            );
            let message = format!("{} ({error})", self.t("status.language_switch_failed"));
            self.language_pair_error = Some(message.clone());
            self.status_message = Some((message, true));
            return false;
        }

        // Commit: UI locale, then the already-validated catalog, then the preference.
        if !self.i18n.set_locale(code) {
            let message = self.t("status.language_switch_failed");
            self.language_pair_error = Some(message.clone());
            self.status_message = Some((message, true));
            return false;
        }
        if let Ok(mut live) = self.catalog.write() {
            *live = probe;
        }
        self.language_pair_error = None;
        self.current_language = self.i18n.current_locale();
        self.config.current_language = Some(self.current_language.clone());
        let _ = self.save_config();
        info!(
            locale = %code,
            catalog = locale.catalog_code(),
            "switched UI and catalog language"
        );
        let message = self.t("status.language_switched");
        self.status_message = Some((message, false));
        true
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode) {
        self.theme_mode = mode;
        self.config.theme_mode = Some(mode.config_value().to_string());
        let _ = self.save_config();
    }

    pub fn t(&self, key: &str) -> String {
        self.i18n.t(key).to_string()
    }

    pub fn unit_name(&self, person_id: u32, fallback_idx: Option<usize>) -> String {
        let fallback = fallback_idx.map_or_else(
            || {
                self.t("catalog.unit_id")
                    .replace("{id}", &format!("0x{person_id:08X}"))
            },
            |index| {
                self.t("catalog.unit_number")
                    .replace("{number}", &(index + 1).to_string())
            },
        );
        self.catalog
            .read()
            .ok()
            .map(|catalog| catalog.unit_name(person_id).into_owned())
            .filter(|name| self.catalog_text_is_compatible(name))
            .unwrap_or(fallback)
    }

    /// Real character identities from the active game catalog, for the new-record flow.
    ///
    /// The list is empty only when no language catalog is loaded; callers must not invent an
    /// identity in that case, they show the catalog as unavailable instead.
    pub fn character_choices(&self) -> Vec<UnitChoice> {
        self.catalog
            .read()
            .ok()
            .map(|catalog| catalog.character_choices())
            .unwrap_or_default()
    }

    /// Real class identities from the active game catalog, for the new-record flow.
    pub fn class_choices(&self) -> Vec<JobChoice> {
        self.catalog
            .read()
            .ok()
            .map(|catalog| catalog.class_choices())
            .unwrap_or_default()
    }

    pub fn item_name(&self, item_id: u32) -> String {
        self.catalog
            .read()
            .ok()
            .map(|catalog| catalog.item_name(item_id).into_owned())
            .filter(|name| self.catalog_text_is_compatible(name))
            .unwrap_or_else(|| {
                self.t("catalog.item_id")
                    .replace("{id}", &format!("0x{item_id:08X}"))
            })
    }

    pub fn item_kind(&self, item_id: u32) -> ItemKind {
        self.catalog
            .read()
            .ok()
            .and_then(|catalog| catalog.item_info(item_id).map(|info| info.item_kind()))
            .unwrap_or_default()
    }

    pub fn item_kind_label(&self, kind: ItemKind) -> String {
        let key = match kind {
            ItemKind::Sword => "catalog.item_sword",
            ItemKind::Lance => "catalog.item_lance",
            ItemKind::Axe => "catalog.item_axe",
            ItemKind::Bow => "catalog.item_bow",
            ItemKind::BlackMagic | ItemKind::DarkMagic => "catalog.item_tome",
            ItemKind::WhiteMagic => "catalog.item_staff",
            ItemKind::Consumable => "catalog.item_consumable",
            ItemKind::Fist | ItemKind::Shield | ItemKind::Accessory | ItemKind::Other => {
                "catalog.item_other"
            }
        };
        self.t(key)
    }

    pub fn version_source_label(&self, kind: VersionSourceKind) -> String {
        let key = match kind {
            VersionSourceKind::InitialBaseline => "history.source_initial_baseline",
            VersionSourceKind::Save => "history.source_save",
            VersionSourceKind::Restore => "history.source_restore",
        };
        self.t(key)
    }

    pub fn job_name(&self, job_id: u32) -> String {
        self.catalog
            .read()
            .ok()
            .map(|catalog| catalog.job_name(job_id).into_owned())
            .filter(|name| self.catalog_text_is_compatible(name))
            .unwrap_or_else(|| {
                self.t("catalog.class_id")
                    .replace("{id}", &format!("0x{job_id:08X}"))
            })
    }

    /// Localized display name for a skill / combat art id.
    ///
    /// Unknown ids keep an explicit hexadecimal identity instead of a fabricated name, so a
    /// band never claims a wrong combat art or passive skill.
    pub fn skill_name(&self, skill_id: u32) -> String {
        self.catalog
            .read()
            .ok()
            .map(|catalog| catalog.skill_name(skill_id).into_owned())
            .filter(|name| self.catalog_text_is_compatible(name))
            .unwrap_or_else(|| {
                self.t("catalog.skill_id")
                    .replace("{id}", &format!("0x{skill_id:08X}"))
            })
    }

    /// Localized display name for a support bond participant.
    ///
    /// Support ids are language-free canonical English identifiers; the catalog resolves
    /// them to the active language through their unit PID hash. The canonical id is kept
    /// only when the active language cannot name the participant.
    pub fn support_char_name(&self, canonical_id: &str) -> String {
        self.catalog
            .read()
            .ok()
            .map(|catalog| catalog.support_char_name(canonical_id).into_owned())
            .filter(|name| self.catalog_text_is_compatible(name))
            .unwrap_or_else(|| canonical_id.to_string())
    }

    pub fn flag_display_name(&self, hash: u32, name: &str, label: &str) -> String {
        let name = name.trim();
        let label = label.trim();
        // A different label is the catalog's display text; the name is the technical identity.
        // Keep that identity out of the table when the display text is missing or belongs to a
        // different script. The hash remains visible in its own column and the raw values stay
        // searchable through `flag_search_text`.
        let display = if !label.is_empty() && name != label {
            if Self::is_flag_placeholder(label) {
                ""
            } else {
                label
            }
        } else {
            name
        };
        if !display.is_empty()
            && !Self::is_flag_placeholder(display)
            && self.catalog_text_is_compatible(display)
        {
            display.to_string()
        } else {
            self.flag_id_label(hash)
        }
    }

    pub fn flag_display_info(&self, hash: u32) -> (String, FlagCategory) {
        if let Ok(catalog) = self.catalog.read()
            && let Some(info) = catalog.flag_info(hash)
        {
            let name = self.flag_display_name(hash, info.name, info.label);
            let category = info.flag_category();
            return (name, category);
        }
        (self.flag_id_label(hash), FlagCategory::General)
    }

    /// Raw catalog identity and label used by flag search, even when the visible name is
    /// replaced by a localized hash placeholder.
    pub fn flag_search_text(&self, hash: u32) -> String {
        self.catalog
            .read()
            .ok()
            .and_then(|catalog| {
                catalog
                    .flag_info(hash)
                    .map(|info| format!("{} {}", info.name, info.label))
            })
            .unwrap_or_default()
    }

    fn flag_id_label(&self, hash: u32) -> String {
        self.t("catalog.flag_id")
            .replace("{id}", &format!("0x{hash:08X}"))
    }

    pub(crate) fn catalog_text_or(&self, value: &str, fallback: &str) -> String {
        if self.catalog_text_is_compatible(value) {
            value.to_string()
        } else {
            fallback.to_string()
        }
    }

    fn catalog_text_is_compatible(&self, value: &str) -> bool {
        match self.current_language.as_str() {
            "en-US" => !value.chars().any(|character| {
                matches!(
                    character as u32,
                    0x3040..=0x30FF
                        | 0x3400..=0x4DBF
                        | 0x4E00..=0x9FFF
                        | 0xF900..=0xFAFF
                        | 0xAC00..=0xD7AF
                )
            }),
            "zh-CN" => !value
                .chars()
                .any(|character| matches!(character as u32, 0x3040..=0x30FF)),
            _ => true,
        }
    }

    fn is_flag_placeholder(value: &str) -> bool {
        let value = value.trim();
        let lowercase = value.to_lowercase();
        (value.starts_with('<') && value.ends_with('>'))
            || ["flag 0x", "unknown flag 0x", "标记 0x", "フラグ 0x"]
                .iter()
                .any(|prefix| lowercase.starts_with(prefix))
    }

    pub fn is_dirty(&self) -> bool {
        if self.is_dirty {
            return true;
        }
        if let Some(session) = &self.session {
            session.has_pending_changes() || !self.drafts.is_empty()
        } else {
            false
        }
    }

    /// Composes one open synchronously; tests and non-UI adapters use this form.
    ///
    /// The editor dispatches [`Self::begin_open`] on a blocking worker instead, so the
    /// folder capture and baseline publish never hold the engine turn.
    pub fn load_folder(&mut self, folder: PathBuf) -> bool {
        let job = match self.begin_open(folder.clone()) {
            Ok(job) => job,
            Err(message) => {
                self.status_message = Some((message, true));
                return false;
            }
        };
        match job.execute() {
            Ok(opened) => match self.finish_open(folder, opened) {
                Ok(()) => true,
                Err(message) => {
                    self.status_message = Some((message, true));
                    false
                }
            },
            Err(error) => {
                self.abort_open();
                error!(%error, "failed to open save folder");
                self.status_message = Some((self.t("status.open_failed"), true));
                false
            }
        }
    }

    /// Starts one open and marks the workspace busy until [`Self::finish_open`] or
    /// [`Self::abort_open`] runs.
    ///
    /// # Errors
    ///
    /// Returns the localized busy message when another operation owns the workspace, or the
    /// localized open failure when the path is not a directory. Either way the status strip
    /// already names the reason, so the adapter can show it as-is.
    pub fn begin_open(&mut self, folder: PathBuf) -> Result<OpenJob, String> {
        self.begin_operation(WorkspaceOperation::Open)?;
        match OpenJob::new(folder, &self.app_dir) {
            Ok(job) => Ok(job),
            Err(error) => {
                // A rejected path never owned the workspace, so release the claim.
                self.end_operation();
                warn!(%error, "the save folder could not be opened");
                let message = self.t("status.open_failed");
                self.status_message = Some((message.clone(), true));
                Err(message)
            }
        }
    }

    /// Installs an opened workspace and records the folder as the last successful open.
    ///
    /// # Errors
    ///
    /// Returns the install error when the opened session cannot become the active one; the
    /// workspace is no longer busy either way.
    pub fn finish_open(&mut self, folder: PathBuf, opened: OpenedWorkspace) -> Result<(), String> {
        self.end_operation();
        WorkspaceCoordinator::apply_open(self, opened).map_err(|error| error.to_string())?;
        self.config.last_game_folder = Some(folder.clone());
        self.config
            .recent_folders
            .retain(|existing| existing != &folder);
        self.config.recent_folders.insert(0, folder);
        self.config.recent_folders.truncate(5);
        let _ = self.save_config();
        Ok(())
    }

    /// Clears the open busy marker after a worker failure or a cancelled open.
    pub fn abort_open(&mut self) {
        self.end_operation();
    }

    pub fn switch_file(&mut self, file_id: FileId) {
        self.current_file_id = Some(file_id);
        // Keep the displayed position derived from the selected identity.
        if let Some(index) = self
            .available_slots
            .iter()
            .position(|slot| slot.file_id == Some(file_id.0))
        {
            self.active_slot_idx = index;
        }
        self.sync_active_save_file();
    }

    /// Switches to a slot by index, resolving the document through its `FileId` (never
    /// through the display name, which is not an identity).
    pub fn switch_slot(&mut self, target_idx: usize) -> bool {
        let Some(file_id) = self
            .available_slots
            .get(target_idx)
            .and_then(|slot| slot.file_id)
            .map(FileId)
        else {
            return false;
        };
        if self
            .session
            .as_ref()
            .and_then(|s| s.get_document(file_id))
            .is_none()
        {
            return false;
        }
        self.active_slot_idx = target_idx;
        self.switch_file(file_id);
        true
    }

    /// Publishes one file selection: the id, the derived slot index and the file revision.
    pub fn select_file(&mut self, file_id: FileId) {
        self.switch_file(file_id);
        if let Some(index) = self
            .available_slots
            .iter()
            .position(|slot| slot.file_id == Some(file_id.0))
        {
            self.active_slot_idx = index;
        }
    }

    pub fn next_slot(&mut self) -> bool {
        if self.available_slots.is_empty() {
            return false;
        }
        let next_idx = (self.active_slot_idx + 1) % self.available_slots.len();
        self.switch_slot(next_idx)
    }

    pub fn prev_slot(&mut self) -> bool {
        if self.available_slots.is_empty() {
            return false;
        }
        let prev_idx = if self.active_slot_idx == 0 {
            self.available_slots.len() - 1
        } else {
            self.active_slot_idx - 1
        };
        self.switch_slot(prev_idx)
    }

    pub fn active_slot_name(&self) -> String {
        // The selected document is the source of truth; the slot list only supplies order.
        if let Some(fid) = self.current_file_id
            && let Some(doc) = self.session.as_ref().and_then(|s| s.get_document(fid))
        {
            return doc.entry.display_path.clone();
        }
        if let Some(slot) = self.available_slots.get(self.active_slot_idx) {
            slot.name.clone()
        } else if let Some(fid) = self.current_file_id {
            self.session
                .as_ref()
                .and_then(|s| s.get_document(fid))
                .map(|d| d.entry.display_path.clone())
                .unwrap_or_else(|| self.t("files.unknown"))
        } else {
            self.t("status.no_file")
        }
    }

    pub fn close_file(&mut self) {
        self.workspace_root = None;
        self.workspace_id = None;
        self.session_id = None;
        self.session = None;
        self.history_repo = None;
        self.current_file_id = None;
        self.save_file = None;
        self.available_slots.clear();
        self.active_slot_idx = 0;
        self.drafts.clear();
        self.status_message = None;
    }

    pub fn current_file_name(&self) -> Option<String> {
        let fid = self.current_file_id?;
        let sess = self.session.as_ref()?;
        let doc = sess.get_document(fid)?;
        Some(doc.entry.display_path.clone())
    }

    pub fn active_file_display_path(&self) -> Option<String> {
        self.current_file_name()
    }

    pub fn save_all(&mut self) {
        if !self.drafts.is_empty() {
            self.status_message = Some((self.t("status.unsettled_before_save"), true));
            return;
        }
        // A save while another operation holds the disk would build its plan against
        // bytes the first one is about to replace. A refusal keeps its busy message in the
        // status strip instead of reporting a generic write failure.
        if self.begin_operation(WorkspaceOperation::Save).is_err() {
            return;
        }
        let result = WorkspaceCoordinator::save_all(self);
        self.end_operation();
        match result {
            Ok(Some(finished)) => {
                self.is_dirty = false;
                self.status_message = Some((
                    self.t("status.saved_version")
                        .replace("{number}", &finished.display_number.to_string()),
                    false,
                ));
            }
            Ok(None) => {
                self.is_dirty = false;
                self.status_message = Some((self.t("status.no_pending_changes"), false));
            }
            Err(e) => {
                error!(error = %e, "failed to save workspace");
                self.status_message = Some((self.t("status.save_failed"), true));
            }
        }
    }

    /// Restores a version through the shared exclusivity guard.
    ///
    /// Restore rewrites every managed file and publishes a new version, so it must not
    /// interleave with a save, an export, or a version delete.
    pub fn restore_version(&mut self, version_id: VersionId) -> Result<VersionRecord, SaveError> {
        self.begin_operation(WorkspaceOperation::Restore)
            .map_err(SaveError::Corrupted)?;
        let result = WorkspaceCoordinator::restore_version(self, version_id);
        self.end_operation();
        result
    }

    pub fn discard_scope(&mut self, scope: DiscardScope) {
        if self.refuse_when_busy().is_err() {
            return;
        }
        match WorkspaceCoordinator::discard_scope(self, scope.clone()) {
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
                self.is_dirty = false;
                self.status_message = Some((self.t("status.pending_discarded"), false));
            }
            Err(e) => {
                error!(error = %e, "failed to discard pending changes");
                let message = if matches!(e, fefw_core::SaveError::DuplicateCharacter(_)) {
                    self.t("status.discard_duplicate_identity")
                } else {
                    self.t("status.discard_failed")
                };
                self.status_message = Some((message, true));
            }
        }
    }

    pub fn sync_active_save_file(&mut self) {
        if let Some(fid) = self.current_file_id
            && let Some(sess) = &self.session
            && let Some(doc) = sess.get_document(fid)
        {
            self.save_file = doc.working_save().ok().cloned();
            return;
        }
        self.save_file = None;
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

    /// Replaces one skill list entry on a unit record through the workspace session.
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
        let file_id = self.active_file_id()?;
        WorkspaceCoordinator::apply_intent(
            self,
            EditIntent::SetUnitSkill {
                file_id,
                record_id,
                list_idx,
                entry_idx,
                skill_id,
            },
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
    }

    /// Appends one combat art or passive skill to a unit record's learned list.
    pub fn add_unit_skill(
        &mut self,
        record_id: OpaqueRecordId,
        list_idx: usize,
        skill_id: u32,
    ) -> Result<(), String> {
        let file_id = self.active_file_id()?;
        WorkspaceCoordinator::apply_intent(
            self,
            EditIntent::AddUnitSkill {
                file_id,
                record_id,
                list_idx,
                skill_id,
            },
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
    }

    /// Removes one entry from a unit record's learned skill list.
    pub fn remove_unit_skill(
        &mut self,
        record_id: OpaqueRecordId,
        list_idx: usize,
        entry_idx: usize,
    ) -> Result<(), String> {
        let file_id = self.active_file_id()?;
        WorkspaceCoordinator::apply_intent(
            self,
            EditIntent::RemoveUnitSkill {
                file_id,
                record_id,
                list_idx,
                entry_idx,
            },
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
    }

    /// Appends one carried item to a unit record's inventory.
    pub fn add_unit_item(&mut self, record_id: OpaqueRecordId, item_id: u32) -> Result<(), String> {
        let file_id = self.active_file_id()?;
        WorkspaceCoordinator::apply_intent(
            self,
            EditIntent::AddUnitItem {
                file_id,
                record_id,
                item_id,
            },
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
    }

    /// Replaces one carried item of a unit record's inventory.
    pub fn replace_unit_item(
        &mut self,
        record_id: OpaqueRecordId,
        entry_idx: usize,
        item_id: u32,
    ) -> Result<(), String> {
        let file_id = self.active_file_id()?;
        WorkspaceCoordinator::apply_intent(
            self,
            EditIntent::ReplaceUnitItem {
                file_id,
                record_id,
                entry_idx,
                item_id,
            },
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
    }

    /// Removes one carried item from a unit record's inventory.
    pub fn remove_unit_item(
        &mut self,
        record_id: OpaqueRecordId,
        entry_idx: usize,
    ) -> Result<(), String> {
        let file_id = self.active_file_id()?;
        WorkspaceCoordinator::apply_intent(
            self,
            EditIntent::RemoveUnitItem {
                file_id,
                record_id,
                entry_idx,
            },
        )
        .map(|_| ())
        .map_err(|error| error.to_string())
    }

    /// All item IID hashes the active language catalog knows, for the inventory picker.
    pub fn known_item_ids(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self
            .catalog
            .read()
            .map(|catalog| catalog.known_item_ids().iter().copied().collect())
            .unwrap_or_default();
        ids.sort_unstable();
        ids
    }

    /// All skill / combat art ids the active language catalog knows, for the picker.
    pub fn known_skill_ids(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self
            .catalog
            .read()
            .map(|catalog| catalog.known_skill_ids().iter().copied().collect())
            .unwrap_or_default();
        ids.sort_unstable();
        ids
    }

    pub fn unit_record_id(&self, unit_idx: usize) -> Option<OpaqueRecordId> {
        let file_id = self.current_file_id?;
        self.session
            .as_ref()?
            .get_document(file_id)?
            .record_index
            .get_record_id(unit_idx)
    }

    /// Person ids already present in the active save file.
    ///
    /// A save holds one record per character identity; the new-record dialog filters these out and
    /// the domain rejects a duplicate before writing any byte.
    pub fn existing_unit_person_ids(&self) -> Vec<u32> {
        self.save_file
            .as_ref()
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
        let result = WorkspaceCoordinator::apply_intent(
            self,
            EditIntent::CreateUnit {
                file_id,
                template_idx,
                pid: person_id,
                class_jid: class_id,
            },
        )
        .map_err(|error| error.to_string())?;
        self.select_structural_result(result)
    }

    pub fn delete_unit(&mut self, record_id: OpaqueRecordId) -> Result<usize, String> {
        let file_id = self.active_file_id()?;
        let previous_index = self.selected_unit_idx;
        let result =
            WorkspaceCoordinator::apply_intent(self, EditIntent::DeleteUnit { file_id, record_id })
                .map_err(|error| error.to_string())?;
        self.capture_structural_dirty_state(&result);

        if !matches!(result, EditResult::Applied { .. }) {
            return Err("Deleting the unit did not change the save.".to_string());
        }

        self.drafts.remove_unit(file_id, record_id);
        let remaining = self.save_file.as_ref().map_or(0, SaveFile::unit_count);
        let selected_index = previous_index.min(remaining.saturating_sub(1));
        self.selected_unit_idx = selected_index;
        Ok(selected_index)
    }

    fn active_file_id(&self) -> Result<FileId, String> {
        self.current_file_id
            .ok_or_else(|| self.t("status.no_file_open"))
    }

    fn select_structural_result(&mut self, result: EditResult) -> Result<usize, String> {
        self.capture_structural_dirty_state(&result);
        let added_record_id = match result {
            EditResult::Applied {
                structure_change:
                    Some(StructureChangeInfo {
                        added_record_id: Some(record_id),
                        ..
                    }),
                ..
            } => record_id,
            _ => return Err("Creating the unit did not produce a stable record.".to_string()),
        };
        let file_id = self.active_file_id()?;
        let selected_index = self
            .session
            .as_ref()
            .and_then(|session| session.get_document(file_id))
            .and_then(|document| document.record_index.get_idx(added_record_id))
            .ok_or_else(|| "The new unit is missing from the record index.".to_string())?;
        self.selected_unit_idx = selected_index;
        Ok(selected_index)
    }

    fn capture_structural_dirty_state(&mut self, result: &EditResult) {
        if matches!(result, EditResult::Applied { .. }) {
            self.is_dirty = true;
        }
    }

    fn apply_numeric_field_edits(
        &mut self,
        record_id: Option<OpaqueRecordId>,
        edits: &[(NumericField, i64)],
    ) -> std::result::Result<NumericBatchOutcome, String> {
        self.refuse_when_busy()?;
        let file_id = self
            .current_file_id
            .ok_or_else(|| "No save file open.".to_string())?;
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| "No active workspace session.".to_string())?;

        let mut prepared_edits = Vec::with_capacity(edits.len());
        for &(field, value) in edits {
            let target = match record_id {
                Some(record_id) => session.record_numeric_target(file_id, record_id, field),
                None => session.numeric_target(file_id, field),
            }
            .map_err(|error| error.to_string())?;
            let snapshot = session
                .read_numeric(&target)
                .map_err(|error| error.to_string())?;
            prepared_edits.push(NumericEdit {
                target,
                expected_value: snapshot.value,
                value,
            });
        }

        let prepared = session
            .prepare_numeric_edits(&prepared_edits)
            .map_err(|error| error.to_string())?;
        let outcome = session
            .publish_numeric_edits(prepared)
            .map_err(|error| error.to_string())?;
        self.sync_active_save_file();
        self.is_dirty = self
            .session
            .as_ref()
            .is_some_and(WorkspaceSession::has_pending_changes);
        self.refresh_toolbar_snapshot();
        Ok(outcome)
    }

    pub fn pending_change_count(&self) -> usize {
        let domain = self
            .session
            .as_ref()
            .map(|session| session.compute_pending_changes().len())
            .unwrap_or(0);
        domain + self.drafts.drafts.len()
    }

    /// Publishes directory counts and slot states together without exposing the app borrow.
    pub fn refresh_toolbar_snapshot(&self) {
        if let Some(snapshot) = self.toolbar_snapshot.as_ref() {
            let slots = self
                .session
                .as_ref()
                .map(|session| {
                    session
                        .documents
                        .iter()
                        .map(|doc| ToolbarSlot {
                            file_id: doc.entry.file_id,
                            path: doc.entry.display_path.clone(),
                            changed: doc.has_changes(),
                            has_drafts: self.drafts.len_for(Some(doc.entry.file_id)) > 0,
                            editable: doc.is_domain_editable(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            snapshot.set(ToolbarSnapshot {
                pending_count: self.pending_change_count(),
                draft_count: self.drafts.drafts.len(),
                slots,
            });
        }
    }

    pub fn current_gold(&self) -> u32 {
        self.save_file
            .as_ref()
            .and_then(|s| s.economy().ok())
            .flatten()
            .map(|e| e.gold)
            .unwrap_or(0)
    }

    pub fn current_renown(&self) -> u32 {
        self.save_file
            .as_ref()
            .and_then(|s| s.economy().ok())
            .flatten()
            .map(|e| e.renown)
            .unwrap_or(0)
    }

    pub fn current_karma(&self) -> u32 {
        self.save_file
            .as_ref()
            .and_then(|s| s.economy().ok())
            .flatten()
            .map(|e| e.karma_shards)
            .unwrap_or(0)
    }

    /// Set a specific duplicate-hash flag occurrence through the typed intent.
    pub fn set_flag_at(
        &mut self,
        map_index: usize,
        entry_index: usize,
        hash: u32,
        value: i32,
    ) -> Result<(), String> {
        self.refuse_when_busy()?;
        let file_id = self.active_file_id()?;
        let session = self
            .session
            .as_mut()
            .ok_or_else(|| "No active workspace session".to_string())?;
        let intent = EditIntent::SetFlag {
            file_id,
            flag_hash: hash,
            value,
            occurrence: Some((map_index, entry_index)),
        };
        let result = session.apply_intent(intent).map_err(|e| e.to_string())?;
        self.sync_active_save_file();
        self.is_dirty = self.is_dirty();
        self.refresh_toolbar_snapshot();
        if let EditResult::Applied { .. } = result {
            self.status_message = Some((self.t("status.command_succeeded"), false));
        }
        Ok(())
    }

    pub fn set_support_points(&mut self, pair_hash: u32, points: u32) -> Result<(), String> {
        let file_id = self.active_file_id()?;
        let known_hashes = self
            .catalog
            .read()
            .map_err(|_| "Catalog is unavailable.".to_string())?
            .support_point_hashes()
            .clone();
        let result = WorkspaceCoordinator::apply_intent(
            self,
            EditIntent::SetSupportPairPoints {
                file_id,
                pair_hash,
                points: points.min(fefw_core::domain::MAX_SUPPORT_POINTS),
                known_hashes,
            },
        )
        .map_err(|error| error.to_string())?;
        self.is_dirty = self.is_dirty();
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
        let known_hashes = self
            .catalog
            .read()
            .map_err(|_| "Catalog is unavailable.".to_string())?
            .support_point_hashes()
            .clone();
        let points = points
            .iter()
            .map(|&(hash, value)| (hash, value.min(fefw_core::domain::MAX_SUPPORT_POINTS)))
            .collect();
        WorkspaceCoordinator::apply_intent(
            self,
            EditIntent::SetSupportPairPointsBatch {
                file_id,
                points,
                known_hashes,
            },
        )
        .map_err(|error| error.to_string())?;
        self.is_dirty = self.is_dirty();
        Ok(())
    }

    /// Projects the active save and catalog into the canonical `ConvoyTopology`.
    ///
    /// The bridge owns the save-derived rule projection, so this adapter only gathers the
    /// parsed save and the active catalog. A projection failure stays read-only instead of
    /// guessing rules.
    #[must_use]
    pub fn convoy_topology_for(&self, file_id: FileId) -> ConvoyTopology {
        let Some(session) = &self.session else {
            return ConvoyTopology::unknown();
        };
        let Some(doc) = session.get_document(file_id) else {
            return ConvoyTopology::unknown();
        };
        let Ok(save) = doc.working_save() else {
            return ConvoyTopology::unknown();
        };
        let Ok(catalog) = self.catalog.read() else {
            return ConvoyTopology::unknown();
        };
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
        let session = self.session.as_ref()?;
        let file_id = self.current_file_id?;
        let topology = self.convoy_topology_for(file_id);
        let doc = session.get_document(file_id)?.clone();
        let single_doc = WorkspaceSession {
            workspace_id: session.workspace_id,
            session_id: session.session_id,
            folder_generation: session.folder_generation,
            root_path: session.root_path.clone(),
            coverage: session.coverage.clone(),
            baseline_manifest_hash: session.baseline_manifest_hash,
            documents: vec![doc],
            session_revision: session.session_revision,
        };
        WorkspaceApplication::from_session(single_doc)
            .with_topology(topology)
            .file_snapshot(file_id)
            .ok()
    }

    /// Submits a typed [`EditorIntent`] through [`WorkspaceApplication`] with the
    /// active bridged topology and synchronizes UI state on commit.
    pub fn submit_editor_intent(
        &mut self,
        intent: EditorIntent,
    ) -> std::result::Result<EditorOutcome, WorkspaceActionError> {
        if let Some(busy) = self.busy_operation {
            return Err(WorkspaceActionError::Busy {
                operation: busy.as_str(),
            });
        }
        let file_id = intent.binding().file_id();
        let topology = self.convoy_topology_for(file_id);
        let session = self
            .session
            .take()
            .ok_or(WorkspaceActionError::MissingFile { file_id })?;
        let mut app = WorkspaceApplication::from_session(session).with_topology(topology);
        let result = app.submit_intent(intent);
        self.session = Some(app.into_session());
        if matches!(result, Ok(EditorOutcome::Committed { .. })) {
            self.sync_active_save_file();
            self.is_dirty = self.is_dirty();
            self.refresh_toolbar_snapshot();
        }
        result
    }

    /// Atomically applies multi-slot convoy updates (multi-copy regular adds or batch stack Q).
    pub fn apply_convoy_batch_slots(
        &mut self,
        file_id: FileId,
        updates: BTreeMap<usize, (u32, u16)>,
    ) -> Result<EditResult, String> {
        let result = WorkspaceCoordinator::apply_intent(
            self,
            EditIntent::ReplaceConvoySlots { file_id, updates },
        )
        .map_err(|error| error.to_string())?;
        self.is_dirty = self.is_dirty();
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
            self.switch_file(target_file);
        }
        let target = field_id.and_then(|id| DraftLocateTarget::from_field(id, record_id));
        if let Some(ref locate) = target {
            let tab = match locate {
                DraftLocateTarget::Units { record_id }
                | DraftLocateTarget::Skills { record_id } => {
                    if let Some(idx) = self.record_index_for(*record_id) {
                        self.selected_unit_idx = idx;
                    }
                    Tab::Units
                }
                DraftLocateTarget::Convoy { .. } => Tab::Convoy,
                DraftLocateTarget::Economy | DraftLocateTarget::Settings => Tab::Economy,
                DraftLocateTarget::Supports => Tab::Supports,
                DraftLocateTarget::Flags => Tab::Flags,
            };
            self.active_tab = tab;
            self.active_view = ActiveView::Editor(tab);
            self.navigation.active_tab = tab;
            self.navigation.active_view = ActiveView::Editor(tab);
        }
        self.pending_locate = target;
    }

    fn record_index_for(&self, record_id: OpaqueRecordId) -> Option<usize> {
        let fid = self.current_file_id?;
        self.session
            .as_ref()?
            .get_document(fid)?
            .record_index
            .get_idx(record_id)
    }
}
