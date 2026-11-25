//! Comprehensive integration test suite verifying the UI interaction redesign contracts.

use std::fs;
use tempfile::tempdir;

use fefw_ui::application::history::VersionSourceKind;
use fefw_ui::application::workspace::NumericField;
use fefw_ui::application::workspace::changes::DiscardScope;
use fefw_ui::application::workspace::editing::EditIntent;
use fefw_ui::state::operations::WorkspaceCoordinator;
use fefw_ui::state::{AppState, WorkspaceOperation};

fn setup_test_workspace() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let temp = tempdir().unwrap();
    let app_dir = temp.path().join("app_data");
    let ws_root = temp.path().join("000");

    fs::create_dir_all(&app_dir).unwrap();
    fs::create_dir_all(&ws_root).unwrap();
    fs::create_dir_all(ws_root.join("subdir")).unwrap();

    // Populate workspace
    fs::write(ws_root.join("Auto"), b"AUTO_SAVE_DATA_BYTES").unwrap();
    fs::write(ws_root.join("Chapter_1"), b"CHAPTER_1_DATA_BYTES").unwrap();
    fs::write(ws_root.join("subdir/Global"), b"SUBDIR_GLOBAL_BYTES").unwrap();
    fs::write(ws_root.join("Global"), b"ROOT_GLOBAL_PROTECTED_DATA").unwrap();

    (temp, app_dir, ws_root)
}

#[test]
fn test_ui_workspace_open_and_global_exclusion() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new_in(app_dir.clone());
    let loaded = state.load_folder(ws_root.clone());
    assert!(loaded, "Failed to load workspace folder");

    assert!(state.session.is_some(), "Expected active workspace session");
    let sess = state.session.as_ref().unwrap();

    // 1. Root Global must NOT be in managed documents
    assert!(
        !sess
            .documents
            .iter()
            .any(|d| d.entry.path_key.as_str() == "Global"),
        "Root Global must not be a managed document"
    );

    // 2. Root Global MUST be recorded in excluded observations
    assert!(
        sess.coverage
            .excluded_observations
            .iter()
            .any(|ex| ex.path_key.as_str() == "Global"),
        "Root Global must be explicitly captured as excluded"
    );

    // 3. Nested Global remains managed.
    assert!(
        sess.documents
            .iter()
            .any(|d| d.entry.path_key.as_str() == "subdir/Global")
    );
    assert!(
        sess.documents
            .iter()
            .any(|d| d.entry.path_key.as_str() == "Auto")
    );
    assert!(
        sess.documents
            .iter()
            .any(|d| d.entry.path_key.as_str() == "Chapter_1")
    );

    // 4. History repository baseline #1 is established
    assert!(state.history_repo.is_some());
    let repo = state.history_repo.as_ref().unwrap();
    let versions = repo.list_versions().unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].display_number, 1);
    assert_eq!(versions[0].source_kind, VersionSourceKind::InitialBaseline);

    // 5. Re-opening the same folder reuses WorkspaceId and retains history
    let first_ws_id = state.workspace_id.unwrap();
    let mut state2 = AppState::new_in(app_dir.clone());
    assert!(state2.load_folder(ws_root));
    assert_eq!(state2.workspace_id.unwrap(), first_ws_id);
    let repo2 = state2.history_repo.as_ref().unwrap();
    let versions2 = repo2.list_versions().unwrap();
    assert_eq!(
        versions2.len(),
        1,
        "Reopened folder reuses existing baseline without duplicate creation"
    );
}

#[test]
fn test_ui_scoped_discard_and_dirty_tracking() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new_in(app_dir.clone());
    assert!(state.load_folder(ws_root));

    // Initially clean
    assert!(!state.is_dirty());

    // Modify working bytes of Auto
    let fid = {
        let sess = state.session.as_mut().unwrap();
        let auto_doc = sess
            .documents
            .iter_mut()
            .find(|d| d.entry.path_key.as_str() == "Auto")
            .unwrap();
        auto_doc.working_bytes = b"AUTO_MODIFIED_BYTES".to_vec();
        auto_doc.entry.file_id
    };

    assert!(state.is_dirty());
    let pending = state.session.as_ref().unwrap().compute_pending_changes();
    assert_eq!(pending.len(), 1);

    // Discard Document
    state.discard_scope(DiscardScope::Document { file_id: fid });
    assert!(!state.is_dirty());
    let pending_after = state.session.as_ref().unwrap().compute_pending_changes();
    assert!(pending_after.is_empty());

    // Check bytes restored to baseline
    let sess = state.session.as_ref().unwrap();
    let auto_doc = sess
        .documents
        .iter()
        .find(|d| d.entry.file_id == fid)
        .unwrap();
    assert_eq!(auto_doc.working_bytes, b"AUTO_SAVE_DATA_BYTES");
}

#[test]
fn no_change_save_preserves_history_and_unsettled_input_is_never_erased() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    let mut state = AppState::new_in(app_dir.clone());
    assert!(state.load_folder(ws_root.clone()));
    let original = fs::read(ws_root.join("Auto")).unwrap();
    let outcome = WorkspaceCoordinator::save_all(&mut state).unwrap();
    assert!(outcome.is_none(), "a clean workspace prepares no save job");
    assert_eq!(
        state
            .history_repo
            .as_ref()
            .unwrap()
            .list_versions()
            .unwrap()
            .len(),
        1
    );

    state.drafts.set_text(
        "Auto/gold",
        fefw_ui::application::workspace::FieldId::new("economy.gold"),
        "-".to_string(),
        true,
    );
    assert!(WorkspaceCoordinator::save_all(&mut state).is_err());
    assert_eq!(state.drafts.get("Auto/gold").unwrap().raw_text, "-");
    assert!(state.drafts.is_composing());
    assert_eq!(
        state
            .history_repo
            .as_ref()
            .unwrap()
            .list_versions()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(fs::read(ws_root.join("Auto")).unwrap(), original);
}

#[test]
fn test_ui_save_all_and_version_restore() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new_in(app_dir.clone());
    assert!(state.load_folder(ws_root.clone()));

    {
        let sess = state.session.as_mut().unwrap();
        let auto_doc = sess
            .documents
            .iter_mut()
            .find(|d| d.entry.path_key.as_str() == "Auto")
            .unwrap();
        auto_doc.working_bytes = b"AUTO_MODIFIED_V2".to_vec();
    }

    // Save All (creates Version #2)
    state.save_all();
    if let Some((msg, true)) = &state.status_message {
        panic!("Save failed in test: {msg}");
    }
    assert!(!state.is_dirty());

    // Verify disk content updated for Auto
    let auto_disk = fs::read(ws_root.join("Auto")).unwrap();
    assert_eq!(auto_disk, b"AUTO_MODIFIED_V2");

    // Root Global is unchanged on disk
    let global_disk = fs::read(ws_root.join("Global")).unwrap();
    assert_eq!(global_disk, b"ROOT_GLOBAL_PROTECTED_DATA");

    // Verify Version #2 exists in repository (ordered newest first)
    let repo = state.history_repo.as_ref().unwrap();
    let versions = repo.list_versions().unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0].display_number, 2);
    assert_eq!(versions[1].display_number, 1);

    let v1_id = versions[1].version_id;

    // Restore back to Version #1
    let v_restored = WorkspaceCoordinator::restore_version(&mut state, v1_id).unwrap();
    assert_eq!(v_restored.display_number, 3);
    assert_eq!(v_restored.source_kind, VersionSourceKind::Restore);

    // Disk content restored
    let auto_disk_restored = fs::read(ws_root.join("Auto")).unwrap();
    assert_eq!(auto_disk_restored, b"AUTO_SAVE_DATA_BYTES");

    // Global remains untouched
    let global_disk_restored = fs::read(ws_root.join("Global")).unwrap();
    assert_eq!(global_disk_restored, b"ROOT_GLOBAL_PROTECTED_DATA");
}

#[test]
fn test_ui_managed_export_package() {
    let (temp, app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new_in(app_dir.clone());
    assert!(state.load_folder(ws_root));

    let repo = state.history_repo.as_ref().unwrap();
    let versions = repo.list_versions().unwrap();
    let v1_id = versions[0].version_id;

    let export_dest = temp.path().join("exports");
    let pkg_root = WorkspaceCoordinator::prepare_export(
        &state,
        v1_id,
        export_dest,
        "Test Package".to_string(),
    )
    .expect("prepare export")
    .execute()
    .expect("export the package");

    assert!(pkg_root.exists());
    for metadata in ["manifest.json", "coverage.json", "export.json", "files"] {
        assert!(
            !pkg_root.join(metadata).exists(),
            "clean export must not contain {metadata}"
        );
    }

    // Verify the package root holds managed native files but NOT root Global
    assert!(pkg_root.join("Auto").is_file());
    assert!(pkg_root.join("Chapter_1").is_file());
    assert!(!pkg_root.join("Global").exists());
}

#[test]
fn test_ui_restore_removes_absent_files_and_rejects_dirty_restore() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new_in(app_dir.clone());
    assert!(state.load_folder(ws_root.clone()));

    let repo = state.history_repo.as_ref().unwrap();
    let initial_versions = repo.list_versions().unwrap();
    assert_eq!(initial_versions.len(), 1);
    let v1_id = initial_versions[0].version_id;

    // 1. Add a new managed file to workspace on disk and reload to create Version #2
    let new_file_path = ws_root.join("Chapter_Added");
    fs::write(&new_file_path, b"NEW_CHAPTER_DATA").unwrap();
    assert!(state.load_folder(ws_root.clone()));

    // Make an edit to Auto to trigger a save
    {
        let sess = state.session.as_mut().unwrap();
        let auto_doc = sess
            .documents
            .iter_mut()
            .find(|d| d.entry.path_key.as_str() == "Auto")
            .unwrap();
        auto_doc.working_bytes = b"AUTO_V2_DATA".to_vec();
    }
    state.save_all();
    assert!(!state.is_dirty());

    let versions_v2 = state
        .history_repo
        .as_ref()
        .unwrap()
        .list_versions()
        .unwrap();
    assert_eq!(versions_v2.len(), 2);
    assert!(new_file_path.exists());

    // 2. Reject restore when workspace is dirty
    state.drafts.set_text(
        "draft_test_key",
        fefw_ui::application::workspace::FieldId("economy.gold".to_string()),
        "9999".to_string(),
        false,
    );
    assert!(state.is_dirty());

    let dirty_restore_res = WorkspaceCoordinator::restore_version(&mut state, v1_id);
    assert!(
        dirty_restore_res.is_err(),
        "Restore must be rejected when workspace has unsettled drafts or pending changes"
    );

    // Clear draft so workspace is clean
    state.drafts.clear();
    assert!(!state.is_dirty());

    // 3. Execute restore to Version #1 (which did not have Chapter_Added)
    let restored_rec = WorkspaceCoordinator::restore_version(&mut state, v1_id).unwrap();
    assert_eq!(restored_rec.source_kind, VersionSourceKind::Restore);

    // Chapter_Added must have been removed from disk because it was absent in Version #1
    assert!(
        !new_file_path.exists(),
        "File absent from restore target must be removed"
    );

    // Auto must be restored to original V1 content
    let auto_bytes = fs::read(ws_root.join("Auto")).unwrap();
    assert_eq!(auto_bytes, b"AUTO_SAVE_DATA_BYTES");

    // Global must remain untouched
    let global_bytes = fs::read(ws_root.join("Global")).unwrap();
    assert_eq!(global_bytes, b"ROOT_GLOBAL_PROTECTED_DATA");
}

#[test]
fn test_ui_draft_lifecycle_and_unsettled_save_rejection() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new_in(app_dir.clone());
    assert!(state.load_folder(ws_root.clone()));
    assert!(!state.is_dirty());

    // 1. Enter text draft for gold
    let draft_key = "economy:gold";
    state.drafts.set_text(
        draft_key,
        fefw_ui::application::workspace::FieldId("gold".to_string()),
        "50000".to_string(),
        false,
    );
    assert!(
        state.is_dirty(),
        "Unsettled draft must make workspace dirty"
    );
    assert!(!state.drafts.is_empty());

    // 2. Attempting save_all while draft is unsettled must be rejected
    let save_err = WorkspaceCoordinator::save_all(&mut state);
    assert!(
        save_err.is_err(),
        "Save must be rejected when unsettled drafts exist"
    );
    let err_msg = format!("{}", save_err.unwrap_err());
    assert!(
        err_msg.contains("unsettled field input"),
        "Error message should explain unsettled input: {err_msg}"
    );

    // 3. Mark draft with invalid text
    if let Some(d) = state.drafts.drafts.get_mut(draft_key) {
        d.validation_error = Some("Invalid numeric value".to_string());
    }
    assert!(state.drafts.has_errors());

    // 4. Settle draft (simulate commit via blur/submit)
    state.drafts.remove(draft_key);
    assert!(!state.drafts.has_errors());

    // Make an actual pending change to test save success
    {
        let sess = state.session.as_mut().unwrap();
        let auto_doc = sess
            .documents
            .iter_mut()
            .find(|d| d.entry.path_key.as_str() == "Auto")
            .unwrap();
        auto_doc.working_bytes = b"AUTO_SETTLED_DATA".to_vec();
    }
    assert!(state.is_dirty());

    let save_res = WorkspaceCoordinator::save_all(&mut state).unwrap();
    let finished = save_res.expect("a pending change prepares a save job");
    assert_eq!(finished.display_number, 2);
    assert!(!state.is_dirty());
}

#[test]
fn test_ui_recovery_runs_before_baseline_capture() {
    use fefw_core::infra::hash::content_sha256;
    use fefw_ui::application::workspace::WorkspaceId;

    let (_temp, app_dir, ws_root) = setup_test_workspace();
    let state_app_dir = app_dir.clone();
    let ws_id = WorkspaceId::from_folder_path(&ws_root);
    let history_dir = app_dir.join("history").join(ws_id.to_string());
    fs::create_dir_all(history_dir.join("pending").join("5")).unwrap();
    let rollback = history_dir.join("pending").join("5").join("0.bak");
    fs::write(&rollback, b"RECOVERED_AUTO_BYTES").unwrap();
    // The workspace on disk holds a torn write from the interrupted transaction.
    fs::write(ws_root.join("Auto"), b"TORN_AUTO_BYTES").unwrap();
    let marker = serde_json::json!({
        "tx_id": 5,
        "workspace_root": ws_root.to_string_lossy(),
        "entries": [{
            "path": "Auto",
            "tmp": ws_root.join(".Auto.5.tmp").to_string_lossy(),
            "rollback": rollback.to_string_lossy(),
            "kind": "Replace",
        }],
    });
    fs::write(
        history_dir.join("pending.json"),
        serde_json::to_vec(&marker).unwrap(),
    )
    .unwrap();

    let mut state = AppState::new_in(state_app_dir);
    assert!(state.load_folder(ws_root.clone()));

    // The interrupted save was rolled back before the capture.
    assert_eq!(
        fs::read(ws_root.join("Auto")).unwrap(),
        b"RECOVERED_AUTO_BYTES"
    );
    let session = state.session.as_ref().expect("active session");
    let auto = session
        .documents
        .iter()
        .find(|doc| doc.entry.path_key.as_str() == "Auto")
        .expect("Auto document");
    assert_eq!(
        auto.entry.content_sha256,
        content_sha256(b"RECOVERED_AUTO_BYTES"),
        "the session baseline must be the recovered bytes"
    );
    let history = state.history_repo.as_ref().expect("history repository");
    let versions = history.list_versions().unwrap();
    let baseline = versions.last().expect("baseline version");
    let entry = baseline.file(&auto.entry.path_key).expect("baseline entry");
    assert_eq!(
        entry.content_sha256,
        content_sha256(b"RECOVERED_AUTO_BYTES"),
        "the first version must record the recovered bytes"
    );
}

#[test]
fn test_toolbar_identity_follows_the_selected_file_id() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    // A name that sorts before the others, the way `00-note.txt` would in a real folder.
    fs::write(ws_root.join("00-note.txt"), b"READ_ONLY_NOTE").unwrap();

    let mut state = AppState::new_in(app_dir.clone());
    assert!(state.load_folder(ws_root.clone()), "load workspace");

    let documents: Vec<(fefw_ui::application::workspace::FileId, String)> = state
        .session
        .as_ref()
        .expect("session")
        .documents
        .iter()
        .map(|doc| (doc.entry.file_id, doc.entry.display_path.clone()))
        .collect();
    assert!(documents.len() >= 2, "fixture needs at least two files");

    // Selecting a file must publish its identity, its derived slot index and its name
    // together; the toolbar must never show whichever slot happens to sit at index 0.
    for (file_id, name) in &documents {
        state.select_file(*file_id);
        assert_eq!(state.current_file_id, Some(*file_id));
        assert_eq!(
            state.active_slot_name(),
            *name,
            "the toolbar must name the selected file"
        );
        let index = state
            .available_slots
            .iter()
            .position(|slot| slot.file_id == Some(file_id.0))
            .expect("slot for the selected file");
        assert_eq!(state.active_slot_idx, index);
    }

    // Navigating by slot round-trips through the same identity.
    let (target_id, target_name) = documents.last().expect("last document").clone();
    let target_index = state
        .available_slots
        .iter()
        .position(|slot| slot.file_id == Some(target_id.0))
        .expect("target slot");
    assert!(state.switch_slot(target_index));
    assert_eq!(state.current_file_id, Some(target_id));
    assert_eq!(state.active_slot_name(), target_name);
}

#[test]
fn a_save_is_refused_while_another_workspace_operation_holds_the_disk() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    let mut state = AppState::new_in(app_dir.clone());
    assert!(state.load_folder(ws_root.clone()));

    // Pretend a long operation is in flight: the save must not build a plan against bytes
    // that operation is about to replace.
    state.busy_operation = Some(WorkspaceOperation::Restore);
    state.save_all();

    let (message, is_error) = state
        .status_message
        .clone()
        .expect("a refused save must report why");
    assert!(is_error, "a refused save is an error status");
    assert!(
        message.contains("restore"),
        "the busy status must name the operation holding the workspace: {message}"
    );
    assert!(
        state.busy_operation.is_some(),
        "the refusal must not clear the in-flight operation"
    );

    // Once the other operation finishes, saving works again and the guard clears.
    state.busy_operation = None;
    state.save_all();
    assert!(
        state.busy_operation.is_none(),
        "the guard clears on every exit path"
    );
}

#[test]
fn an_open_is_refused_while_another_workspace_operation_holds_the_disk() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    let mut state = AppState::new_in(app_dir.clone());
    assert!(state.load_folder(ws_root.clone()));

    state.busy_operation = Some(WorkspaceOperation::Save);
    assert!(
        !state.load_folder(ws_root.clone()),
        "opening another folder mid-save must be refused"
    );
    assert!(
        state.busy_operation.is_some(),
        "the refusal keeps the in-flight operation"
    );
    let message = state.status_message.clone().expect("status").0;
    assert!(
        message.contains("save"),
        "the busy status must name the running operation: {message}"
    );
}

#[test]
fn history_jobs_own_the_workspace_until_their_completion() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    let mut state = AppState::new_in(app_dir);
    assert!(state.load_folder(ws_root.clone()));

    // A delete collects unreferenced history objects; nothing else may run while it does.
    state
        .begin_operation(WorkspaceOperation::Delete)
        .expect("the workspace is free");
    assert!(
        state.begin_open(ws_root.clone()).is_err(),
        "an open must be refused while a delete owns the workspace"
    );
    assert_eq!(
        state.busy_operation,
        Some(WorkspaceOperation::Delete),
        "the refused open must not take the guard"
    );

    // A save must also be refused: it stages objects the collection could remove.
    state.save_all();
    assert_eq!(
        state.busy_operation,
        Some(WorkspaceOperation::Delete),
        "a refused save must not take the guard"
    );

    state.end_operation();
    assert!(
        state.busy_operation.is_none(),
        "the guard clears when the operation completes"
    );
    state
        .begin_operation(WorkspaceOperation::Export)
        .expect("an export may start once the delete completed");
    assert!(
        state.begin_operation(WorkspaceOperation::Delete).is_err(),
        "export and delete never overlap"
    );
    state.end_operation();
}

#[test]
fn edits_and_discards_are_refused_while_an_operation_holds_the_workspace() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    let mut state = AppState::new_in(app_dir.clone());
    assert!(state.load_folder(ws_root.clone()));
    let revision = state.session.as_ref().expect("session").session_revision;
    state.busy_operation = Some(WorkspaceOperation::Save);

    let numeric = state
        .apply_numeric_edits(&[(NumericField::Gold, 1)])
        .expect_err("a numeric edit must be refused during a save");
    assert!(
        numeric.contains("save"),
        "the refusal must name the running operation: {numeric}"
    );

    let file_id = state.session.as_ref().expect("session").documents[0]
        .entry
        .file_id;
    let typed =
        WorkspaceCoordinator::apply_intent(&mut state, EditIntent::SetGold { file_id, gold: 2 });
    let typed_error = typed.expect_err("a typed edit must be refused during a save");
    assert!(
        typed_error.to_string().contains("save"),
        "the refusal must name the running operation: {typed_error}"
    );

    state.discard_scope(DiscardScope::Workspace);
    let (message, is_error) = state.status_message.clone().expect("status");
    assert!(is_error, "a refused discard is an error status");
    assert!(
        message.contains("save"),
        "the busy status must name the running operation: {message}"
    );

    assert_eq!(
        state.session.as_ref().expect("session").session_revision,
        revision,
        "refused edits and discards must not move the session"
    );
    state.busy_operation = None;
}

#[test]
fn a_save_result_from_an_older_generation_is_rejected() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    let mut state = AppState::new_in(app_dir.clone());
    assert!(state.load_folder(ws_root.clone()));

    // Make a pending change so a save job exists (the fixture files are raw bytes, so the
    // working copy is modified directly, as the older save tests do).
    {
        let sess = state.session.as_mut().expect("session");
        let auto_doc = sess
            .documents
            .iter_mut()
            .find(|d| d.entry.path_key.as_str() == "Auto")
            .expect("Auto document");
        auto_doc.working_bytes = b"AUTO_MODIFIED_FOR_GENERATION".to_vec();
    }
    // A completion frozen at the current revision applies.
    let job = WorkspaceCoordinator::prepare_save(&mut state)
        .expect("prepare")
        .expect("a job for pending changes");
    let completion = job.execute();
    assert!(
        WorkspaceCoordinator::apply_save(&mut state, completion).is_ok(),
        "a matching generation applies"
    );
    assert!(!state.is_dirty, "an applied save clears the dirty flag");

    // A second pending change whose completion arrives after the workspace moved on.
    {
        let sess = state.session.as_mut().expect("session");
        let auto_doc = sess
            .documents
            .iter_mut()
            .find(|d| d.entry.path_key.as_str() == "Auto")
            .expect("Auto document");
        auto_doc.working_bytes = b"AUTO_MODIFIED_AGAIN_FOR_GENERATION".to_vec();
    }
    let job = WorkspaceCoordinator::prepare_save(&mut state)
        .expect("prepare")
        .expect("a job for the second pending change");
    let completion = job.execute();
    let advanced = state
        .session
        .as_mut()
        .expect("session")
        .session_revision
        .wrapping_add(5);
    state.session.as_mut().expect("session").session_revision = advanced;

    let rejected = WorkspaceCoordinator::apply_save(&mut state, completion);
    assert!(
        rejected.is_err(),
        "a result built before the workspace advanced must be rejected"
    );
    assert_eq!(
        state.session.as_ref().expect("session").session_revision,
        advanced,
        "a rejected result must not advance the session or touch its baselines"
    );
}

#[test]
fn a_save_result_from_another_session_with_the_same_revision_is_rejected() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    let mut first = AppState::new_in(app_dir.clone());
    assert!(first.load_folder(ws_root.clone()));

    // Freeze a completion from the first session. A session whose only change is its
    // revision number is caught by the revision check; this completion is not.
    {
        let session = first.session.as_mut().expect("session");
        let auto = session
            .documents
            .iter_mut()
            .find(|document| document.entry.path_key.as_str() == "Auto")
            .expect("Auto document");
        auto.working_bytes = b"AUTO_MODIFIED_IN_FIRST_SESSION".to_vec();
    }
    let completion = WorkspaceCoordinator::prepare_save(&mut first)
        .expect("prepare")
        .expect("a job for pending changes")
        .execute();

    // Open the same folder in a second application instance: the workspace path is the
    // same, but the session identity is new and the revision counter restarts.
    let mut second = AppState::new_in(app_dir);
    assert!(second.load_folder(ws_root));
    assert_eq!(
        second.session.as_ref().expect("session").session_revision,
        completion.generation(),
        "the fixture must make the revision numbers coincide"
    );

    let rejected = WorkspaceCoordinator::apply_save(&mut second, completion);
    assert!(
        rejected.is_err(),
        "a completion from another session must be rejected even at the same revision"
    );
    assert_eq!(
        second.session.as_ref().expect("session").session_revision,
        1,
        "a rejected completion must not advance the second session"
    );
    assert!(
        !second.is_dirty,
        "a rejected completion must not install the first session's dirty state"
    );
}

#[test]
fn the_save_job_is_send_so_it_can_run_on_a_blocking_worker() {
    fn assert_send<T: Send>() {}
    assert_send::<fefw_ui::state::operations::SaveJob>();
}

#[test]
fn the_open_job_runs_on_another_thread_and_installs_a_usable_session() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();

    let job =
        fefw_ui::application::workspace::OpenJob::new(ws_root.clone(), &app_dir).expect("open job");
    let folder = job.folder_path().clone();
    // Run the recovery/capture/baseline work off the test thread and hand the result back.
    let opened = std::thread::spawn(move || job.execute())
        .join()
        .expect("open worker did not panic")
        .expect("open succeeds on a worker thread");
    let _ = folder;

    let mut state = AppState::new_in(app_dir.clone());
    WorkspaceCoordinator::apply_open(&mut state, opened).expect("apply open");

    assert!(state.session.is_some(), "an installed session");
    assert!(state.history_repo.is_some(), "an opened history repository");
    assert!(
        state.current_file_id.is_some(),
        "the first file is selected after opening"
    );
    assert_eq!(
        state.available_slots.len(),
        state.session.as_ref().unwrap().documents.len(),
        "every document has a navigation slot"
    );
}

#[test]
fn the_open_job_is_send_so_it_can_run_on_a_blocking_worker() {
    fn assert_send<T: Send>() {}
    assert_send::<fefw_ui::application::workspace::OpenJob>();
    assert_send::<fefw_ui::application::workspace::OpenedWorkspace>();
}

/// Real save folder supplied for verification; skipped when it is not present.
fn real_save_dir() -> Option<std::path::PathBuf> {
    let path = std::env::var_os("FEFW_REAL_SAVE_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/Users/fdasdfdaf/Downloads/000"));
    path.is_dir().then_some(path)
}

fn copy_real_folder(source: &std::path::Path, destination: &std::path::Path) {
    std::fs::create_dir_all(destination).unwrap();
    for entry in std::fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file() {
            std::fs::copy(entry.path(), destination.join(entry.file_name())).unwrap();
        }
    }
}

#[test]
fn real_save_folder_opens_on_a_worker_and_saves_a_new_version() {
    let Some(source) = real_save_dir() else {
        eprintln!("skipping: real save folder is not present");
        return;
    };
    let (_temp, app_dir, _unused) = setup_test_workspace();

    // Copy the real folder into the test workspace so the source is never touched.
    let workspace = _temp.path().join("real");
    copy_real_folder(&source, &workspace);

    // 1. Open through the same job the blocking worker runs.
    let job = fefw_ui::application::workspace::OpenJob::new(workspace.clone(), &app_dir)
        .expect("open job");
    let started = std::time::Instant::now();
    let opened = std::thread::spawn(move || job.execute())
        .join()
        .expect("worker did not panic")
        .expect("real folder opens");
    let open_millis = started.elapsed().as_secs_f64() * 1000.0;

    let mut state = AppState::new_in(app_dir.clone());
    WorkspaceCoordinator::apply_open(&mut state, opened).expect("apply real open");

    let documents = state.session.as_ref().expect("session").documents.len();
    // 10 save slots: Global is excluded from managed documents.
    assert_eq!(documents, 10, "the real folder has ten managed documents");

    // 2. The Auto slot parses into a populated roster.
    state.select_file(
        state
            .available_slots
            .iter()
            .find(|slot| slot.name == "Auto")
            .and_then(|slot| slot.file_id)
            .map(fefw_ui::application::workspace::FileId)
            .expect("Auto slot"),
    );
    let unit_count = state.save_file.as_ref().expect("Auto parsed").unit_count();
    assert!(
        unit_count >= 20,
        "real Auto save has a populated roster: {unit_count}"
    );

    // 3. A first version exists and Save writes a new one, off a worker thread.
    let before = state
        .history_repo
        .as_ref()
        .expect("history")
        .list_versions()
        .expect("versions")
        .len();
    assert_eq!(before, 1, "opening publishes one baseline version");

    // A real domain edit that definitely changes the bytes: bump the treasury.
    let gold = state.current_gold();
    state
        .apply_numeric_edits(&[(NumericField::Gold, i64::from(gold.wrapping_add(1)))])
        .expect("a numeric edit publishes through the workspace session");
    assert!(state.is_dirty, "the edit marks the workspace dirty");

    let job = WorkspaceCoordinator::prepare_save(&mut state)
        .expect("prepare")
        .expect("a job for the pending change");
    started_time(&mut state, job, open_millis);
}

fn started_time(state: &mut AppState, job: fefw_ui::state::operations::SaveJob, open_millis: f64) {
    let generation = job.generation();
    let started = std::time::Instant::now();
    let completion = std::thread::spawn(move || job.execute())
        .join()
        .expect("save worker did not panic");
    let save_millis = started.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(completion.generation(), generation);

    WorkspaceCoordinator::apply_save(state, completion).expect("apply real save");

    let after = state
        .history_repo
        .as_ref()
        .expect("history")
        .list_versions()
        .expect("versions")
        .len();
    assert_eq!(after, 2, "a save publishes a second version");
    assert!(!state.is_dirty, "the save clears the dirty flag");

    // Record the actual I/O cost so the design docs can cite real numbers.
    eprintln!(
        "real-open {open_millis:.1} ms, real-save {save_millis:.1} ms, \
         versions=2, files={}",
        state
            .session
            .as_ref()
            .map_or(0, |session| session.documents.len())
    );
}

#[test]
fn a_history_delete_runs_on_a_worker_thread_and_keeps_the_newest_version() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    let mut state = AppState::new_in(app_dir.clone());
    assert!(state.load_folder(ws_root.clone()));

    // Two versions: baseline + one save.
    {
        let sess = state.session.as_mut().expect("session");
        sess.documents
            .iter_mut()
            .find(|d| d.entry.path_key.as_str() == "Auto")
            .expect("Auto")
            .working_bytes = b"AUTO_DELETE_TEST_V2".to_vec();
    }
    state.save_all();
    let versions = state
        .history_repo
        .as_ref()
        .expect("history")
        .list_versions()
        .expect("versions");
    assert_eq!(versions.len(), 2, "baseline plus one save");
    let baseline_id = versions[1].version_id;

    // Delete the baseline through the off-thread job.
    let job = WorkspaceCoordinator::prepare_history_delete(&state, vec![baseline_id])
        .expect("prepare delete");
    let deleted = std::thread::spawn(move || job.execute())
        .join()
        .expect("delete worker did not panic")
        .expect("delete succeeds on a worker thread");
    assert_eq!(deleted, 1, "one version removed");

    let remaining = state
        .history_repo
        .as_ref()
        .expect("history")
        .list_versions()
        .expect("versions");
    assert_eq!(
        remaining.len(),
        1,
        "the newest version survives the deletion"
    );
    assert_eq!(remaining[0].display_number, 2);
}

#[test]
fn the_history_delete_job_is_send() {
    fn assert_send<T: Send>() {}
    assert_send::<fefw_ui::application::workspace::HistoryDeleteJob>();
}

#[test]
fn a_version_export_runs_on_a_worker_thread() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    let mut state = AppState::new_in(app_dir.clone());
    assert!(state.load_folder(ws_root.clone()));

    // A baseline version exists; export it through the off-thread job.
    let version_id = state
        .history_repo
        .as_ref()
        .expect("history")
        .list_versions()
        .expect("versions")
        .last()
        .expect("baseline version")
        .version_id;
    let destination = _temp.path().join("exports");
    let job = WorkspaceCoordinator::prepare_export(
        &state,
        version_id,
        destination.clone(),
        "Version #1".to_string(),
    )
    .expect("prepare export");

    let package = std::thread::spawn(move || job.execute())
        .join()
        .expect("export worker did not panic")
        .expect("export succeeds on a worker thread");

    assert!(package.is_dir(), "the export produced a package directory");
    let package_count = std::fs::read_dir(&destination)
        .expect("exports directory")
        .count();
    assert_eq!(package_count, 1, "exactly one package was written");
}

#[test]
fn the_export_job_is_send() {
    fn assert_send<T: Send>() {}
    assert_send::<fefw_ui::application::workspace::ExportJob>();
}
