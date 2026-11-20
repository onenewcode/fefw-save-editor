//! WorkspaceCoordinator: sequential coordinator for workspace actions, intents, save, restore, export.

use std::path::{Path, PathBuf};

use fefw_core::app::workspace::changes::{DiscardScope, PendingChangeSet};
use fefw_core::app::workspace::coverage::CoveragePolicy;
use fefw_core::app::workspace::editing::{EditIntent, EditResult};
use fefw_core::app::workspace::identity::{FileId, FolderGeneration, SessionId, WorkspaceId};
use fefw_core::app::workspace::session::WorkspaceSession;
use fefw_core::error::{Result, SaveError};
use fefw_core::infra::export::ExportCoordinator;
use fefw_core::infra::hash::content_sha256;
use fefw_core::infra::history::HistoryRepository;
use fefw_core::infra::history::version::{VersionId, VersionRecord};
use fefw_core::infra::persist::{self, PlanAction, PlanActionKind, SavePlan};
use fefw_core::infra::sniffer::SlotInfo;
use fefw_core::infra::workspace_reader::{CapturedFile, FileCapability, WorkspaceReader};

use crate::state::workspace::AppState;

pub struct WorkspaceCoordinator;

/// Result of saving the full workspace after input validation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    NoChange,
    Saved {
        version_id: VersionId,
        display_number: u32,
    },
}

/// Everything a save needs, owned and free of view handles.
///
/// The engine builds this from live state, hands it to a blocking worker, and applies the
/// returned record — so the disk and `redb` work never runs inside an NSH engine turn.
/// Every field is `Send`, and the job carries the generation it was built at so a result that
/// arrives after another operation changed the workspace is recognised as stale.
pub struct SaveJob {
    workspace_root: PathBuf,
    workspace_id: WorkspaceId,
    history_dir: PathBuf,
    generation: u64,
    plan: SavePlan,
    payload: Vec<CapturedFile>,
}

impl SaveJob {
    /// Runs the transaction on a blocking thread and returns the published version.
    ///
    /// Opens its own repository handle from `history_dir`; the shared registry makes this
    /// reuse the live handle instead of contending for the file lock.
    pub fn execute(self) -> Result<(u64, VersionRecord)> {
        let mut history = HistoryRepository::open(&self.history_dir, self.workspace_id)?;
        let record = persist::execute_save(
            &self.workspace_root,
            &self.plan,
            &self.payload,
            &mut history,
        )?;
        Ok((self.generation, record))
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The payload this job will write, kept for the post-save baseline update.
    pub fn payload_clone(&self) -> Vec<CapturedFile> {
        self.payload.clone()
    }

    /// Post-save baselines for the documents this job wrote.
    pub fn accepted_files(
        &self,
    ) -> impl Iterator<Item = (&fefw_core::app::workspace::PathKey, &CapturedFile)> {
        self.payload.iter().map(|file| (&file.path_key, file))
    }
}

/// Everything opening a folder needs, owned and free of view handles.
///
/// `execute` runs recovery, capture and the first-baseline publish on a blocking thread; the
/// engine applies the returned session with `apply_open`. The engine re-opens the repository,
/// which reuses the process-wide handle instead of redoing the transaction.
pub struct OpenJob {
    folder_path: PathBuf,
    workspace_id: WorkspaceId,
    history_dir: PathBuf,
}

/// The result of an off-thread open, ready to install into `AppState`.
pub struct OpenedWorkspace {
    folder_path: PathBuf,
    workspace_id: WorkspaceId,
    session: WorkspaceSession,
    slots: Vec<SlotInfo>,
    /// The repository the worker already opened; the engine adopts it instead of reopening,
    /// so the exact handle that recovered and published is the one the session uses.
    history: HistoryRepository,
}

impl OpenJob {
    /// Builds the job for a folder, or rejects a path that is not a directory up front.
    ///
    /// `app_dir` is the running app's own directory: the caller passes the one its state captured
    /// at startup instead of resolving it here, so an app never reads the process environment
    /// after construction.
    pub fn new(folder_path: PathBuf, app_dir: &Path) -> Result<Self> {
        if !folder_path.is_dir() {
            return Err(SaveError::Corrupted(format!(
                "Path is not a directory: {:?}",
                folder_path
            )));
        }
        let workspace_id = WorkspaceId::from_folder_path(&folder_path);
        let history_dir = app_dir.join("history").join(workspace_id.to_string());
        Ok(Self {
            folder_path,
            workspace_id,
            history_dir,
        })
    }

    pub fn folder_path(&self) -> &PathBuf {
        &self.folder_path
    }

    /// Runs recovery, capture and the baseline publish on a blocking thread.
    pub fn execute(self) -> Result<OpenedWorkspace> {
        let policy = CoveragePolicy::managed_files_v2();
        let reader = WorkspaceReader::with_default_config();
        let mut history = HistoryRepository::open(&self.history_dir, self.workspace_id)?;
        persist::recover_pending(&self.folder_path, &history)?;
        let captured = reader.capture_workspace(
            &self.folder_path,
            self.workspace_id,
            FolderGeneration::initial(),
            &policy,
        )?;
        if captured.files.is_empty() {
            return Err(SaveError::Corrupted(
                "the directory contains no managed files".to_string(),
            ));
        }
        if history.list_versions()?.is_empty() {
            history.publish_initial_baseline(&captured.files)?;
        }
        let session = WorkspaceSession::from_captured(captured, SessionId::new())?;
        let mut slots = Vec::new();
        for doc in &session.documents {
            slots.push(SlotInfo {
                path: self.folder_path.join(doc.entry.path_key.as_relative_path()),
                name: doc.entry.display_path.clone(),
                is_auto: false,
                has_backup: false,
                mtime: 0,
                file_id: Some(doc.entry.file_id.0),
            });
        }
        Ok(OpenedWorkspace {
            folder_path: self.folder_path,
            workspace_id: self.workspace_id,
            session,
            slots,
            history,
        })
    }
}

/// A history write (version deletion) with owned inputs, runnable on a blocking thread.
///
/// Deletion rewrites the `redb` tables and garbage-collects objects; doing it inside the
/// engine turn stalls every frame. The job carries the directory and workspace id so the
/// worker opens the same repository the engine holds (shared registry) and reports a plain
/// count the engine installs.
pub struct HistoryDeleteJob {
    history_dir: PathBuf,
    workspace_id: WorkspaceId,
    version_ids: Vec<VersionId>,
}

impl HistoryDeleteJob {
    pub fn new(
        history_dir: PathBuf,
        workspace_id: WorkspaceId,
        version_ids: Vec<VersionId>,
    ) -> Self {
        Self {
            history_dir,
            workspace_id,
            version_ids,
        }
    }

    pub fn execute(self) -> Result<usize> {
        let mut history = HistoryRepository::open(&self.history_dir, self.workspace_id)?;
        history.delete_versions(&self.version_ids)
    }
}

/// A version export with owned inputs, runnable on a blocking thread.
///
/// Export reads the version's objects and writes a package directory; large workspaces make
/// that a real disk cost, so it runs off the engine turn and returns just the package path.
pub struct ExportJob {
    history_dir: PathBuf,
    workspace_id: WorkspaceId,
    version_id: VersionId,
    destination: PathBuf,
    display_name: String,
}

impl ExportJob {
    pub fn execute(self) -> Result<PathBuf> {
        let history = HistoryRepository::open(&self.history_dir, self.workspace_id)?;
        let package = ExportCoordinator::export_version(
            &history,
            self.version_id,
            &self.destination,
            &self.display_name,
        )?;
        Ok(package.package_root)
    }
}

impl WorkspaceCoordinator {
    /// Builds an export job from live state for the given version and destination.
    pub fn prepare_export(
        state: &AppState,
        version_id: VersionId,
        destination: PathBuf,
        display_name: String,
    ) -> Result<ExportJob> {
        let history = state
            .history_repo
            .as_ref()
            .ok_or_else(|| SaveError::Corrupted("No history repository open".to_string()))?;
        let history_dir = history.history_dir().to_path_buf();
        let workspace_id = state
            .workspace_id
            .ok_or_else(|| SaveError::Corrupted("No active workspace ID".to_string()))?;
        Ok(ExportJob {
            history_dir,
            workspace_id,
            version_id,
            destination,
            display_name,
        })
    }

    /// Builds a delete job from live state, or reports why the workspace is not deletable.
    pub fn prepare_history_delete(
        state: &AppState,
        version_ids: Vec<VersionId>,
    ) -> Result<HistoryDeleteJob> {
        let history = state
            .history_repo
            .as_ref()
            .ok_or_else(|| SaveError::Corrupted("No history repository open".to_string()))?;
        let history_dir = history.history_dir().to_path_buf();
        let workspace_id = state
            .workspace_id
            .ok_or_else(|| SaveError::Corrupted("No active workspace ID".to_string()))?;
        Ok(HistoryDeleteJob::new(
            history_dir,
            workspace_id,
            version_ids,
        ))
    }

    /// Installs an opened workspace into `AppState`, replacing the active one atomically.
    pub fn apply_open(state: &mut AppState, opened: OpenedWorkspace) -> Result<()> {
        let first_file_id = opened
            .session
            .documents
            .iter()
            .find(|d| d.is_domain_editable())
            .map(|d| d.entry.file_id)
            .or_else(|| opened.session.documents.first().map(|d| d.entry.file_id));

        state.workspace_root = Some(opened.folder_path.clone());
        state.game_folder = Some(opened.folder_path);
        state.workspace_id = Some(opened.workspace_id);
        state.session_id = Some(opened.session.session_id);
        state.available_slots = opened.slots;
        state.active_slot_idx = state
            .available_slots
            .iter()
            .position(|slot| slot.file_id == first_file_id.map(|id| id.0))
            .unwrap_or(0);
        state.history_repo = Some(opened.history);
        state.session = Some(opened.session);
        state.current_file_id = first_file_id;
        state.drafts.clear();
        state.is_dirty = false;
        state.sync_active_save_file();
        Ok(())
    }

    /// Open a save folder as a managed workspace (synchronous composition of the job).
    pub fn open_folder(state: &mut AppState, folder_path: PathBuf) -> Result<()> {
        let job = OpenJob::new(folder_path, &state.app_dir)?;
        let opened = job.execute()?;
        Self::apply_open(state, opened)
    }

    /// Apply a typed edit intent into the active workspace session.
    pub fn apply_intent(state: &mut AppState, intent: EditIntent) -> Result<EditResult> {
        let sess = state
            .session
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No active workspace session".to_string()))?;

        let res = sess.apply_intent(intent)?;
        state.sync_active_save_file();
        state.refresh_toolbar_snapshot();
        Ok(res)
    }

    /// Discard pending changes within a given scope.
    pub fn discard_scope(state: &mut AppState, scope: DiscardScope) -> Result<PendingChangeSet> {
        let sess = state
            .session
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No active workspace session".to_string()))?;

        let remaining = sess.discard_pending(scope)?;
        state.sync_active_save_file();
        state.refresh_toolbar_snapshot();
        Ok(remaining)
    }

    /// Builds the save transaction without touching the disk.
    ///
    /// Returns `None` when nothing is pending (identities are reconciled first). The caller
    /// owns the job and decides where to run it: `save_all` runs it inline, the UI runs it on
    /// a blocking worker and applies the result later.
    pub fn prepare_save(state: &mut AppState) -> Result<Option<SaveJob>> {
        // Draft settlement must precede plan construction. Never silently omit or erase
        // inputs that have not reached the domain session, even on a clean workspace.
        if !state.drafts.is_empty() {
            return Err(SaveError::Corrupted(
                "unsettled field input must be resolved before saving".to_string(),
            ));
        }
        let root = state
            .workspace_root
            .as_ref()
            .cloned()
            .ok_or_else(|| SaveError::Corrupted("No active workspace root".to_string()))?;
        let ws_id = state
            .workspace_id
            .ok_or_else(|| SaveError::Corrupted("No active workspace ID".to_string()))?;
        let history_dir = state
            .history_repo
            .as_ref()
            .map(|history| history.history_dir().to_path_buf())
            .ok_or_else(|| SaveError::Corrupted("No history repository open".to_string()))?;

        let sess = state
            .session
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No active workspace session".to_string()))?;

        if !sess.has_pending_changes() {
            let mut identities_changed = false;
            for doc in &mut sess.documents {
                identities_changed |= doc.reconcile_unchanged_records();
            }
            if identities_changed {
                sess.session_revision += 1;
            }
            state.is_dirty = false;
            return Ok(None);
        }

        let mut actions = Vec::new();
        let mut payload_files = Vec::new();

        for doc in &mut sess.documents {
            let encoded_working = doc.encode_working()?;
            let post_hash = content_sha256(&encoded_working);

            if post_hash != doc.entry.content_sha256 {
                actions.push(PlanAction {
                    path_key: doc.entry.path_key.clone(),
                    kind: PlanActionKind::Replace {
                        pre_sha256: doc.entry.content_sha256,
                        post_sha256: post_hash,
                        byte_len: encoded_working.len() as u64,
                    },
                });

                payload_files.push(CapturedFile {
                    file_id: doc.entry.file_id,
                    path_key: doc.entry.path_key.clone(),
                    display_path: doc.entry.display_path.clone(),
                    byte_len: encoded_working.len() as u64,
                    content_sha256: post_hash,
                    bytes: encoded_working,
                    capability: doc.entry.capability.clone(),
                });
            } else {
                actions.push(PlanAction {
                    path_key: doc.entry.path_key.clone(),
                    kind: PlanActionKind::Preserve {
                        sha256: doc.entry.content_sha256,
                    },
                });

                payload_files.push(CapturedFile {
                    file_id: doc.entry.file_id,
                    path_key: doc.entry.path_key.clone(),
                    display_path: doc.entry.display_path.clone(),
                    byte_len: doc.entry.byte_len,
                    content_sha256: doc.entry.content_sha256,
                    bytes: doc.working_bytes.clone(),
                    capability: doc.entry.capability.clone(),
                });
            }
        }

        Ok(Some(SaveJob {
            workspace_root: root,
            workspace_id: ws_id,
            history_dir,
            generation: sess.session_revision,
            plan: SavePlan::new(ws_id, actions),
            payload: payload_files,
        }))
    }

    /// Applies a completed save to the session, rejecting a stale generation.
    ///
    /// The worker ran against the bytes captured when the job was built. If the workspace has
    /// changed identity generation since then (a restore, an open, a different session), the
    /// result describes a workspace that no longer exists and must not overwrite the current
    /// baselines.
    pub fn apply_save(
        state: &mut AppState,
        generation: u64,
        record: &VersionRecord,
        payload: &[CapturedFile],
    ) -> Result<SaveOutcome> {
        let sess = state
            .session
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No active workspace session".to_string()))?;
        if sess.session_revision != generation {
            return Err(SaveError::Corrupted(format!(
                "the save result belongs to an older workspace state (expected revision \
                 {generation}, now {})",
                sess.session_revision
            )));
        }

        // Update session document baselines to post-save state
        for doc in &mut sess.documents {
            if let Some(file) = payload
                .iter()
                .find(|payload| payload.path_key == doc.entry.path_key)
            {
                doc.accept_saved(file.bytes.clone(), file.content_sha256);
            }
        }

        sess.baseline_manifest_hash = record.manifest_hash;
        sess.session_revision += 1;
        state.sync_active_save_file();
        state.is_dirty = false;

        Ok(SaveOutcome::Saved {
            version_id: record.version_id,
            display_number: record.display_number,
        })
    }

    /// Execute a full save transaction across all modified documents in the workspace.
    ///
    /// This is the synchronous composition used by tests and by the non-UI adapters. The
    /// editor builds the same job through `prepare_save` and runs `SaveJob::execute` on a
    /// blocking worker, then applies the record with `apply_save`.
    pub fn save_all(state: &mut AppState) -> Result<SaveOutcome> {
        let Some(job) = Self::prepare_save(state)? else {
            return Ok(SaveOutcome::NoChange);
        };
        let payload = job.payload_clone();
        let (generation, record) = job.execute()?;
        Self::apply_save(state, generation, &record, &payload)
    }

    /// Restore a specific version into the workspace.
    pub fn restore_version(state: &mut AppState, version_id: VersionId) -> Result<VersionRecord> {
        if state.is_dirty() {
            return Err(SaveError::Corrupted(
                "unsettled field inputs or pending changes must be resolved before restoring a version".to_string(),
            ));
        }

        let root = state
            .workspace_root
            .as_ref()
            .cloned()
            .ok_or_else(|| SaveError::Corrupted("No active workspace root".to_string()))?;
        let ws_id = state
            .workspace_id
            .ok_or_else(|| SaveError::Corrupted("No active workspace ID".to_string()))?;

        let sess = state
            .session
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No active workspace session".to_string()))?;

        let history = state
            .history_repo
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No history repository open".to_string()))?;

        let target = history
            .get_version(version_id)?
            .ok_or_else(|| SaveError::Corrupted("Restore target version not found".to_string()))?;

        let mut actions = Vec::new();
        let mut payload_files = Vec::new();

        for entry in &target.files {
            let bytes = history.read_file_bytes(&entry.content_sha256)?;
            let current = sess
                .documents
                .iter()
                .find(|document| document.entry.path_key == entry.path_key);

            let action_kind = if let Some(document) = current {
                if document.entry.content_sha256 == entry.content_sha256 {
                    PlanActionKind::Preserve {
                        sha256: entry.content_sha256,
                    }
                } else {
                    PlanActionKind::Replace {
                        pre_sha256: document.entry.content_sha256,
                        post_sha256: entry.content_sha256,
                        byte_len: entry.byte_len,
                    }
                }
            } else {
                PlanActionKind::Create {
                    post_sha256: entry.content_sha256,
                    byte_len: entry.byte_len,
                }
            };

            actions.push(PlanAction {
                path_key: entry.path_key.clone(),
                kind: action_kind,
            });

            payload_files.push(CapturedFile {
                file_id: current
                    .map(|document| document.entry.file_id)
                    .unwrap_or(FileId(1)),
                path_key: entry.path_key.clone(),
                display_path: entry.display_path.clone(),
                byte_len: entry.byte_len,
                content_sha256: entry.content_sha256,
                bytes,
                capability: FileCapability::ReadOnlyRaw,
            });
        }

        // Remove files that exist in the current workspace but were absent from the target version
        for document in &sess.documents {
            if !target
                .files
                .iter()
                .any(|entry| entry.path_key == document.entry.path_key)
            {
                actions.push(PlanAction {
                    path_key: document.entry.path_key.clone(),
                    kind: PlanActionKind::Remove {
                        pre_sha256: document.entry.content_sha256,
                    },
                });
            }
        }

        let plan = SavePlan::new(ws_id, actions);
        let record = persist::execute_restore(&root, &plan, &payload_files, version_id, history)?;

        // Reload folder state
        Self::open_folder(state, root)?;

        Ok(record)
    }

    /// Export a version into a destination package.
    pub fn export_version(
        state: &AppState,
        version_id: VersionId,
        destination: PathBuf,
        display_name: &str,
    ) -> Result<PathBuf> {
        let job = Self::prepare_export(state, version_id, destination, display_name.to_string())?;
        job.execute()
    }
}
