//! Application-owned save transaction.
//!
//! [`prepare_session_save`] freezes the workspace binding, plan, payload bytes, and
//! post-save baselines; [`SaveSnapshot::execute`] runs the disk transaction off the
//! adapter thread; [`finish_session_save`] accepts the baselines only when the frozen
//! binding still matches the live session.

use std::path::{Path, PathBuf};

use crate::application::history::{VersionId, VersionRecord};
use crate::application::storage::history::HistoryRepository;
use crate::application::storage::persist::{
    self, ExecutionOutcome, PlanAction, PlanActionKind, SavePlan,
};
use crate::application::storage::workspace_reader::CapturedFile;
use fefw_core::domain::{FileId, PathKey};
use fefw_core::error::SaveError;
use fefw_core::infra::hash::content_sha256;

use crate::application::workspace::editor_actions::WorkspaceActionError;
use crate::application::workspace::read_model::WorkspaceBinding;
use crate::application::workspace::session::WorkspaceSession;

/// Disk result of one save completion.
///
/// `NotWritten` and `RolledBack` differ in whether the workspace may have been
/// touched: a rollback means the planned writes were applied and then restored
/// from pre-images.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DiskOutcome {
    NotWritten,
    Committed,
    RolledBack,
    RecoveryRequired,
}

/// Binding captured by the draft-table owner before a save is prepared.
///
/// [`prepare_session_save`] rejects a guard whose binding no longer matches the
/// session, so a plan is never built from a workspace the adapter already left.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DraftTableGuard {
    binding: WorkspaceBinding,
}

impl DraftTableGuard {
    /// Captures a draft guard for the current workspace binding.
    #[must_use]
    pub fn new(binding: WorkspaceBinding) -> Self {
        Self { binding }
    }

    /// Returns the workspace binding captured by the draft table owner.
    #[must_use]
    pub fn binding(&self) -> &WorkspaceBinding {
        &self.binding
    }
}

/// One document's accepted post-save baseline.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct SaveDocumentBaseline {
    file_id: FileId,
    path_key: PathKey,
    post_sha256: [u8; 32],
    post_bytes: Vec<u8>,
}

/// Owned, immutable save request produced by [`prepare_session_save`].
///
/// The snapshot carries everything a blocking worker needs: the frozen workspace
/// identity, the save plan, the exact payload bytes, and the post-save baselines.
/// Executing it never borrows the application or the workspace session.
pub struct SaveSnapshot {
    generation: u64,
    binding: WorkspaceBinding,
    root: PathBuf,
    history_dir: PathBuf,
    plan: SavePlan,
    payload: Vec<CapturedFile>,
    baselines: Vec<SaveDocumentBaseline>,
}

impl SaveSnapshot {
    /// Returns the session revision frozen at preparation time.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Executes the transaction on the current thread with a fresh history handle.
    ///
    /// The application is never borrowed: adapters may move this value to a blocking
    /// worker or another thread.
    #[must_use]
    pub fn execute(self) -> SaveCompletion {
        let mut history =
            match HistoryRepository::open(&self.history_dir, self.binding.workspace_id()) {
                Ok(history) => history,
                Err(error) => return self.into_completion(ExecutionOutcome::NotWritten(error)),
            };
        let outcome =
            persist::execute_save_outcome(&self.root, &self.plan, &self.payload, &mut history);
        self.into_completion(outcome)
    }

    fn into_completion(self, outcome: ExecutionOutcome) -> SaveCompletion {
        let (disk, record, error) = match outcome {
            ExecutionOutcome::Committed { record, .. } => {
                (DiskOutcome::Committed, Some(record), None)
            }
            ExecutionOutcome::NotWritten(error) => (DiskOutcome::NotWritten, None, Some(error)),
            ExecutionOutcome::RolledBack(error) => (DiskOutcome::RolledBack, None, Some(error)),
            ExecutionOutcome::RecoveryRequired { error, .. } => {
                (DiskOutcome::RecoveryRequired, None, Some(error))
            }
        };
        SaveCompletion {
            generation: self.generation,
            binding: self.binding,
            disk,
            record,
            error,
            baselines: self.baselines,
        }
    }
}

/// Typed result of executing one prepared save off the main thread.
pub struct SaveCompletion {
    generation: u64,
    binding: WorkspaceBinding,
    disk: DiskOutcome,
    record: Option<VersionRecord>,
    error: Option<SaveError>,
    baselines: Vec<SaveDocumentBaseline>,
}

impl SaveCompletion {
    /// Returns the session revision frozen at preparation time.
    #[must_use]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Reports what the transaction actually did on disk.
    #[must_use]
    pub fn disk(&self) -> DiskOutcome {
        self.disk
    }

    /// Returns the workspace binding frozen when this completion was prepared.
    #[must_use]
    pub fn binding(&self) -> &WorkspaceBinding {
        &self.binding
    }
}

/// Outcome of one save preparation attempt.
pub enum PrepareSave {
    /// Nothing is pending; identities were reconciled and no transaction is needed.
    NoChange {
        /// The current session revision after identity reconciliation.
        generation: u64,
    },
    /// A prepared transaction that the caller owns until it is submitted or aborted.
    Saving(Box<SaveSnapshot>),
}

/// Result of committing a save completion to the owned session.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SaveFinished {
    /// The session revision after the accepted baseline advanced.
    pub generation: u64,
    /// Published version identity.
    pub version_id: VersionId,
    /// Monotonic display number of the version.
    pub display_number: u32,
}

/// Builds one save transaction from a borrowed session.
///
/// The adapter supplies the draft guard captured from [`WorkspaceSession::binding`];
/// a guard from another workspace state is rejected before any candidate is built.
/// A prepared transaction freezes the session revision, plan, payload bytes, and
/// post-save baselines so it can run on a blocking worker.
///
/// # Errors
///
/// Returns a stale-guard, missing-history, or domain/codec error.
pub fn prepare_session_save(
    session: &mut WorkspaceSession,
    history_dir: Option<&Path>,
    draft_guard: DraftTableGuard,
) -> Result<PrepareSave, WorkspaceActionError> {
    let current = WorkspaceBinding::from_session(session);
    if draft_guard.binding() != &current {
        return Err(WorkspaceActionError::StaleDraftGuard {
            expected: Box::new(draft_guard.binding().clone()),
            actual: Box::new(current),
        });
    }
    if !session.has_pending_changes() {
        let mut identities_changed = false;
        for document in &mut session.documents {
            identities_changed |= document.reconcile_unchanged_records();
        }
        if identities_changed {
            session.session_revision += 1;
        }
        return Ok(PrepareSave::NoChange {
            generation: session.session_revision,
        });
    }
    let history_dir = history_dir
        .ok_or(WorkspaceActionError::MissingHistoryDir)?
        .to_path_buf();
    let binding = WorkspaceBinding::from_session(session);
    let workspace_id = binding.workspace_id();
    let root = session.root_path().to_path_buf();
    let mut actions = Vec::new();
    let mut payload = Vec::new();
    let mut baselines = Vec::new();
    for document in &mut session.documents {
        let encoded = document
            .encode_working()
            .map_err(|source| WorkspaceActionError::Transaction { source })?;
        let post_sha256 = content_sha256(&encoded);
        let entry = document.entry.clone();
        if post_sha256 != entry.content_sha256 {
            actions.push(PlanAction {
                path_key: entry.path_key.clone(),
                kind: PlanActionKind::Replace {
                    pre_sha256: entry.content_sha256,
                    post_sha256,
                    byte_len: encoded.len() as u64,
                },
            });
            payload.push(CapturedFile {
                file_id: entry.file_id,
                path_key: entry.path_key.clone(),
                display_path: entry.display_path.clone(),
                byte_len: encoded.len() as u64,
                content_sha256: post_sha256,
                bytes: encoded.clone(),
                capability: entry.capability.clone(),
            });
            baselines.push(SaveDocumentBaseline {
                file_id: entry.file_id,
                path_key: entry.path_key,
                post_sha256,
                post_bytes: encoded,
            });
        } else {
            let bytes = document.working_bytes().to_vec();
            actions.push(PlanAction {
                path_key: entry.path_key.clone(),
                kind: PlanActionKind::Preserve {
                    sha256: entry.content_sha256,
                },
            });
            payload.push(CapturedFile {
                file_id: entry.file_id,
                path_key: entry.path_key.clone(),
                display_path: entry.display_path.clone(),
                byte_len: entry.byte_len,
                content_sha256: entry.content_sha256,
                bytes: bytes.clone(),
                capability: entry.capability.clone(),
            });
            baselines.push(SaveDocumentBaseline {
                file_id: entry.file_id,
                path_key: entry.path_key,
                post_sha256: entry.content_sha256,
                post_bytes: bytes,
            });
        }
    }
    Ok(PrepareSave::Saving(Box::new(SaveSnapshot {
        generation: session.session_revision,
        binding,
        root,
        history_dir,
        plan: SavePlan::new(workspace_id, actions),
        payload,
        baselines,
    })))
}

/// Commits one save completion into a borrowed session.
///
/// The frozen binding is the proof that no accepted edit, session reopen, or folder
/// change landed between preparation and completion; a session that moved on is
/// rejected, and a rollback failure reports [`WorkspaceActionError::RecoveryRequired`].
///
/// # Errors
///
/// Returns a stale-completion, recovery-required, or transaction error.
pub fn finish_session_save(
    session: &mut WorkspaceSession,
    completion: SaveCompletion,
) -> Result<SaveFinished, WorkspaceActionError> {
    let current = WorkspaceBinding::from_session(session);
    if completion.generation != current.session_revision || completion.binding != current {
        return Err(WorkspaceActionError::StaleCompletion);
    }
    match completion.disk {
        DiskOutcome::Committed => {
            let record = completion
                .record
                .ok_or(WorkspaceActionError::StaleCompletion)?;
            for baseline in &completion.baselines {
                if let Some(document) = session.get_document_mut(baseline.file_id) {
                    document.accept_saved(baseline.post_bytes.clone(), baseline.post_sha256);
                }
            }
            session.baseline_manifest_hash = record.manifest_hash;
            session.session_revision += 1;
            Ok(SaveFinished {
                generation: session.session_revision,
                version_id: record.version_id,
                display_number: record.display_number,
            })
        }
        DiskOutcome::RecoveryRequired => Err(WorkspaceActionError::RecoveryRequired {
            source: completion.error.unwrap_or_else(|| {
                SaveError::Corrupted(
                    "save transaction left the workspace in a recovery state".to_string(),
                )
            }),
        }),
        DiskOutcome::NotWritten | DiskOutcome::RolledBack => {
            Err(WorkspaceActionError::Transaction {
                source: completion.error.unwrap_or_else(|| {
                    SaveError::Corrupted(
                        "save transaction failed without a reported cause".to_string(),
                    )
                }),
            })
        }
    }
}
