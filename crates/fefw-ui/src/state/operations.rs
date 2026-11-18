//! WorkspaceCoordinator: sequential coordinator for workspace actions, intents, save, restore, export.

use std::path::PathBuf;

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

use crate::paths::AppPaths;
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

impl WorkspaceCoordinator {
    /// Open a save folder as a managed workspace.
    pub fn open_folder(state: &mut AppState, folder_path: PathBuf) -> Result<()> {
        if !folder_path.is_dir() {
            return Err(SaveError::Corrupted(format!(
                "Path is not a directory: {:?}",
                folder_path
            )));
        }

        // Drop the previous session and its redb handle first: reopening the same
        // workspace must not race the database lock of the repository we are replacing.
        state.session = None;
        state.history_repo = None;

        let policy = CoveragePolicy::managed_files_v2();
        let reader = WorkspaceReader::with_default_config();

        // 1. Establish deterministic WorkspaceId based on canonical folder path
        let ws_id = WorkspaceId::from_folder_path(&folder_path);

        // 2. Initial capture of workspace
        let captured =
            reader.capture_workspace(&folder_path, ws_id, FolderGeneration::initial(), &policy)?;

        // 3. Open or initialize HistoryRepository
        let history_root = AppPaths::app_dir().join("history").join(ws_id.to_string());
        let mut history = HistoryRepository::open(&history_root, ws_id)?;

        // 4. Roll back any save that a previous run left unfinished
        persist::recover_pending(&folder_path, history.history_dir())?;

        // 5. If history is empty, publish the initial baseline
        let existing_versions = history.list_versions()?;
        if existing_versions.is_empty() {
            history.publish_initial_baseline(&captured.files)?;
        }

        // 6. Create active WorkspaceSession
        let session = WorkspaceSession::from_captured(captured, SessionId::new())?;

        // 7. Find available slots for UI navigation
        let mut available_slots = Vec::new();
        for doc in &session.documents {
            available_slots.push(SlotInfo {
                path: folder_path.join(doc.entry.path_key.as_relative_path()),
                name: doc.entry.display_path.clone(),
                is_auto: false,
                has_backup: false,
                mtime: 0,
            });
        }

        state.workspace_root = Some(folder_path.clone());
        state.game_folder = Some(folder_path);
        state.workspace_id = Some(ws_id);
        state.session_id = Some(session.session_id);
        state.available_slots = available_slots;
        state.active_slot_idx = 0;
        state.history_repo = Some(history);

        // Select first editable document or first file
        let first_file_id = session
            .documents
            .iter()
            .find(|d| d.is_domain_editable())
            .map(|d| d.entry.file_id)
            .or_else(|| session.documents.first().map(|d| d.entry.file_id));

        state.session = Some(session);
        state.current_file_id = first_file_id;
        state.sync_active_save_file();

        Ok(())
    }

    /// Apply a typed edit intent into the active workspace session.
    pub fn apply_intent(state: &mut AppState, intent: EditIntent) -> Result<EditResult> {
        let sess = state
            .session
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No active workspace session".to_string()))?;

        let res = sess.apply_intent(intent)?;
        state.sync_active_save_file();
        state.refresh_pending_change_count();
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
        state.refresh_pending_change_count();
        Ok(remaining)
    }

    /// Execute a full save transaction across all modified documents in the workspace.
    pub fn save_all(state: &mut AppState) -> Result<SaveOutcome> {
        // Draft settlement must precede plan construction. Never silently omit or erase
        // inputs that have not reached the domain session, even on a clean workspace.
        if !state.drafts.is_empty_for(state.current_file_id) {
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
            return Ok(SaveOutcome::NoChange);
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

        let plan = SavePlan::new(ws_id, actions);

        let history = state
            .history_repo
            .as_mut()
            .ok_or_else(|| SaveError::Corrupted("No history repository open".to_string()))?;

        let record = persist::execute_save(&root, &plan, &payload_files, history)?;

        // Update session document baselines to post-save state
        for doc in &mut sess.documents {
            if let Some(file) = payload_files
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
        let history = state
            .history_repo
            .as_ref()
            .ok_or_else(|| SaveError::Corrupted("No history repository open".to_string()))?;

        let package =
            ExportCoordinator::export_version(history, version_id, &destination, display_name)?;
        Ok(package.package_root)
    }
}
