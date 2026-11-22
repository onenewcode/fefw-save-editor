//! Context-owned workspace, draft and feedback lifetimes above the application session.

use std::collections::BTreeSet;
use std::path::PathBuf;

use nsh_core::prelude::*;

use crate::application::workspace::{FileId, OpaqueRecordId};
use crate::components::{pick_game_folder, save_action::save_workspace};
use crate::state::{
    ActiveView, AppState, DraftLocateTarget, JobOutcome, NavigationStore, Tab, dispatch,
};
use crate::ui::ToastFeedback;
use crate::views::{convoy::ConvoyPartition, units::unit_growth::UnitSection};

/// Which persistent navigation action should regain focus after an overlay closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusReturn {
    Folder,
    Details,
    Settings,
}

/// Draft presentation signals; field drafts themselves remain in the workspace adapter.
#[derive(Clone, Copy)]
pub struct DraftsStore {
    pub dirty: Signal<bool>,
    pub revision: Signal<u64>,
}

impl DraftsStore {
    pub fn new(state: Stored<AppState>) -> Self {
        Self {
            dirty: signal(state.with(|app| app.is_dirty())),
            revision: signal(0),
        }
    }

    pub fn get() -> Self {
        use_context().expect("the app root provides DraftsStore")
    }
}

/// The one reactive feedback source shared by every editor action.
#[derive(Clone, Copy)]
pub struct FeedbackStore {
    pub message: Signal<Option<(String, bool)>>,
    pub toasts: ToastFeedback,
}

impl FeedbackStore {
    pub fn new(initial: Option<(String, bool)>) -> Self {
        let message = signal_with(initial, SignalEquals::Never);
        Self {
            message,
            toasts: ToastFeedback::new(),
        }
    }

    pub fn get() -> Self {
        use_context().expect("the app root provides FeedbackStore")
    }

    pub fn clear(self) {
        self.message.set(None);
        self.toasts.clear();
    }

    pub fn success(self, message: String) {
        self.toasts.push(message.clone());
        self.message.set(Some((message, false)));
    }

    pub fn error(self, message: String) {
        self.message.set(Some((message, true)));
    }
}

/// Workspace lifecycle, stable document identity and root-owned background completions.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkspaceStatus {
    pub committed_count: usize,
    pub draft_count: usize,
    pub slots: Vec<WorkspaceSlot>,
    pub dirty_unit_records: BTreeSet<(FileId, OpaqueRecordId)>,
}

impl WorkspaceStatus {
    #[must_use]
    pub const fn change_count(&self) -> usize {
        self.committed_count + self.draft_count
    }

    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.change_count() > 0
    }

    pub(crate) fn capture(state: &AppState) -> Self {
        let pending = state
            .workspace()
            .map(|session| session.compute_pending_changes())
            .unwrap_or_default();
        let slots = state.workspace().map_or_else(Vec::new, |session| {
            session
                .documents()
                .iter()
                .map(|document| WorkspaceSlot {
                    file_id: document.entry().file_id,
                    path: document.entry().display_path.clone(),
                    changed: document.has_changes(),
                    has_drafts: state.drafts.len_for(document.entry().file_id) > 0,
                    editable: document.is_domain_editable(),
                })
                .collect()
        });
        let dirty_unit_records = pending
            .diffs
            .iter()
            .filter_map(|diff| diff.record_id.map(|record| (diff.file_id, record)))
            .chain(state.drafts.iter().filter_map(|(_, draft)| {
                draft.unit_record().map(|record| (draft.file_id(), record))
            }))
            .collect();
        Self {
            committed_count: pending.len(),
            draft_count: state.drafts.len(),
            slots,
            dirty_unit_records,
        }
    }
}

/// One document's current presence in the save-slot selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceSlot {
    pub file_id: FileId,
    pub path: String,
    pub changed: bool,
    pub has_drafts: bool,
    pub editable: bool,
}

#[derive(Clone, Copy)]
pub struct WorkspaceStore {
    pub state: Stored<AppState>,
    pub revision: Signal<u64>,
    pub generation: Signal<u64>,
    pub current_file: Memo<Option<FileId>>,
    pub has_workspace: Signal<bool>,
    pub snapshot: Signal<WorkspaceStatus>,
    pub saving: Signal<bool>,
    pub folder_open: Signal<bool>,
    pub folder_path: Signal<String>,
    pub folder_error: Signal<Option<String>>,
    pub change_folder_open: Signal<bool>,
    pub quit_open: Signal<bool>,
    pub return_focus: Signal<Option<FocusReturn>>,
    pub folder_trigger: Stored<Option<ElementRef>>,
    pub details_trigger: Stored<Option<ElementRef>>,
    pub settings_trigger: Stored<Option<ElementRef>>,
    owner: Stored<Owner>,
    navigation: NavigationStore,
    drafts: DraftsStore,
    feedback: FeedbackStore,
}

impl WorkspaceStore {
    pub fn new(
        state: Stored<AppState>,
        navigation: NavigationStore,
        drafts: DraftsStore,
        feedback: FeedbackStore,
    ) -> Self {
        let snapshot = signal(state.with(|app| WorkspaceStatus::capture(app)));
        let revision = signal(0u64);
        let generation = signal(0u64);
        let session = stored(state.with(|app| {
            app.workspace()
                .map(|session| (session.workspace_id(), session.session_id()))
        }));
        let current_file = computed(move || {
            let _ = revision.get();
            state.with(|app| app.current_file_id)
        });
        let store = Self {
            state,
            revision,
            generation,
            current_file,
            has_workspace: signal(state.with(|app| app.workspace().is_some())),
            snapshot,
            saving: signal(false),
            folder_open: signal(false),
            folder_path: signal(state.with(|app| {
                app.config
                    .last_game_folder
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_default()
            })),
            folder_error: signal(None),
            change_folder_open: signal(false),
            quit_open: signal(false),
            return_focus: signal(None),
            folder_trigger: stored(None),
            details_trigger: stored(None),
            settings_trigger: stored(None),
            owner: stored(Owner::current()),
            navigation,
            drafts,
            feedback,
        };
        effect(move || {
            let _ = (revision.get(), drafts.revision.get(), drafts.dirty.get());
            let identity = state.with(|app| {
                app.workspace()
                    .map(|session| (session.workspace_id(), session.session_id()))
            });
            if session.with(|previous| *previous != identity) {
                session.replace(identity);
                navigation.reset();
                generation.update(|generation| *generation = generation.wrapping_add(1));
            }
            snapshot.set(state.with(|app| WorkspaceStatus::capture(app)));
            let locate = state.with(|app| {
                app.pending_locate
                    .take()
                    .map(|target| (target, app.current_file_id, app.selected_unit_idx))
            });
            if let Some((target, Some(file), index)) = locate {
                let document = navigation.document(file);
                let tab = match target {
                    DraftLocateTarget::Units { .. }
                    | DraftLocateTarget::Skills { .. }
                    | DraftLocateTarget::Inventory { .. } => {
                        document.selected_unit.set(index);
                        document.roster_query.set(String::new());
                        document.unit_section.set(match target {
                            DraftLocateTarget::Skills { .. } => UnitSection::Skills,
                            DraftLocateTarget::Inventory { .. } => UnitSection::Inventory,
                            _ => UnitSection::Profile,
                        });
                        Tab::Units
                    }
                    DraftLocateTarget::Convoy {
                        partition_index,
                        slot_index,
                    } => {
                        document
                            .convoy_partition
                            .set(ConvoyPartition::from_index(partition_index));
                        document.convoy_selected.set(slot_index);
                        document.convoy.query.set(String::new());
                        document.convoy.category.set(0);
                        document.convoy.page.set(0);
                        Tab::Convoy
                    }
                    DraftLocateTarget::Economy | DraftLocateTarget::Settings => Tab::Economy,
                    DraftLocateTarget::Supports => Tab::Supports,
                    DraftLocateTarget::Flags => Tab::Flags,
                };
                navigation.navigate(ActiveView::Editor(tab), Some(file));
            }
        });
        store
    }

    pub fn get() -> Self {
        use_context().expect("the app root provides WorkspaceStore")
    }

    /// Root lifetime for worker completions that must survive leaving their starting view.
    pub fn owner(self) -> Owner {
        self.owner.with(|owner| *owner)
    }

    pub fn editable(self) -> bool {
        let file = self.current_file.get();
        self.snapshot.with(|snapshot| {
            snapshot
                .slots
                .iter()
                .any(|slot| Some(slot.file_id) == file && slot.editable)
        })
    }

    pub fn select_file(self, file: FileId) {
        if self.state.with(|app| app.busy_operation.get().is_some()) {
            return;
        }
        let editable = self.state.with(|app| {
            app.select_file(file);
            app.active_save().is_some()
        });
        batch(|| {
            self.navigation.details_open.set(false);
            let route = if editable {
                ActiveView::Editor(self.navigation.document(file).active_tab.get_untracked())
            } else {
                ActiveView::FileContent
            };
            self.navigation.navigate(route, Some(file));
            self.revision
                .update(|revision| *revision = revision.wrapping_add(1));
        });
    }

    pub fn request_folder(self) {
        if self.state.with(|app| app.is_dirty()) {
            self.change_folder_open.set(true);
        } else {
            self.pick_folder();
        }
    }

    pub fn pick_folder(self) {
        self.owner.with(|owner| {
            pick_game_folder(
                *owner,
                self.state,
                self.folder_open,
                self.folder_path,
                self.folder_error,
                move |path| self.load_folder(path),
            );
        });
    }

    pub fn confirm_folder(self) {
        let path = self.folder_path.get_untracked();
        let folder = PathBuf::from(path.trim());
        if path.trim().is_empty() || !folder.is_dir() {
            self.folder_error.set(Some(
                self.state
                    .with(|app| app.t("directory_dialog.invalid_path")),
            ));
        } else {
            self.load_folder(folder);
        }
    }

    pub fn load_folder(self, folder: PathBuf) {
        self.folder_path.set(folder.display().to_string());
        let job = match self.state.with(|app| app.begin_open(folder)) {
            Ok(job) => job,
            Err(message) => {
                self.folder_error.set(Some(message.clone()));
                self.feedback.error(message);
                self.folder_open.set(true);
                return;
            }
        };
        self.feedback
            .success(self.state.with(|app| app.t("status.open_in_progress")));
        self.owner.with(|owner| {
            owner.run(|| {
                dispatch(
                    self.state.with(|state| state.lifetime_guard.clone()),
                    move || job.execute(),
                    move |outcome| {
                        let installed = self.state.with(|app| match outcome {
                            JobOutcome::Done(Ok(opened)) => {
                                app.finish_open(opened);
                                Ok(())
                            }
                            JobOutcome::Done(Err(_)) | JobOutcome::WorkerFailed => {
                                app.abort_open();
                                Err(app.t("status.open_failed"))
                            }
                        });
                        match installed {
                            Ok(()) => self.apply_workspace_change(),
                            Err(message) => {
                                self.folder_error.set(Some(message.clone()));
                                self.feedback.error(message);
                                self.folder_open.set(true);
                            }
                        }
                    },
                );
            })
        });
    }

    /// Applies one successful workspace replacement without per-view reset glue.
    pub fn apply_workspace_change(self) {
        batch(|| {
            self.feedback.clear();
            self.folder_error.set(None);
            self.folder_open.set(false);
            self.has_workspace
                .set(self.state.with(|app| app.workspace().is_some()));
            self.drafts.dirty.set(self.state.with(|app| app.is_dirty()));
            self.revision
                .update(|revision| *revision = revision.wrapping_add(1));
        });
    }

    pub fn save(self) {
        self.owner.with(|owner| {
            owner.run(|| {
                save_workspace(
                    self.state,
                    self.feedback,
                    self.drafts.dirty,
                    self.drafts.revision,
                    self.saving,
                );
            })
        });
    }

    pub fn restore_focus(self) {
        let trigger = match self.return_focus.get_untracked() {
            Some(FocusReturn::Folder) => self.folder_trigger.with(|trigger| *trigger),
            Some(FocusReturn::Details) => self.details_trigger.with(|trigger| *trigger),
            Some(FocusReturn::Settings) => self.settings_trigger.with(|trigger| *trigger),
            None => None,
        };
        if let Some(trigger) = trigger {
            trigger.focus();
        }
    }
}
