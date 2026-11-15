//! Comprehensive integration test suite verifying the UI interaction redesign contracts.

use std::fs;
use std::sync::Mutex;
use tempfile::tempdir;

use fefw_core::app::workspace::changes::DiscardScope;
use fefw_core::infra::history::annotation::AnnotationResult;
use fefw_core::infra::history::version::VersionSourceKind;
use fefw_ui::state::AppState;
use fefw_ui::state::operations::WorkspaceCoordinator;

static TEST_MUTEX: Mutex<()> = Mutex::new(());

fn setup_test_workspace() -> (
    std::sync::MutexGuard<'static, ()>,
    tempfile::TempDir,
    std::path::PathBuf,
    std::path::PathBuf,
) {
    let lock = TEST_MUTEX.lock().unwrap();
    let temp = tempdir().unwrap();
    let app_dir = temp.path().join("app_data");
    let ws_root = temp.path().join("000");

    fs::create_dir_all(&app_dir).unwrap();
    fs::create_dir_all(&ws_root).unwrap();
    fs::create_dir_all(ws_root.join("subdir")).unwrap();

    // Set isolated app dir for AppPaths
    unsafe {
        std::env::set_var("FEFW_APP_DIR", &app_dir);
    }

    // Populate workspace
    fs::write(ws_root.join("Auto"), b"AUTO_SAVE_DATA_BYTES").unwrap();
    fs::write(ws_root.join("Auto.bak"), b"AUTO_VIRGIN_BACKUP_BYTES").unwrap();
    fs::write(ws_root.join("Chapter_1"), b"CHAPTER_1_DATA_BYTES").unwrap();
    fs::write(ws_root.join("subdir/Global"), b"SUBDIR_GLOBAL_BYTES").unwrap();
    fs::write(ws_root.join("Global"), b"ROOT_GLOBAL_PROTECTED_DATA").unwrap();

    (lock, temp, app_dir, ws_root)
}

#[test]
fn test_ui_workspace_open_and_global_exclusion() {
    let (_lock, _temp, _app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new();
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

    // 3. Nested Global remains managed; .bak entries are excluded at any depth.
    assert!(
        sess.documents
            .iter()
            .any(|d| d.entry.path_key.as_str() == "subdir/Global")
    );
    assert!(
        !sess
            .documents
            .iter()
            .any(|d| d.entry.path_key.as_str() == "Auto.bak")
    );
    assert!(
        sess.coverage
            .excluded_observations
            .iter()
            .any(|ex| ex.path_key.as_str() == "Auto.bak")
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
    let versions = repo.list_versions(false).unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].display_number, 1);
    assert_eq!(versions[0].source_kind, VersionSourceKind::InitialBaseline);

    // 5. Re-opening the same folder reuses WorkspaceId and retains history
    let first_ws_id = state.workspace_id.unwrap();
    let mut state2 = AppState::new();
    assert!(state2.load_folder(ws_root));
    assert_eq!(state2.workspace_id.unwrap(), first_ws_id);
    let repo2 = state2.history_repo.as_ref().unwrap();
    let versions2 = repo2.list_versions(false).unwrap();
    assert_eq!(
        versions2.len(),
        1,
        "Reopened folder reuses existing baseline without duplicate creation"
    );
}

#[test]
fn refreshing_a_clean_workspace_discovers_added_managed_files() {
    let (_lock, _temp, _app_dir, ws_root) = setup_test_workspace();
    let mut state = AppState::new();
    assert!(state.load_folder(ws_root.clone()));

    let chapter_id = state
        .session
        .as_ref()
        .unwrap()
        .documents
        .iter()
        .find(|document| document.entry.path_key.as_str() == "Chapter_1")
        .unwrap()
        .entry
        .file_id;
    state.switch_file(chapter_id);
    let initial_count = state.session.as_ref().unwrap().documents.len();

    fs::write(ws_root.join("Chapter_New"), b"NEW_CHAPTER_DATA").unwrap();
    fs::write(ws_root.join("Chapter_New.BAK"), b"IGNORED_BACKUP").unwrap();
    assert!(state.refresh_workspace());

    let session = state.session.as_ref().unwrap();
    assert_eq!(session.documents.len(), initial_count + 1);
    assert!(
        session
            .documents
            .iter()
            .any(|document| document.entry.path_key.as_str() == "Chapter_New")
    );
    assert!(
        session
            .coverage
            .excluded_observations
            .iter()
            .any(|entry| entry.path_key.as_str() == "Chapter_New.BAK")
    );
    let selected = session
        .get_document(state.current_file_id.unwrap())
        .unwrap();
    assert_eq!(selected.entry.path_key.as_str(), "Chapter_1");
}

#[test]
fn test_ui_scoped_discard_and_dirty_tracking() {
    let (_lock, _temp, _app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new();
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
    let (_lock, _temp, _app_dir, ws_root) = setup_test_workspace();
    let mut state = AppState::new();
    assert!(state.load_folder(ws_root.clone()));
    let original = fs::read(ws_root.join("Auto")).unwrap();
    let outcome = WorkspaceCoordinator::save_all(&mut state).unwrap();
    assert!(matches!(
        outcome,
        fefw_ui::state::operations::SaveOutcome::NoChange
    ));
    assert_eq!(
        state
            .history_repo
            .as_ref()
            .unwrap()
            .list_versions(false)
            .unwrap()
            .len(),
        1
    );

    state.drafts.set_text(
        "Auto/gold",
        fefw_core::app::workspace::FieldId::new("economy.gold"),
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
            .list_versions(false)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(fs::read(ws_root.join("Auto")).unwrap(), original);
}

#[test]
fn test_ui_save_all_and_version_restore() {
    let (_lock, _temp, _app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new();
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
    let versions = repo.list_versions(false).unwrap();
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
    let (_lock, temp, _app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new();
    assert!(state.load_folder(ws_root));

    let repo = state.history_repo.as_ref().unwrap();
    let versions = repo.list_versions(false).unwrap();
    let v1_id = versions[0].version_id;

    let export_dest = temp.path().join("exports");
    let pkg_root =
        WorkspaceCoordinator::export_version(&state, v1_id, export_dest, "Test Package").unwrap();

    assert!(pkg_root.exists());
    assert!(pkg_root.join("files").is_dir());
    assert!(pkg_root.join("manifest.json").is_file());
    assert!(pkg_root.join("coverage.json").is_file());
    assert!(pkg_root.join("export.json").is_file());

    // Verify files/ contains managed files but NOT root Global
    assert!(pkg_root.join("files").join("Auto").is_file());
    assert!(pkg_root.join("files").join("Chapter_1").is_file());
    assert!(!pkg_root.join("files").join("Global").exists());

    // Verify coverage.json documents Global exclusion
    let coverage_content = fs::read_to_string(pkg_root.join("coverage.json")).unwrap();
    assert!(coverage_content.contains("Global"));
    assert!(coverage_content.contains("未包含根目录 Global"));
}

#[test]
fn test_ui_annotation_cas_and_unicode_limit() {
    let (_lock, _temp, _app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new();
    assert!(state.load_folder(ws_root));

    let repo = state.history_repo.as_mut().unwrap();
    let versions = repo.list_versions(false).unwrap();
    let v1_id = versions[0].version_id;

    // 1. Initial annotation update (expected revision 1, increments to 2)
    let res = repo
        .update_annotation(v1_id, "op_1", 1, "Initial version baseline")
        .unwrap();
    match res {
        AnnotationResult::Updated { new_revision, .. } => {
            assert_eq!(new_revision, 2);
        }
        _ => panic!("Expected updated annotation result"),
    }

    // 2. CAS Conflict with stale revision 1
    let conflict = repo
        .update_annotation(v1_id, "op_2", 1, "Stale revision update")
        .unwrap();
    match conflict {
        AnnotationResult::Conflict {
            current_revision, ..
        } => {
            assert_eq!(current_revision, 2);
        }
        _ => panic!("Expected conflict result"),
    }

    // 3. Exceeding 1000 Unicode characters
    let long_note = "A".repeat(1001);
    let too_long = repo.update_annotation(v1_id, "op_3", 2, &long_note);
    assert!(
        too_long.is_err(),
        "Expected error for note > 1000 characters"
    );
}

#[test]
fn test_ui_recycle_bin_and_permanent_purge_protection() {
    let (_lock, _temp, _app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new();
    assert!(state.load_folder(ws_root.clone()));

    // Create Version #2
    {
        let sess = state.session.as_mut().unwrap();
        let auto_doc = sess
            .documents
            .iter_mut()
            .find(|d| d.entry.path_key.as_str() == "Auto")
            .unwrap();
        auto_doc.working_bytes = b"AUTO_PURGE_TEST_V2".to_vec();
    }
    state.save_all();
    assert!(!state.is_dirty());

    // Create Version #3 (makes Version #2 an intermediate historical snapshot)
    {
        let sess = state.session.as_mut().unwrap();
        let auto_doc = sess
            .documents
            .iter_mut()
            .find(|d| d.entry.path_key.as_str() == "Auto")
            .unwrap();
        auto_doc.working_bytes = b"AUTO_PURGE_TEST_V3".to_vec();
    }
    state.save_all();
    assert!(!state.is_dirty());

    let repo = state.history_repo.as_mut().unwrap();
    let versions = repo.list_versions(false).unwrap();
    assert_eq!(versions.len(), 3);
    let v3_id = versions[0].version_id;
    let v2_id = versions[1].version_id;
    let v1_id = versions[2].version_id;

    // 1. Current version (#3) and Baseline version (#1) are protected from trash
    let current_trash = repo.move_to_trash(&[v3_id]);
    assert!(current_trash.is_err(), "Current version cannot be trashed");

    let baseline_trash = repo.move_to_trash(&[v1_id]);
    assert!(
        baseline_trash.is_err(),
        "Baseline version cannot be trashed"
    );

    // 2. Move intermediate Version #2 to trash
    repo.move_to_trash(&[v2_id]).unwrap();

    // Active list now only has Versions #3 and #1
    let active_versions = repo.list_versions(false).unwrap();
    assert_eq!(active_versions.len(), 2);
    assert!(!active_versions.iter().any(|v| v.version_id == v2_id));

    // Full list including trash has all 3 versions
    let all_versions = repo.list_versions(true).unwrap();
    assert_eq!(all_versions.len(), 3);
    let v2_record = all_versions.iter().find(|v| v.version_id == v2_id).unwrap();
    assert_eq!(
        v2_record.state,
        fefw_core::infra::history::version::VersionState::Trash
    );

    // 3. Restore Version #2 from trash back to active
    repo.restore_from_trash(&[v2_id]).unwrap();
    let restored_active = repo.list_versions(false).unwrap();
    assert_eq!(restored_active.len(), 3);

    // 4. Move to trash again and permanently purge
    repo.move_to_trash(&[v2_id]).unwrap();
    repo.purge_versions(&[v2_id]).unwrap();

    // Run GC on unreferenced objects
    let gc_count = repo.run_gc().unwrap();
    assert!(gc_count > 0, "Expected GC to delete unreferenced blobs");

    // Version #2 is now Purged, active list has 2 versions (#3 and #1)
    let active_after_purge = repo.list_versions(false).unwrap();
    assert_eq!(active_after_purge.len(), 2);
    assert_eq!(active_after_purge[0].version_id, v3_id);
    assert_eq!(active_after_purge[1].version_id, v1_id);
}

#[test]
fn test_ui_restore_removes_absent_files_and_rejects_dirty_restore() {
    let (_lock, _temp, _app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new();
    assert!(state.load_folder(ws_root.clone()));

    let repo = state.history_repo.as_ref().unwrap();
    let initial_versions = repo.list_versions(false).unwrap();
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
        .list_versions(false)
        .unwrap();
    assert_eq!(versions_v2.len(), 2);
    assert!(new_file_path.exists());

    // 2. Reject restore when workspace is dirty
    state.drafts.set_text(
        "draft_test_key",
        fefw_core::app::workspace::FieldId("economy.gold".to_string()),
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
    let (_lock, _temp, _app_dir, ws_root) = setup_test_workspace();

    let mut state = AppState::new();
    assert!(state.load_folder(ws_root.clone()));
    assert!(!state.is_dirty());

    // 1. Enter text draft for gold
    let draft_key = "economy:gold";
    state.drafts.set_text(
        draft_key,
        fefw_core::app::workspace::FieldId("gold".to_string()),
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
    match save_res {
        fefw_ui::state::operations::SaveOutcome::Saved { display_number, .. } => {
            assert_eq!(display_number, 2);
        }
        _ => panic!("Expected Saved outcome"),
    }
    assert!(!state.is_dirty());
}
