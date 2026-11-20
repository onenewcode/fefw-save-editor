//! Central AppState, workspace stores, and reactive projections.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use tracing::{error, info, warn};

use fefw_assets::{CatalogResolver, FlagCategory, ItemKind, JobChoice, UnitChoice};
use fefw_core::app::commands::{
    Command, MaxAllConvoyCommand, RepairConvoyCommand, SetFlagCommand, SetGameSettingsCommand,
    SetGoldCommand, SetKarmaCommand, SetRenownCommand,
};
use fefw_core::app::workspace::changes::DiscardScope;
use fefw_core::app::workspace::identity::{FileId, OpaqueRecordId, SessionId, WorkspaceId};
use fefw_core::app::workspace::session::WorkspaceSession;
use fefw_core::app::workspace::{
    EditIntent, EditResult, NumericBatchOutcome, NumericEdit, NumericField, StructureChangeInfo,
};
use fefw_core::domain::preset::UnitPreset;
use fefw_core::domain::{Difficulty, GameMode, SaveFile};
use fefw_core::error::SaveError;
use fefw_core::infra::history::HistoryRepository;
use fefw_core::infra::history::version::{VersionId, VersionRecord, VersionSourceKind};
use fefw_core::infra::sniffer::SlotInfo;

use crate::config::AppConfig;
use crate::i18n::UiI18n;
use crate::state::drafts::DraftTable;
use crate::state::history::HistoryViewState;
use crate::state::navigation::{ActiveView, NavigationState, Tab};
use crate::state::operations::{SaveOutcome, WorkspaceCoordinator};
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
#[allow(dead_code)]
pub struct AppState {
    pub workspace_root: Option<PathBuf>,
    pub workspace_id: Option<WorkspaceId>,
    pub session_id: Option<SessionId>,
    pub session: Option<WorkspaceSession>,
    pub history_repo: Option<HistoryRepository>,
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceOperation {
    Open,
    Save,
    Restore,
    Discard,
}

impl WorkspaceOperation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Save => "save",
            Self::Restore => "restore",
            Self::Discard => "discard",
        }
    }
}

/// Runs one workspace operation, publishing a busy status and refusing overlaps.
///
/// The guard clears on every exit path, so a failed operation never leaves the editor
/// permanently "busy". Callers keep their existing result handling; this only serialises.
pub fn run_exclusive<T>(
    state: &mut AppState,
    operation: WorkspaceOperation,
    body: impl FnOnce(&mut AppState) -> Result<T, SaveError>,
) -> Result<T, SaveError> {
    if let Some(current) = state.busy_operation {
        return Err(SaveError::Corrupted(format!(
            "a workspace {} is already in progress",
            current.as_str()
        )));
    }
    state.busy_operation = Some(operation);
    let result = body(state);
    state.busy_operation = None;
    result
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(dead_code)]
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
    pub fn save_config(&self) {
        self.config.save_to(&self.config_file());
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
            self.status_message = Some((message, true));
            return false;
        };
        // Validate the UI bundle for the requested locale before committing anything.
        if !self.i18n.bundle_available(code) {
            let message = self.t("status.language_switch_failed");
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
            let message = self.t("status.language_switch_failed");
            self.status_message = Some((message, true));
            return false;
        }

        // Commit: UI locale, then the already-validated catalog, then the preference.
        if !self.i18n.set_locale(code) {
            let message = self.t("status.language_switch_failed");
            self.status_message = Some((message, true));
            return false;
        }
        if let Ok(mut live) = self.catalog.write() {
            *live = probe;
        }
        self.current_language = self.i18n.current_locale();
        self.config.current_language = Some(self.current_language.clone());
        self.save_config();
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
        self.save_config();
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

    pub fn load_folder(&mut self, folder: PathBuf) -> bool {
        if let Some(busy) = self.busy_operation {
            let message = self
                .t("status.operation_busy")
                .replace("{operation}", busy.as_str());
            self.status_message = Some((message, true));
            return false;
        }
        match run_exclusive(self, WorkspaceOperation::Open, |state| {
            WorkspaceCoordinator::open_folder(state, folder.clone())
        }) {
            Ok(_) => {
                self.config.last_game_folder = Some(folder);
                self.save_config();
                true
            }
            Err(e) => {
                error!(error = %e, "failed to open save folder");
                self.status_message = Some((self.t("status.open_failed"), true));
                false
            }
        }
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

    pub fn save_current(&mut self) {
        self.save_all();
    }

    pub fn save_all(&mut self) {
        if !self.drafts.is_empty() {
            self.status_message = Some((self.t("status.unsettled_before_save"), true));
            return;
        }
        if let Some(busy) = self.busy_operation {
            // A save while another operation holds the disk would build its plan against
            // bytes the first one is about to replace.
            let message = self
                .t("status.operation_busy")
                .replace("{operation}", busy.as_str());
            self.status_message = Some((message, true));
            return;
        }
        match run_exclusive(self, WorkspaceOperation::Save, |state| {
            WorkspaceCoordinator::save_all(state)
        }) {
            Ok(SaveOutcome::Saved { display_number, .. }) => {
                self.is_dirty = false;
                self.status_message = Some((
                    self.t("status.saved_version")
                        .replace("{number}", &display_number.to_string()),
                    false,
                ));
            }
            Ok(SaveOutcome::NoChange) => {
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
    /// interleave with a save or another restore.
    pub fn restore_version(&mut self, version_id: VersionId) -> Result<VersionRecord, SaveError> {
        if let Some(busy) = self.busy_operation {
            let message = self
                .t("status.operation_busy")
                .replace("{operation}", busy.as_str());
            self.status_message = Some((message, true));
            return Err(SaveError::Corrupted(format!(
                "a workspace {} is already in progress",
                busy.as_str()
            )));
        }
        run_exclusive(self, WorkspaceOperation::Restore, |state| {
            WorkspaceCoordinator::restore_version(state, version_id)
        })
    }

    pub fn discard_scope(&mut self, scope: DiscardScope) {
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

    pub fn sync_from_active_save_file(&mut self) {
        if let (Some(fid), Some(save)) = (self.current_file_id, &self.save_file)
            && let Some(sess) = &mut self.session
            && let Some(doc) = sess.get_document_mut(fid)
        {
            doc.parsed_working = Some(save.clone());
            doc.revision = doc.revision.next();
            sess.session_revision += 1;
        }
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

    pub fn dispatch_command(&mut self, mut cmd: Box<dyn Command>) -> Result<String, String> {
        let desc = cmd.describe();
        let success_message = self.t("status.command_succeeded");
        let failure_message = self.t("status.command_failed");
        if let Some(save) = &mut self.save_file {
            match cmd.execute(save) {
                Ok(()) => {
                    self.is_dirty = true;
                    self.sync_from_active_save_file();
                    self.status_message = Some((success_message.clone(), false));
                    info!(command = %desc, "executed command successfully");
                    self.refresh_toolbar_snapshot();
                    Ok(success_message)
                }
                Err(e) => {
                    self.status_message = Some((failure_message.clone(), true));
                    error!(command = %desc, error = %e, "command execution failed");
                    Err(failure_message)
                }
            }
        } else {
            let message = self.t("status.no_file_open");
            self.status_message = Some((message.clone(), true));
            Err(message)
        }
    }

    fn run_command<C: Command + 'static>(
        &mut self,
        mut cmd: C,
        _ok_msg: impl FnOnce() -> String,
        action_name: &'static str,
    ) {
        let desc = cmd.describe();
        let success_message = self.t("status.command_succeeded");
        let failure_message = self.t("status.command_failed");
        if let Some(save) = &mut self.save_file {
            match cmd.execute(save) {
                Ok(()) => {
                    self.is_dirty = true;
                    self.sync_from_active_save_file();
                    self.status_message = Some((success_message, false));
                    info!(action = action_name, command = %desc, "executed action successfully");
                }
                Err(e) => {
                    self.status_message = Some((failure_message, true));
                    error!(action = action_name, command = %desc, error = %e, "action execution failed");
                }
            }
        } else {
            self.status_message = Some((self.t("status.no_file_open"), true));
        }
    }

    pub fn save_as_file(&mut self, _target_path: PathBuf) {
        self.save_all();
    }

    pub fn set_gold(&mut self, amount: u32) {
        let cmd = SetGoldCommand::new(amount);
        self.run_command(cmd, || format!("Treasury Gold set to {amount} G"), "gold");
    }

    pub fn set_renown(&mut self, amount: u32) {
        let cmd = SetRenownCommand::new(amount);
        self.run_command(cmd, || format!("Renown set to {amount} pts"), "renown");
    }

    pub fn set_karma(&mut self, amount: u32) {
        let cmd = SetKarmaCommand::new(amount);
        self.run_command(cmd, || format!("Karma Shards set to {amount}"), "karma");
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

    pub fn set_difficulty(&mut self, diff: u8) {
        if let Some(save) = &mut self.save_file {
            let current = save.settings().unwrap_or_default();
            let cmd = SetGameSettingsCommand::new(diff, current.mode, current.playthrough);
            self.run_command(
                cmd,
                || {
                    format!(
                        "Game Difficulty set to {} ({diff})",
                        Difficulty::from_raw(diff).name()
                    )
                },
                "difficulty",
            );
        }
    }

    pub fn set_mode(&mut self, mode: u8) {
        if let Some(save) = &mut self.save_file {
            let current = save.settings().unwrap_or_default();
            let cmd = SetGameSettingsCommand::new(current.difficulty, mode, current.playthrough);
            self.run_command(
                cmd,
                || {
                    format!(
                        "Game Mode set to {} ({mode})",
                        GameMode::from_raw(mode).name()
                    )
                },
                "mode",
            );
        }
    }

    pub fn set_playthrough(&mut self, playthrough: u8) {
        if let Some(save) = &mut self.save_file {
            let current = save.settings().unwrap_or_default();
            let cmd = SetGameSettingsCommand::new(current.difficulty, current.mode, playthrough);
            self.run_command(
                cmd,
                || format!("Game Playthrough set to {playthrough}"),
                "playthrough",
            );
        }
    }

    pub fn set_settings(&mut self, diff: u8, mode: u8, pt: u8) {
        if self.save_file.is_some() {
            let cmd = SetGameSettingsCommand::new(diff, mode, pt);
            self.run_command(
                cmd,
                || format!("Game Settings updated: Diff {diff}, Mode {mode}, Pt {pt}"),
                "settings",
            );
        }
    }

    pub fn repair_convoy(&mut self) -> Result<(), String> {
        let cmd = RepairConvoyCommand::new();
        self.dispatch_command(Box::new(cmd)).map(|_| ())
    }

    pub fn max_all_convoy_qty(&mut self) {
        let cmd = MaxAllConvoyCommand::new();
        let _ = self.dispatch_command(Box::new(cmd));
    }

    pub fn apply_preset(&mut self, preset: &UnitPreset) {
        if let Some(save) = &mut self.save_file {
            let idx = self.selected_unit_idx;
            match preset.apply(save, idx) {
                Ok(()) => {
                    self.sync_from_active_save_file();
                    info!(preset = %preset.name, unit_idx = idx, "applied preset to unit in UI state");
                    self.status_message = Some((
                        format!("Applied preset '{}' to unit #{}", preset.name, idx + 1),
                        false,
                    ));
                }
                Err(e) => {
                    error!(error = %e, preset = %preset.name, unit_idx = idx, "failed to apply preset");
                    self.status_message = Some((
                        format!("Failed to apply preset '{}': {e}", preset.name),
                        true,
                    ));
                }
            }
        }
    }

    pub fn set_flag(&mut self, hash: u32, value: i32) -> Result<(), String> {
        let file_id = self.active_file_id().ok();
        if let Some(file_id) = file_id
            && let Some(session) = self.session.as_mut()
        {
            let intent = EditIntent::SetFlag {
                file_id,
                flag_hash: hash,
                value,
                occurrence: None,
            };
            let result = session.apply_intent(intent).map_err(|e| e.to_string())?;
            self.sync_active_save_file();
            self.is_dirty = self.is_dirty();
            self.refresh_toolbar_snapshot();
            if let EditResult::Applied { .. } = result {
                self.status_message = Some((self.t("status.command_succeeded"), false));
            }
            Ok(())
        } else {
            let cmd = SetFlagCommand::new(hash, value);
            self.run_command(cmd, || format!("Flag 0x{hash:08X} set to {value}"), "flag");
            self.status_message = Some((self.t("status.command_succeeded"), false));
            Ok(())
        }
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
}
