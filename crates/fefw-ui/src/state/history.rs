//! History and version management UI state.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use fefw_core::app::workspace::WorkspaceId;
use fefw_core::infra::history::HistoryRepository;
use fefw_core::infra::history::annotation::{AnnotationResult, validate_annotation_length};
use fefw_core::infra::history::version::{VersionComparison, VersionId, VersionRecord};
use uuid::Uuid;

/// History view sub-mode or target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(dead_code)]
pub enum HistorySubMode {
    #[default]
    List,
    Compare,
    RestorePreview,
    RecycleBin,
    Export,
    Note,
    CleanupPreview,
}

/// State tracking version list, comparisons, restore previews, and note drafts.
#[derive(Debug)]
#[allow(dead_code)]
pub struct HistoryViewState {
    pub sub_mode: HistorySubMode,
    pub versions: Vec<VersionRecord>,
    pub selected_version_id: Option<VersionId>,
    pub compare_version_id: Option<VersionId>,
    pub cleanup_version_id: Option<VersionId>,
    pub active_comparison: Option<VersionComparison>,
    pub is_trash_view: bool,
    pub note_draft: Option<NoteEditSession>,
    pub export_target_dir: Option<PathBuf>,
    pub catalog_revision: u64,
    pub return_note_focus: Option<VersionId>,
    pub search_query: String,
    pub sort_descending: bool,
    pub batch_selected: std::collections::HashSet<VersionId>,
    note_job: Option<NoteSaveJob>,
}

impl Default for HistoryViewState {
    fn default() -> Self {
        Self {
            sub_mode: HistorySubMode::List,
            versions: Vec::new(),
            selected_version_id: None,
            compare_version_id: None,
            cleanup_version_id: None,
            active_comparison: None,
            is_trash_view: false,
            note_draft: None,
            export_target_dir: None,
            catalog_revision: 0,
            return_note_focus: None,
            search_query: String::new(),
            sort_descending: true,
            batch_selected: std::collections::HashSet::new(),
            note_job: None,
        }
    }
}

/// A fresh identity for each opening of the note editor, independent of game edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoteEditSessionId(Uuid);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoteTarget {
    pub workspace_id: WorkspaceId,
    pub version_id: VersionId,
}

/// An immutable request snapshot. Retries reuse every field, including the operation ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteSaveRequest {
    pub session_id: NoteEditSessionId,
    pub target: NoteTarget,
    pub input_generation: u64,
    pub annotation_op_id: Uuid,
    pub expected_revision: u32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteSaveState {
    Idle,
    Saving(NoteSaveRequest),
    Failed {
        request: NoteSaveRequest,
        error: String,
    },
    Conflict {
        revision: u32,
        note: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NoteEditError {
    #[error("A note save is already in progress. You can continue typing while it finishes.")]
    Saving,
    #[error("Finish composing text before saving or closing the note.")]
    Composing,
    #[error("The note exceeds 1,000 characters. Your full text has been kept.")]
    TooLong,
    #[error("Retry the previous save first; its original text and request are preserved.")]
    RetryRequired,
    #[error("Review the latest saved note before choosing which text to keep.")]
    Conflict,
    #[error("Resume or close the existing note editor before editing another version.")]
    AnotherEditor,
    #[error("This note editor is no longer active.")]
    StaleSession,
}

/// Owns text for the whole editing session, rather than for a mounted input widget.
#[derive(Debug, Clone)]
pub struct NoteEditSession {
    id: NoteEditSessionId,
    target: NoteTarget,
    version_number: u32,
    workspace_path: PathBuf,
    history_dir: PathBuf,
    text: String,
    saved_text: String,
    generation: u64,
    confirmed_generation: u64,
    revision: u32,
    is_composing: bool,
    composition_text: String,
    save_state: NoteSaveState,
    saved_once: bool,
}

impl NoteEditSession {
    pub fn new(version: &VersionRecord, workspace_path: PathBuf, history_dir: PathBuf) -> Self {
        let text = version.note.clone().unwrap_or_default();
        Self {
            id: NoteEditSessionId(Uuid::new_v4()),
            target: NoteTarget {
                workspace_id: version.workspace_uuid,
                version_id: version.version_id,
            },
            version_number: version.display_number,
            workspace_path,
            history_dir,
            saved_text: text.clone(),
            text,
            generation: 0,
            confirmed_generation: 0,
            revision: version.annotation_revision,
            is_composing: false,
            composition_text: String::new(),
            save_state: NoteSaveState::Idle,
            saved_once: false,
        }
    }

    pub fn id(&self) -> NoteEditSessionId {
        self.id
    }

    pub fn target(&self) -> NoteTarget {
        self.target
    }

    pub fn version_number(&self) -> u32 {
        self.version_number
    }

    pub fn workspace_path(&self) -> &std::path::Path {
        &self.workspace_path
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn saved_text(&self) -> &str {
        &self.saved_text
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn confirmed_generation(&self) -> u64 {
        self.confirmed_generation
    }

    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub fn is_composing(&self) -> bool {
        self.is_composing
    }

    pub fn composition_text(&self) -> &str {
        &self.composition_text
    }

    pub fn save_state(&self) -> &NoteSaveState {
        &self.save_state
    }

    pub fn is_saving(&self) -> bool {
        matches!(self.save_state, NoteSaveState::Saving(_))
    }

    pub fn has_unsaved_changes(&self) -> bool {
        self.is_composing
            || self.generation != self.confirmed_generation
            || self.text != self.saved_text
    }

    pub fn can_finish(&self) -> bool {
        matches!(self.save_state, NoteSaveState::Idle) && !self.has_unsaved_changes()
    }

    pub fn can_cancel(&self) -> bool {
        !self.is_saving() && !self.is_composing
    }

    pub fn can_save(&self) -> bool {
        matches!(self.save_state, NoteSaveState::Idle)
            && !self.is_composing
            && validate_annotation_length(&self.text)
    }

    pub fn status_message(&self) -> String {
        match &self.save_state {
            NoteSaveState::Saving(_) => "Saving note… You can continue typing.".into(),
            NoteSaveState::Failed { error, .. } => {
                format!("Save failed: {error} Your text is kept.")
            }
            NoteSaveState::Conflict { .. } => {
                "Another edit was saved. Review both notes before choosing what to keep.".into()
            }
            NoteSaveState::Idle if self.is_composing => {
                "Finish composing text before saving or closing the note.".into()
            }
            NoteSaveState::Idle if !validate_annotation_length(&self.text) => {
                NoteEditError::TooLong.to_string()
            }
            NoteSaveState::Idle if self.saved_once && self.has_unsaved_changes() => {
                "Previous note saved; newer input is still unsaved.".into()
            }
            NoteSaveState::Idle if self.has_unsaved_changes() => "Unsaved note.".into(),
            NoteSaveState::Idle if self.saved_once => {
                "Note saved. Choose Done when finished.".into()
            }
            NoteSaveState::Idle => "Enter adds a new line. Saving a blank note clears it.".into(),
        }
    }

    pub fn set_text(&mut self, text: &str) {
        self.advance_generation();
        self.text = text.to_owned();
    }

    /// Preedit is separate from committed input text; it must never be appended to it.
    pub fn set_composition(&mut self, composing: bool, preedit: &str) {
        self.advance_generation();
        self.is_composing = composing;
        self.composition_text = preedit.to_owned();
    }

    fn advance_generation(&mut self) {
        self.generation = self
            .generation
            .checked_add(1)
            .expect("note input generation exhausted");
    }

    fn validate_submission(&self) -> Result<(), NoteEditError> {
        if self.is_saving() {
            return Err(NoteEditError::Saving);
        }
        if self.is_composing {
            return Err(NoteEditError::Composing);
        }
        if !validate_annotation_length(&self.text) {
            return Err(NoteEditError::TooLong);
        }
        Ok(())
    }

    pub fn begin_save(&mut self) -> Result<NoteSaveRequest, NoteEditError> {
        self.validate_submission()?;
        match self.save_state {
            NoteSaveState::Failed { .. } => return Err(NoteEditError::RetryRequired),
            NoteSaveState::Conflict { .. } => return Err(NoteEditError::Conflict),
            _ => {}
        }
        let request = NoteSaveRequest {
            session_id: self.id,
            target: self.target,
            input_generation: self.generation,
            annotation_op_id: Uuid::new_v4(),
            expected_revision: self.revision,
            text: self.text.clone(),
        };
        self.save_state = NoteSaveState::Saving(request.clone());
        Ok(request)
    }

    pub fn retry_save(&mut self) -> Result<NoteSaveRequest, NoteEditError> {
        if self.is_saving() {
            return Err(NoteEditError::Saving);
        }
        if self.is_composing {
            return Err(NoteEditError::Composing);
        }
        let NoteSaveState::Failed { request, .. } = &self.save_state else {
            return Err(NoteEditError::RetryRequired);
        };
        // Later input may be invalid; retrying still sends the original valid snapshot.
        let request = request.clone();
        self.save_state = NoteSaveState::Saving(request.clone());
        Ok(request)
    }

    pub fn keep_local_and_retry(&mut self) -> Result<NoteSaveRequest, NoteEditError> {
        self.validate_submission()?;
        let NoteSaveState::Conflict { revision, note } = &self.save_state else {
            return Err(NoteEditError::Conflict);
        };
        self.revision = *revision;
        self.saved_text = note.clone();
        self.save_state = NoteSaveState::Idle;
        self.begin_save()
    }

    pub fn adopt_latest(&mut self) -> Result<(), NoteEditError> {
        if self.is_saving() {
            return Err(NoteEditError::Saving);
        }
        if self.is_composing {
            return Err(NoteEditError::Composing);
        }
        let NoteSaveState::Conflict { revision, note } = &self.save_state else {
            return Err(NoteEditError::Conflict);
        };
        self.revision = *revision;
        self.saved_text = note.clone();
        self.text = note.clone();
        self.advance_generation();
        self.confirmed_generation = self.generation;
        self.save_state = NoteSaveState::Idle;
        Ok(())
    }

    /// Applies exactly one matching response. Neither success nor failure replaces input.
    pub fn receive(
        &mut self,
        request: &NoteSaveRequest,
        result: Result<AnnotationResult, String>,
    ) -> bool {
        if request.session_id != self.id
            || request.target != self.target
            || !matches!(&self.save_state, NoteSaveState::Saving(active) if active == request)
        {
            return false;
        }
        let (revision, saved_text) = match result {
            Ok(AnnotationResult::Updated {
                version_id,
                new_revision,
                note,
            }) if version_id == self.target.version_id
                && new_revision >= self.revision
                && note == request.text =>
            {
                (new_revision, note)
            }
            Ok(AnnotationResult::NoChange {
                version_id,
                revision,
            }) if version_id == self.target.version_id && revision >= self.revision => {
                (revision, request.text.clone())
            }
            Ok(AnnotationResult::Conflict {
                version_id,
                current_revision,
                current_note,
            }) if version_id == self.target.version_id && current_revision >= self.revision => {
                self.save_state = NoteSaveState::Conflict {
                    revision: current_revision,
                    note: current_note,
                };
                return true;
            }
            Ok(_) => return false,
            Err(error) => {
                self.save_state = NoteSaveState::Failed {
                    request: request.clone(),
                    error,
                };
                return true;
            }
        };
        self.saved_text = saved_text;
        self.revision = revision;
        self.confirmed_generation = request.input_generation;
        self.saved_once = true;
        self.save_state = NoteSaveState::Idle;
        true
    }
}

#[derive(Debug, Clone, Copy)]
pub enum NoteSaveAction {
    Save,
    Retry,
    KeepLocalAfterReview,
}

#[derive(Debug)]
struct NoteSaveJob {
    request: NoteSaveRequest,
    receiver: Receiver<Result<AnnotationResult, String>>,
}

impl HistoryViewState {
    pub fn begin_note(
        &mut self,
        version: &VersionRecord,
        workspace_path: PathBuf,
        history_dir: PathBuf,
    ) -> Result<NoteEditSessionId, NoteEditError> {
        if let Some(draft) = &self.note_draft {
            if draft.target.workspace_id == version.workspace_uuid
                && draft.target.version_id == version.version_id
            {
                return Ok(draft.id);
            }
            if !draft.can_finish() {
                return Err(NoteEditError::AnotherEditor);
            }
        }
        let draft = NoteEditSession::new(version, workspace_path, history_dir);
        let id = draft.id;
        self.note_draft = Some(draft);
        Ok(id)
    }

    pub fn submit_note(
        &mut self,
        id: NoteEditSessionId,
        action: NoteSaveAction,
    ) -> Result<(), NoteEditError> {
        let draft = self
            .note_draft
            .as_mut()
            .filter(|draft| draft.id == id)
            .ok_or(NoteEditError::StaleSession)?;
        let request = match action {
            NoteSaveAction::Save => draft.begin_save()?,
            NoteSaveAction::Retry => draft.retry_save()?,
            NoteSaveAction::KeepLocalAfterReview => draft.keep_local_and_retry()?,
        };
        let history_dir = draft.history_dir.clone();
        let worker_request = request.clone();
        let (sender, receiver) = mpsc::channel();
        // Only this editor's single request owns a worker. It never reads game files.
        let started = std::thread::Builder::new()
            .name("fefw-note-save".into())
            .spawn(move || {
                let result =
                    HistoryRepository::open(history_dir, worker_request.target.workspace_id)
                        .and_then(|mut repo| {
                            repo.update_annotation(
                                worker_request.target.version_id,
                                &worker_request.annotation_op_id.to_string(),
                                worker_request.expected_revision,
                                &worker_request.text,
                            )
                        })
                        .map_err(|error| error.to_string());
                let _ = sender.send(result);
            });
        match started {
            Ok(_) => self.note_job = Some(NoteSaveJob { request, receiver }),
            Err(error) => {
                draft.receive(&request, Err(error.to_string()));
            }
        }
        Ok(())
    }

    /// Nonblocking receipt collection; the mailbox survives the note pane's owner.
    pub fn poll_note_save(&mut self) -> bool {
        let Some(job) = &self.note_job else {
            return false;
        };
        let result = match job.receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                Err("The save worker stopped without a result. Retry the original request.".into())
            }
        };
        let job = self.note_job.take().expect("note job was just checked");
        let Some(draft) = &mut self.note_draft else {
            return false;
        };
        let mut applied = draft.receive(&job.request, result);
        if !applied
            && matches!(&draft.save_state, NoteSaveState::Saving(active) if active == &job.request)
        {
            // This mailbox has ended; an inconsistent receipt must not leave the UI busy forever.
            applied = draft.receive(
                &job.request,
                Err(
                    "The save response did not match the request. Retry the original request."
                        .into(),
                ),
            );
        }
        if applied && matches!(draft.save_state, NoteSaveState::Idle) {
            for version in &mut self.versions {
                if version.workspace_uuid == draft.target.workspace_id
                    && version.version_id == draft.target.version_id
                    && version.annotation_revision <= draft.revision
                {
                    version.note = Some(draft.saved_text.clone());
                    version.annotation_revision = draft.revision;
                }
            }
            self.catalog_revision = self.catalog_revision.wrapping_add(1);
        }
        applied
    }

    pub fn close_note(&mut self, id: NoteEditSessionId, discard_unsaved: bool) -> bool {
        let Some(draft) = self.note_draft.as_ref().filter(|draft| draft.id == id) else {
            return false;
        };
        if !(if discard_unsaved {
            draft.can_cancel()
        } else {
            draft.can_finish()
        }) {
            return false;
        }
        self.return_note_focus = Some(draft.target.version_id);
        self.note_draft = None;
        true
    }
}
