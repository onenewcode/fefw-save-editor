//! Central AppState, workspace stores, and reactive projections.

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use tracing::{error, info, warn};

use fefw_assets::CatalogResolver;
use fefw_core::app::commands::{
    Command, MaxAllConvoyCommand, RepairConvoyCommand, SetGameSettingsCommand, SetGoldCommand,
    SetKarmaCommand, SetRenownCommand,
};
use fefw_core::app::workspace::changes::DiscardScope;
use fefw_core::app::workspace::identity::{FileId, SessionId, WorkspaceId};
use fefw_core::app::workspace::session::WorkspaceSession;
use fefw_core::domain::preset::UnitPreset;
use fefw_core::domain::{Difficulty, GameMode, SaveFile};
use fefw_core::infra::history::HistoryRepository;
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
    pub i18n: Arc<UiI18n>,
    pub catalog: Arc<RwLock<CatalogResolver>>,
    pub current_language: String,
    pub theme_mode: ThemeMode,
    pub game_folder: Option<PathBuf>,
    pub available_slots: Vec<SlotInfo>,
    pub active_slot_idx: usize,
    pub config: AppConfig,

    // Active domain working copy for views
    pub save_file: Option<SaveFile>,
    pub selected_unit_idx: usize,
    pub convoy_search: String,
    pub flag_search: String,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(dead_code)]
impl AppState {
    pub fn new() -> Self {
        let i18n = Arc::new(UiI18n::new());
        let current_language = i18n.current_locale();
        let mut status_message = if i18n.list_locales().is_empty() {
            Some((NO_UI_LOCALES_MESSAGE.to_string(), true))
        } else {
            None
        };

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
            status_message = Some((format!("Failed to load language catalog: {error}"), true));
        }

        let config = AppConfig::load();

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
            i18n,
            catalog: Arc::new(RwLock::new(catalog)),
            current_language,
            theme_mode: ThemeMode::System,
            game_folder: None,
            available_slots: Vec::new(),
            active_slot_idx: 0,
            config,

            save_file: None,
            selected_unit_idx: 0,
            convoy_search: String::new(),
            flag_search: String::new(),
        }
    }

    pub fn load_last_session(&mut self) -> bool {
        if let Some(last_folder) = self.config.last_game_folder.clone()
            && last_folder.is_dir()
        {
            return self.load_folder(last_folder);
        } else if let Some(last_file) = self.config.last_save_file.clone()
            && let Some(parent) = last_file.parent()
            && parent.is_dir()
        {
            return self.load_folder(parent.to_path_buf());
        }
        false
    }

    pub fn set_app_language(&mut self, code: &str) -> bool {
        if !self.i18n.set_locale(code) {
            return false;
        }

        self.current_language = self.i18n.current_locale();
        if let Some(locale) = self.i18n.active_locale()
            && let Ok(mut catalog) = self.catalog.write()
        {
            if let Err(error) = catalog.load_active_language(locale.catalog_code()) {
                warn!(
                    locale = %code,
                    catalog = locale.catalog_code(),
                    error = %error,
                    "failed to switch language catalog"
                );
                self.status_message =
                    Some((format!("Failed to switch language catalog: {error}"), true));
            } else {
                info!(
                    locale = %code,
                    catalog = locale.catalog_code(),
                    "switched UI and catalog language"
                );
            }
        }
        self.config.current_language = Some(self.current_language.clone());
        self.config.save();
        true
    }

    pub fn set_theme_mode(&mut self, mode: ThemeMode) {
        self.theme_mode = mode;
        self.config.theme_mode = Some(
            match mode {
                ThemeMode::System => "system",
                ThemeMode::Light => "light",
                ThemeMode::Dark => "dark",
            }
            .to_string(),
        );
        self.config.save();
    }

    pub fn t(&self, key: &str) -> String {
        self.i18n.t(key).to_string()
    }

    pub fn unit_name(&self, person_id: u32, fallback_idx: Option<usize>) -> String {
        if let Ok(cat) = self.catalog.read() {
            cat.unit_name(person_id).to_string()
        } else if let Some(idx) = fallback_idx {
            format!("Unit #{}", idx + 1)
        } else {
            format!("Unit 0x{person_id:08X}")
        }
    }

    pub fn item_name(&self, item_id: u32) -> String {
        if let Ok(cat) = self.catalog.read() {
            cat.item_name(item_id).to_string()
        } else {
            format!("Item 0x{item_id:08X}")
        }
    }

    pub fn item_kind(&self, item_id: u32) -> &'static str {
        if let Ok(cat) = self.catalog.read() {
            cat.item_info(item_id)
                .map(|info| info.item_kind().as_str())
                .unwrap_or("Item")
        } else {
            "Item"
        }
    }

    pub fn job_name(&self, job_id: u32) -> String {
        if let Ok(cat) = self.catalog.read() {
            cat.job_name(job_id).to_string()
        } else {
            format!("Class 0x{job_id:08X}")
        }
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

    pub fn history_depth(&self) -> (usize, usize) {
        // Application-level Undo/Redo is removed in redesign.
        (0, 0)
    }

    pub fn undo(&mut self) -> Result<Option<String>, String> {
        // Redesign contract: Undo is replaced by Scoped Discard.
        Err(
            "Application-level Undo is replaced by Scoped Discard in the interaction redesign."
                .to_string(),
        )
    }

    pub fn redo(&mut self) -> Result<Option<String>, String> {
        // Redesign contract: Redo is replaced by Version History Restore.
        Err("Application-level Redo is replaced by Version History Restore in the interaction redesign.".to_string())
    }

    pub fn load_path(&mut self, path: PathBuf) {
        if path.is_dir() {
            self.load_folder(path);
        } else if let Some(parent) = path.parent() {
            // Open parent directory as workspace folder, then focus on this file
            if self.load_folder(parent.to_path_buf())
                && let Some(fname) = path.file_name().and_then(|n| n.to_str())
            {
                let matching_id = self.session.as_ref().and_then(|sess| {
                    sess.documents
                        .iter()
                        .find(|d| d.entry.display_path == fname)
                        .map(|d| d.entry.file_id)
                });
                if let Some(fid) = matching_id {
                    self.switch_file(fid);
                }
            }
        }
    }

    pub fn load_folder(&mut self, folder: PathBuf) -> bool {
        match WorkspaceCoordinator::open_folder(self, folder.clone()) {
            Ok(_) => {
                self.config.last_game_folder = Some(folder);
                self.config.save();
                true
            }
            Err(e) => {
                self.status_message = Some((format!("Failed to open folder: {}", e), true));
                false
            }
        }
    }

    pub fn switch_file(&mut self, file_id: FileId) {
        self.current_file_id = Some(file_id);
        self.sync_active_save_file();
    }

    pub fn switch_slot(&mut self, target_idx: usize) -> bool {
        if target_idx < self.available_slots.len() {
            let slot = &self.available_slots[target_idx];
            let matching_id = self.session.as_ref().and_then(|sess| {
                sess.documents
                    .iter()
                    .find(|d| d.entry.display_path == slot.name)
                    .map(|d| d.entry.file_id)
            });
            if let Some(fid) = matching_id {
                self.active_slot_idx = target_idx;
                self.switch_file(fid);
                return true;
            }
        }
        false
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
        if let Some(slot) = self.available_slots.get(self.active_slot_idx) {
            slot.name.clone()
        } else if let Some(fid) = self.current_file_id {
            self.session
                .as_ref()
                .and_then(|s| s.get_document(fid))
                .map(|d| d.entry.display_path.clone())
                .unwrap_or_else(|| "Unknown".to_string())
        } else {
            "No File".to_string()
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

    pub fn save_current(&mut self) {
        self.save_all();
    }

    pub fn save_all(&mut self) {
        match WorkspaceCoordinator::save_all(self) {
            Ok(SaveOutcome::Saved { display_number, .. }) => {
                self.is_dirty = false;
                self.status_message = Some((format!("Saved version #{display_number}."), false));
            }
            Ok(SaveOutcome::NoChange) => {
                self.is_dirty = false;
                self.status_message = Some(("No pending changes to save.".to_string(), false));
            }
            Err(e) => {
                self.status_message = Some((format!("Save failed: {}", e), true));
            }
        }
    }

    pub fn discard_scope(&mut self, scope: DiscardScope) {
        match WorkspaceCoordinator::discard_scope(self, scope) {
            Ok(_) => {
                self.is_dirty = false;
                self.status_message = Some(("Pending changes discarded.".to_string(), false));
            }
            Err(e) => {
                self.status_message = Some((format!("Discard failed: {}", e), true));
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

    pub fn dispatch_command(&mut self, mut cmd: Box<dyn Command>) -> Result<String, String> {
        let desc = cmd.describe();
        if let Some(save) = &mut self.save_file {
            match cmd.execute(save) {
                Ok(()) => {
                    self.is_dirty = true;
                    self.sync_from_active_save_file();
                    let msg = format!("✓ {desc}");
                    self.status_message = Some((msg.clone(), false));
                    info!(command = %desc, "executed command successfully");
                    Ok(msg)
                }
                Err(e) => {
                    let err = format!("Command execution failed: {e}");
                    self.status_message = Some((err.clone(), true));
                    error!(command = %desc, error = %e, "command execution failed");
                    Err(err)
                }
            }
        } else {
            let err = "No save file open.".to_string();
            self.status_message = Some((err.clone(), true));
            Err(err)
        }
    }

    fn run_command<C: Command + 'static>(
        &mut self,
        mut cmd: C,
        ok_msg: impl FnOnce() -> String,
        action_name: &'static str,
    ) {
        let desc = cmd.describe();
        if let Some(save) = &mut self.save_file {
            match cmd.execute(save) {
                Ok(()) => {
                    self.is_dirty = true;
                    self.sync_from_active_save_file();
                    let msg = ok_msg();
                    self.status_message = Some((msg, false));
                    info!(action = action_name, command = %desc, "executed action successfully");
                }
                Err(e) => {
                    self.status_message =
                        Some((format!("Failed to execute {action_name}: {e}"), true));
                    error!(action = action_name, command = %desc, error = %e, "action execution failed");
                }
            }
        } else {
            self.status_message = Some(("No save file open.".to_string(), true));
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

    pub fn repair_convoy(&mut self) {
        let cmd = RepairConvoyCommand::new();
        let _ = self.dispatch_command(Box::new(cmd));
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
}
