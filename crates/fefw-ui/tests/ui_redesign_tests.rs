//! Comprehensive integration test suite verifying the UI interaction redesign contracts.

use std::fs;
use tempfile::tempdir;

mod support;

use fefw_core::domain::SaveFile;
use fefw_ui::application::history::VersionSourceKind;
use fefw_ui::application::workspace::{DiscardScope, EditIntent, NumericField};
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
    state
        .load_folder(ws_root.clone())
        .expect("load workspace folder");

    assert!(
        state.workspace().is_some(),
        "Expected active workspace session"
    );
    let sess = state.workspace().unwrap();

    // 1. Root Global must NOT be in managed documents
    assert!(
        !sess
            .documents()
            .iter()
            .any(|d| d.entry().path_key.as_str() == "Global"),
        "Root Global must not be a managed document"
    );

    // 2. Root Global MUST be recorded in excluded observations
    assert!(
        sess.coverage()
            .excluded_observations
            .iter()
            .any(|ex| ex.path_key.as_str() == "Global"),
        "Root Global must be explicitly captured as excluded"
    );

    // 3. Nested Global remains managed.
    assert!(
        sess.documents()
            .iter()
            .any(|d| d.entry().path_key.as_str() == "subdir/Global")
    );
    assert!(
        sess.documents()
            .iter()
            .any(|d| d.entry().path_key.as_str() == "Auto")
    );
    assert!(
        sess.documents()
            .iter()
            .any(|d| d.entry().path_key.as_str() == "Chapter_1")
    );

    // 4. History repository baseline #1 is established
    assert!(state.history_repo.is_some());
    let repo = state.history_repo.as_ref().unwrap();
    let versions = repo.list_versions().unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].display_number, 1);
    assert_eq!(versions[0].source_kind, VersionSourceKind::InitialBaseline);

    // 5. Re-opening the same folder reuses WorkspaceId and retains history
    let first_ws_id = state.workspace().unwrap().workspace_id();
    let mut state2 = AppState::new_in(app_dir.clone());
    state2.load_folder(ws_root).expect("load workspace");
    assert_eq!(state2.workspace().unwrap().workspace_id(), first_ws_id);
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
    fs::write(ws_root.join("Auto"), support::synthetic_save_bytes()).unwrap();

    let mut state = AppState::new_in(app_dir.clone());
    state.load_folder(ws_root).expect("load workspace");

    // Initially clean
    assert!(!state.is_dirty());

    let fid = state.current_file_id.expect("active save");
    let baseline_gold = state.current_gold();
    state
        .apply_numeric_edits(&[(NumericField::Gold, i64::from(baseline_gold) + 1)])
        .expect("edit currency");

    assert!(state.is_dirty());
    let pending = state.workspace().unwrap().compute_pending_changes();
    assert_eq!(pending.len(), 1);

    // Discard Document
    state
        .discard_scope(DiscardScope::Document { file_id: fid })
        .expect("discard document drafts");
    assert!(!state.is_dirty());
    let pending_after = state.workspace().unwrap().compute_pending_changes();
    assert!(pending_after.is_empty());

    assert_eq!(state.current_gold(), baseline_gold);
}

#[test]
fn no_change_save_preserves_history_and_unsettled_input_is_never_erased() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    let mut state = AppState::new_in(app_dir.clone());
    state.load_folder(ws_root.clone()).expect("load workspace");
    let original = fs::read(ws_root.join("Auto")).unwrap();
    let outcome = state.save_all().unwrap();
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
        state.current_file_id.unwrap(),
        None,
        fefw_ui::application::workspace::FieldId::new("economy.gold"),
        "-".to_string(),
        true,
    );
    assert!(state.save_all().is_err());
    assert_eq!(state.drafts.get("Auto/gold").unwrap().raw_text(), "-");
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
    fs::write(ws_root.join("Auto"), support::synthetic_save_bytes()).unwrap();

    let mut state = AppState::new_in(app_dir.clone());
    state.load_folder(ws_root.clone()).expect("load workspace");
    let original_gold = state.current_gold();
    state
        .apply_numeric_edits(&[(NumericField::Gold, i64::from(original_gold) + 1)])
        .expect("edit currency");

    // Save All (creates Version #2)
    state.save_all().expect("save workspace");
    assert!(!state.is_dirty());

    // Verify disk content updated for Auto
    let auto_disk = SaveFile::from_bytes(fs::read(ws_root.join("Auto")).unwrap(), None).unwrap();
    assert_eq!(
        auto_disk.economy().unwrap().unwrap().gold,
        original_gold + 1
    );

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
    let v_restored = state.restore_version(v1_id).unwrap();
    assert_eq!(v_restored.display_number, 3);
    assert_eq!(v_restored.source_kind, VersionSourceKind::Restore);

    // Disk content restored
    let auto_disk_restored = fs::read(ws_root.join("Auto")).unwrap();
    assert_eq!(auto_disk_restored, support::synthetic_save_bytes());

    // Global remains untouched
    let global_disk_restored = fs::read(ws_root.join("Global")).unwrap();
    assert_eq!(global_disk_restored, b"ROOT_GLOBAL_PROTECTED_DATA");
}

#[test]
fn test_ui_managed_export_package() {
    let (temp, app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new_in(app_dir.clone());
    state.load_folder(ws_root).expect("load workspace");

    let repo = state.history_repo.as_ref().unwrap();
    let versions = repo.list_versions().unwrap();
    let v1_id = versions[0].version_id;

    let export_dest = temp.path().join("exports");
    let pkg_root = state
        .prepare_export(v1_id, export_dest, "Test Package".to_string())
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
    fs::write(ws_root.join("Auto"), support::synthetic_save_bytes()).unwrap();

    let mut state = AppState::new_in(app_dir.clone());
    state.load_folder(ws_root.clone()).expect("load workspace");

    let repo = state.history_repo.as_ref().unwrap();
    let initial_versions = repo.list_versions().unwrap();
    assert_eq!(initial_versions.len(), 1);
    let v1_id = initial_versions[0].version_id;

    // 1. Add a new managed file to workspace on disk and reload to create Version #2
    let new_file_path = ws_root.join("Chapter_Added");
    fs::write(&new_file_path, b"NEW_CHAPTER_DATA").unwrap();
    state.load_folder(ws_root.clone()).expect("load workspace");

    let original_gold = state.current_gold();
    state
        .apply_numeric_edits(&[(NumericField::Gold, i64::from(original_gold) + 1)])
        .expect("edit currency");
    let _ = state.save_all();
    assert!(!state.is_dirty());

    let versions_v2 = state
        .history_repo
        .as_ref()
        .unwrap()
        .list_versions()
        .unwrap();
    assert_eq!(versions_v2.len(), 2);
    let v2_id = versions_v2[0].version_id;
    assert!(new_file_path.exists());

    // 2. Reject restore when workspace is dirty
    state.drafts.set_text(
        "draft_test_key",
        state.current_file_id.unwrap(),
        None,
        fefw_ui::application::workspace::FieldId("economy.gold".to_string()),
        "9999".to_string(),
        false,
    );
    assert!(state.is_dirty());

    let dirty_restore_res = state.restore_version(v1_id);
    assert!(
        dirty_restore_res.is_err(),
        "Restore must be rejected when workspace has unsettled drafts or pending changes"
    );

    // Clear draft so workspace is clean
    state.drafts.clear();
    assert!(!state.is_dirty());

    // 3. Execute restore to Version #1 (which did not have Chapter_Added)
    let restored_rec = state.restore_version(v1_id).unwrap();
    assert_eq!(restored_rec.source_kind, VersionSourceKind::Restore);

    // Chapter_Added must have been removed from disk because it was absent in Version #1
    assert!(
        !new_file_path.exists(),
        "File absent from restore target must be removed"
    );

    // Auto must be restored to original V1 content
    let auto_bytes = fs::read(ws_root.join("Auto")).unwrap();
    assert_eq!(auto_bytes, support::synthetic_save_bytes());

    // Global must remain untouched
    let global_bytes = fs::read(ws_root.join("Global")).unwrap();
    assert_eq!(global_bytes, b"ROOT_GLOBAL_PROTECTED_DATA");

    // Restoring the newer version recreates the missing managed file in the installed session.
    let previous_session = state.workspace().unwrap().session_id();
    state.restore_version(v2_id).unwrap();
    assert_ne!(state.workspace().unwrap().session_id(), previous_session);
    assert!(state.active_file_editable());
    assert!(
        state
            .active_file_snapshot()
            .is_some_and(|snapshot| snapshot.write_capability.allows_write()),
        "restored editable files must remain writable"
    );
    assert!(new_file_path.exists());
    let file_ids = state
        .workspace()
        .unwrap()
        .documents()
        .iter()
        .map(|document| document.entry().file_id)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(
        file_ids.len(),
        state.workspace().unwrap().documents().len(),
        "restored documents must retain unique stable file identities"
    );
}

#[test]
fn test_ui_draft_lifecycle_and_unsettled_save_rejection() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    fs::write(ws_root.join("Auto"), support::synthetic_save_bytes()).unwrap();

    let mut state = AppState::new_in(app_dir.clone());
    state.load_folder(ws_root.clone()).expect("load workspace");
    assert!(!state.is_dirty());

    // 1. Enter text draft for gold
    let draft_key = "economy:gold";
    state.drafts.set_text(
        draft_key,
        state.current_file_id.unwrap(),
        None,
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
    let save_err = state.save_all();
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
    if let Some(d) = state.drafts.get_mut(draft_key) {
        d.set_validation_error(Some("Invalid numeric value".to_string()));
    }
    assert!(state.drafts.has_errors());

    // 4. Settle draft (simulate commit via blur/submit)
    state.drafts.remove(draft_key);
    assert!(!state.drafts.has_errors());

    let current_gold = state.current_gold();
    state
        .apply_numeric_edits(&[(NumericField::Gold, i64::from(current_gold) + 1)])
        .expect("edit currency");
    assert!(state.is_dirty());

    let save_res = state.save_all().unwrap();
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
    state.load_folder(ws_root.clone()).expect("load workspace");

    // The interrupted save was rolled back before the capture.
    assert_eq!(
        fs::read(ws_root.join("Auto")).unwrap(),
        b"RECOVERED_AUTO_BYTES"
    );
    let session = state.workspace().expect("active session");
    let auto = session
        .documents()
        .iter()
        .find(|doc| doc.entry().path_key.as_str() == "Auto")
        .expect("Auto document");
    assert_eq!(
        auto.entry().content_sha256,
        content_sha256(b"RECOVERED_AUTO_BYTES"),
        "the session baseline must be the recovered bytes"
    );
    let history = state.history_repo.as_ref().expect("history repository");
    let versions = history.list_versions().unwrap();
    let baseline = versions.last().expect("baseline version");
    let entry = baseline
        .file(&auto.entry().path_key)
        .expect("baseline entry");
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
    state.load_folder(ws_root.clone()).expect("load workspace");

    let documents: Vec<(fefw_ui::application::workspace::FileId, String)> = state
        .workspace()
        .expect("session")
        .documents()
        .iter()
        .map(|doc| (doc.entry().file_id, doc.entry().display_path.clone()))
        .collect();
    assert!(documents.len() >= 2, "fixture needs at least two files");

    // The toolbar name follows the selected document identity, including raw files.
    for (file_id, name) in &documents {
        state.select_file(*file_id);
        assert_eq!(state.current_file_id, Some(*file_id));
        assert_eq!(
            state.active_slot_name(),
            *name,
            "the toolbar must name the selected file"
        );
    }
}

#[test]
fn a_save_is_refused_while_another_workspace_operation_holds_the_disk() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    let mut state = AppState::new_in(app_dir.clone());
    state.load_folder(ws_root.clone()).expect("load workspace");

    // Pretend a long operation is in flight: the save must not build a plan against bytes
    // that operation is about to replace.
    state.busy_operation.set(Some(WorkspaceOperation::Restore));
    let message = state
        .save_all()
        .expect_err("a refused save must report why")
        .to_string();
    assert!(
        message.contains("restore"),
        "the busy status must name the operation holding the workspace: {message}"
    );
    assert!(
        state.busy_operation.get().is_some(),
        "the refusal must not clear the in-flight operation"
    );

    // Once the other operation finishes, saving works again and the guard clears.
    state.busy_operation.set(None);
    let _ = state.save_all();
    assert!(
        state.busy_operation.get().is_none(),
        "the guard clears on every exit path"
    );
}

#[test]
fn an_open_is_refused_while_another_workspace_operation_holds_the_disk() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    let mut state = AppState::new_in(app_dir.clone());
    state.load_folder(ws_root.clone()).expect("load workspace");

    state.busy_operation.set(Some(WorkspaceOperation::Save));
    let message = state
        .load_folder(ws_root.clone())
        .expect_err("opening another folder mid-save must be refused");
    assert!(
        state.busy_operation.get().is_some(),
        "the refusal keeps the in-flight operation"
    );
    assert!(
        message.contains("save"),
        "the busy status must name the running operation: {message}"
    );
}

#[test]
fn history_jobs_own_the_workspace_until_their_completion() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    let mut state = AppState::new_in(app_dir);
    state.load_folder(ws_root.clone()).expect("load workspace");

    // A delete collects unreferenced history objects; nothing else may run while it does.
    state
        .begin_operation(WorkspaceOperation::Delete)
        .expect("the workspace is free");
    assert!(
        state.begin_open(ws_root.clone()).is_err(),
        "an open must be refused while a delete owns the workspace"
    );
    assert_eq!(
        state.busy_operation.get(),
        Some(WorkspaceOperation::Delete),
        "the refused open must not take the guard"
    );

    // A save must also be refused: it stages objects the collection could remove.
    let _ = state.save_all();
    assert_eq!(
        state.busy_operation.get(),
        Some(WorkspaceOperation::Delete),
        "a refused save must not take the guard"
    );

    state.end_operation();
    assert!(
        state.busy_operation.get().is_none(),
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
    state.load_folder(ws_root.clone()).expect("load workspace");
    let revision = state.workspace().expect("session").session_revision();
    state.busy_operation.set(Some(WorkspaceOperation::Save));

    let numeric = state
        .apply_numeric_edits(&[(NumericField::Gold, 1)])
        .expect_err("a numeric edit must be refused during a save");
    assert!(
        numeric.contains("save"),
        "the refusal must name the running operation: {numeric}"
    );

    let file_id = state.workspace().expect("session").documents()[0]
        .entry()
        .file_id;
    let typed = state.apply_intent(EditIntent::SetGold { file_id, gold: 2 });
    let typed_error = typed.expect_err("a typed edit must be refused during a save");
    assert!(
        typed_error.to_string().contains("save"),
        "the refusal must name the running operation: {typed_error}"
    );

    let message = state
        .discard_scope(DiscardScope::Workspace)
        .expect_err("a refused discard is an error status");
    assert!(
        message.contains("save"),
        "the busy status must name the running operation: {message}"
    );

    assert_eq!(
        state.workspace().expect("session").session_revision(),
        revision,
        "refused edits and discards must not move the session"
    );
    state.busy_operation.set(None);
}

#[test]
fn a_save_result_from_an_older_generation_is_rejected() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    fs::write(ws_root.join("Auto"), support::synthetic_save_bytes()).unwrap();
    let mut state = AppState::new_in(app_dir.clone());
    state.load_folder(ws_root.clone()).expect("load workspace");

    let original_gold = state.current_gold();
    state
        .apply_numeric_edits(&[(NumericField::Gold, i64::from(original_gold) + 1)])
        .expect("edit before save");
    // A completion frozen at the current revision applies.
    let job = state
        .prepare_save()
        .expect("prepare")
        .expect("a job for pending changes");
    let completion = job.execute();
    assert!(
        state.apply_save(completion).is_ok(),
        "a matching generation applies"
    );
    assert!(!state.is_dirty(), "an applied save clears the dirty flag");

    state
        .apply_numeric_edits(&[(NumericField::Gold, i64::from(original_gold) + 2)])
        .expect("edit after save was prepared");
    let job = state
        .prepare_save()
        .expect("prepare")
        .expect("a job for the second pending change");
    let completion = job.execute();
    state
        .apply_numeric_edits(&[(NumericField::Gold, i64::from(original_gold) + 3)])
        .expect("advance workspace while the save result is pending");
    let advanced = state.workspace().expect("session").session_revision();
    assert!(advanced > completion.generation());

    let rejected = state.apply_save(completion);
    assert!(
        rejected.is_err(),
        "a result built before the workspace advanced must be rejected"
    );
    assert_eq!(
        state.workspace().expect("session").session_revision(),
        advanced,
        "a rejected result must not advance the session or touch its baselines"
    );
}

#[test]
fn a_save_result_from_another_session_with_the_same_revision_is_rejected() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    fs::write(ws_root.join("Auto"), support::synthetic_save_bytes()).unwrap();
    let mut first = AppState::new_in(app_dir.clone());
    first
        .load_folder(ws_root.clone())
        .expect("load first workspace");

    let initial_gold = first.current_gold();
    first
        .apply_numeric_edits(&[(NumericField::Gold, i64::from(initial_gold) + 1)])
        .expect("edit first session");
    let completion = first
        .prepare_save()
        .expect("prepare")
        .expect("a job for pending changes")
        .execute();

    // Open the same folder in a second application instance: the workspace path is the
    // same, but the session identity is new and the revision counter restarts.
    let mut second = AppState::new_in(app_dir);
    second.load_folder(ws_root).expect("load second workspace");
    second
        .apply_numeric_edits(&[(NumericField::Gold, i64::from(initial_gold) + 2)])
        .expect("edit second session");
    assert_eq!(
        second.workspace().expect("session").session_revision(),
        completion.generation(),
        "the fixture must make the revision numbers coincide"
    );

    let revision = completion.generation();
    let rejected = second.apply_save(completion);
    assert!(
        rejected.is_err(),
        "a completion from another session must be rejected even at the same revision"
    );
    assert_eq!(
        second.workspace().expect("session").session_revision(),
        revision,
        "a rejected completion must not advance the second session"
    );
    assert!(
        second.is_dirty(),
        "a rejected completion must retain the second session's own edit"
    );
    assert_eq!(second.current_gold(), initial_gold + 2);
}

#[test]
fn the_save_job_is_send_so_it_can_run_on_a_blocking_worker() {
    fn assert_send<T: Send>() {}
    assert_send::<fefw_ui::application::workspace::SaveSnapshot>();
}

#[test]
fn the_open_job_runs_on_another_thread_and_installs_a_usable_session() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();

    let job =
        fefw_ui::application::workspace::OpenJob::new(ws_root.clone(), &app_dir.join("history"))
            .expect("open job");
    // Run the recovery/capture/baseline work off the test thread and hand the result back.
    let opened = std::thread::spawn(move || job.execute())
        .join()
        .expect("open worker did not panic")
        .expect("open succeeds on a worker thread");
    let mut state = AppState::new_in(app_dir.clone());
    state.apply_open(opened);

    assert!(state.workspace().is_some(), "an installed session");
    assert!(state.history_repo.is_some(), "an opened history repository");
    assert!(
        state.current_file_id.is_some(),
        "the first file is selected after opening"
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
    let job =
        fefw_ui::application::workspace::OpenJob::new(workspace.clone(), &app_dir.join("history"))
            .expect("open job");
    let started = std::time::Instant::now();
    let opened = std::thread::spawn(move || job.execute())
        .join()
        .expect("worker did not panic")
        .expect("real folder opens");
    let open_millis = started.elapsed().as_secs_f64() * 1000.0;

    let mut state = AppState::new_in(app_dir.clone());
    state.apply_open(opened);

    let documents = state.workspace().expect("session").documents().len();
    // 10 save slots: Global is excluded from managed documents.
    assert_eq!(documents, 10, "the real folder has ten managed documents");

    // 2. The Auto slot parses into a populated roster.
    state.select_file(
        state
            .workspace()
            .expect("session")
            .documents()
            .iter()
            .find(|document| document.entry().display_path == "Auto")
            .map(|document| document.entry().file_id)
            .expect("Auto slot"),
    );
    let unit_count = state.active_save().expect("Auto parsed").unit_count();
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
    assert!(state.is_dirty(), "the edit marks the workspace dirty");

    let job = state
        .prepare_save()
        .expect("prepare")
        .expect("a job for the pending change");
    started_time(&mut state, job, open_millis);
}

fn started_time(
    state: &mut AppState,
    job: fefw_ui::application::workspace::SaveSnapshot,
    open_millis: f64,
) {
    let generation = job.generation();
    let started = std::time::Instant::now();
    let completion = std::thread::spawn(move || job.execute())
        .join()
        .expect("save worker did not panic");
    let save_millis = started.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(completion.generation(), generation);

    state.apply_save(completion).expect("apply real save");

    let after = state
        .history_repo
        .as_ref()
        .expect("history")
        .list_versions()
        .expect("versions")
        .len();
    assert_eq!(after, 2, "a save publishes a second version");
    assert!(!state.is_dirty(), "the save clears the dirty flag");

    // Record the actual I/O cost so the design docs can cite real numbers.
    eprintln!(
        "real-open {open_millis:.1} ms, real-save {save_millis:.1} ms, \
         versions=2, files={}",
        state
            .workspace()
            .map_or(0, |session| session.documents().len())
    );
}

#[test]
fn a_history_delete_runs_on_a_worker_thread_and_keeps_the_newest_version() {
    let (_temp, app_dir, ws_root) = setup_test_workspace();
    fs::write(ws_root.join("Auto"), support::synthetic_save_bytes()).unwrap();
    let mut state = AppState::new_in(app_dir.clone());
    state.load_folder(ws_root.clone()).expect("load workspace");

    // Two versions: baseline + one save.
    let gold = state.current_gold();
    state
        .apply_numeric_edits(&[(NumericField::Gold, i64::from(gold) + 1)])
        .expect("edit before save");
    let _ = state.save_all();
    let versions = state
        .history_repo
        .as_ref()
        .expect("history")
        .list_versions()
        .expect("versions");
    assert_eq!(versions.len(), 2, "baseline plus one save");
    let baseline_id = versions[1].version_id;

    // Delete the baseline through the off-thread job.
    let job = state
        .prepare_history_delete(vec![baseline_id])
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
    state.load_folder(ws_root.clone()).expect("load workspace");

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
    let job = state
        .prepare_export(version_id, destination.clone(), "Version #1".to_string())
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
