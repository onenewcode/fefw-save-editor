use std::path::Path;
use tempfile::tempdir;
use uuid::Uuid;

use fefw_core::app::workspace::{CoveragePolicy, ExcludedObservation, PathKey, WorkspaceId};
use fefw_core::infra::history::HistoryRepository;
use fefw_core::infra::history::annotation::AnnotationResult;
use fefw_core::infra::history::version::{FileDiffStatus, VersionSourceKind};
use fefw_core::infra::workspace_reader::{CapturedFile, FileCapability};

fn make_test_captured_file(name: &str, content: &[u8]) -> CapturedFile {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(content);
    let hash: [u8; 32] = hasher.finalize().into();
    let pk = PathKey::from_relative_path(Path::new(name)).unwrap();

    CapturedFile {
        file_id: fefw_core::app::workspace::FileId(1),
        path_key: pk.clone(),
        display_path: pk.display_path(),
        byte_len: content.len() as u64,
        content_sha256: hash,
        bytes: content.to_vec(),
        capability: FileCapability::ReadOnlyRaw,
    }
}

#[test]
fn test_h01_h03_initial_baseline_and_object_storage() {
    let temp = tempdir().unwrap();
    let history_dir = temp.path().join("history");
    let ws_id = WorkspaceId::new();

    let mut repo = HistoryRepository::open(&history_dir, ws_id).unwrap();
    let policy = CoveragePolicy::managed_files_v2();

    let file_a = make_test_captured_file("Auto", b"AUTO_CONTENT_V1");
    let file_b = make_test_captured_file("Chapter_1", b"CHAPTER_CONTENT_V1");

    let excluded = vec![ExcludedObservation {
        path_key: PathKey::from_relative_path(Path::new("Global")).unwrap(),
        display_path: "Global".to_string(),
        policy_reason: "Root Global excluded".to_string(),
        exists: true,
        file_type: Some("regular_file".to_string()),
        byte_len: Some(64),
        modified_timestamp: None,
        metadata_error: None,
        observed_at: 1000,
    }];

    let tx_id = Uuid::new_v4();
    let v1 = repo
        .publish_initial_baseline(tx_id, &[file_a.clone(), file_b.clone()], &excluded, &policy)
        .unwrap();

    assert_eq!(v1.display_number, 1);
    assert_eq!(v1.source_kind, VersionSourceKind::InitialBaseline);

    // Verify content objects are physically written on disk and retrievable
    let bytes_a = repo.read_file_bytes(&file_a.content_sha256).unwrap();
    assert_eq!(bytes_a, b"AUTO_CONTENT_V1");

    let bytes_b = repo.read_file_bytes(&file_b.content_sha256).unwrap();
    assert_eq!(bytes_b, b"CHAPTER_CONTENT_V1");
}

#[test]
fn test_h06_idempotency_and_plan_mismatch() {
    let temp = tempdir().unwrap();
    let history_dir = temp.path().join("history");
    let ws_id = WorkspaceId::new();

    let mut repo = HistoryRepository::open(&history_dir, ws_id).unwrap();
    let policy = CoveragePolicy::managed_files_v2();

    let file_a = make_test_captured_file("Auto", b"CONTENT");
    let tx_id = Uuid::new_v4();
    let plan_hash1 = [1u8; 32];

    // Initial baseline
    repo.publish_initial_baseline(Uuid::new_v4(), std::slice::from_ref(&file_a), &[], &policy)
        .unwrap();

    // 1. First publish of Save version
    let v2 = repo
        .publish_version(
            tx_id,
            plan_hash1,
            VersionSourceKind::Save,
            std::slice::from_ref(&file_a),
            &[],
            &policy,
            None,
        )
        .unwrap();
    assert_eq!(v2.display_number, 2);

    // 2. Same tx_id and same plan_hash -> idempotent return
    let v2_dup = repo
        .publish_version(
            tx_id,
            plan_hash1,
            VersionSourceKind::Save,
            std::slice::from_ref(&file_a),
            &[],
            &policy,
            None,
        )
        .unwrap();
    assert_eq!(v2_dup.version_id, v2.version_id);
    assert_eq!(v2_dup.display_number, 2);

    // 3. Same tx_id with different plan_hash -> Error
    let plan_hash2 = [2u8; 32];
    let err = repo.publish_version(
        tx_id,
        plan_hash2,
        VersionSourceKind::Save,
        &[file_a],
        &[],
        &policy,
        None,
    );
    assert!(err.is_err());
}

#[test]
fn test_h08_h11_h12_recycle_bin_and_strong_reference_protection() {
    let temp = tempdir().unwrap();
    let history_dir = temp.path().join("history");
    let ws_id = WorkspaceId::new();

    let mut repo = HistoryRepository::open(&history_dir, ws_id).unwrap();
    let policy = CoveragePolicy::managed_files_v2();

    let file_a1 = make_test_captured_file("Auto", b"AUTO_1");
    let file_a2 = make_test_captured_file("Auto", b"AUTO_2");

    // V1: Initial Baseline
    let v1 = repo
        .publish_initial_baseline(Uuid::new_v4(), &[file_a1], &[], &policy)
        .unwrap();

    // V2: Save
    let v2 = repo
        .publish_version(
            Uuid::new_v4(),
            [1u8; 32],
            VersionSourceKind::Save,
            std::slice::from_ref(&file_a2),
            &[],
            &policy,
            None,
        )
        .unwrap();

    // V3: Restore from V1 (RestoreSource dependency on V1)
    let v3 = repo
        .publish_version(
            Uuid::new_v4(),
            [2u8; 32],
            VersionSourceKind::Restore,
            &[file_a2],
            &[],
            &policy,
            Some(v1.version_id),
        )
        .unwrap();

    // Protection 1: Cannot move baseline or current active version to trash
    assert!(repo.move_to_trash(&[v1.version_id]).is_err()); // V1 is baseline
    assert!(repo.move_to_trash(&[v3.version_id]).is_err()); // V3 is current active

    // V2 is neither baseline nor current -> can be moved to trash
    repo.move_to_trash(&[v2.version_id]).unwrap();
    let versions = repo.list_versions(false).unwrap();
    assert_eq!(versions.len(), 2); // V1 and V3 active

    // Purge V2
    repo.purge_versions(&[v2.version_id]).unwrap();
    let purged_v2 = repo.get_version(v2.version_id).unwrap().unwrap();
    assert!(purged_v2.state.is_purged());
}

#[test]
fn test_h14_shared_objects_and_gc() {
    let temp = tempdir().unwrap();
    let history_dir = temp.path().join("history");
    let ws_id = WorkspaceId::new();

    let mut repo = HistoryRepository::open(&history_dir, ws_id).unwrap();
    let policy = CoveragePolicy::managed_files_v2();

    let shared_content = b"SHARED_CONTENT_BYTES";
    let file_shared = make_test_captured_file("Shared", shared_content);

    let _v1 = repo
        .publish_initial_baseline(
            Uuid::new_v4(),
            std::slice::from_ref(&file_shared),
            &[],
            &policy,
        )
        .unwrap();

    let file_unique = make_test_captured_file("Unique", b"UNIQUE_V2");
    let v2 = repo
        .publish_version(
            Uuid::new_v4(),
            [1u8; 32],
            VersionSourceKind::Save,
            &[file_shared.clone(), file_unique.clone()],
            &[],
            &policy,
            None,
        )
        .unwrap();

    // V3: drops unique file, only retains shared
    let _v3 = repo
        .publish_version(
            Uuid::new_v4(),
            [2u8; 32],
            VersionSourceKind::Save,
            std::slice::from_ref(&file_shared),
            &[],
            &policy,
            None,
        )
        .unwrap();

    // Trash and purge V2
    repo.move_to_trash(&[v2.version_id]).unwrap();
    repo.purge_versions(&[v2.version_id]).unwrap();

    // Run GC: Unique object should be purged, Shared object MUST be preserved!
    let cleaned = repo.run_gc().unwrap();
    assert_eq!(cleaned, 1); // 1 object removed (unique)

    // Shared object is still readable!
    let shared_read = repo.read_file_bytes(&file_shared.content_sha256).unwrap();
    assert_eq!(shared_read, shared_content);

    // Unique object is no longer present
    assert!(repo.read_file_bytes(&file_unique.content_sha256).is_err());
}

#[test]
fn test_h20_h21_h22_annotations_unicode_limit_cas_and_idempotency() {
    let temp = tempdir().unwrap();
    let history_dir = temp.path().join("history");
    let ws_id = WorkspaceId::new();

    let mut repo = HistoryRepository::open(&history_dir, ws_id).unwrap();
    let policy = CoveragePolicy::managed_files_v2();

    let file_a = make_test_captured_file("Auto", b"AUTO");
    let v1 = repo
        .publish_initial_baseline(Uuid::new_v4(), &[file_a], &[], &policy)
        .unwrap();

    // 1. Exceeding 1000 unicode scalars is rejected
    let too_long: String = (0..1001).map(|_| '战').collect();
    let err = repo.update_annotation(v1.version_id, "op1", 1, &too_long);
    assert!(err.is_err());

    // 2. Successful update
    let valid_note = "Valid save note 战 123";
    let res1 = repo
        .update_annotation(v1.version_id, "op1", 1, valid_note)
        .unwrap();
    assert_eq!(
        res1,
        AnnotationResult::Updated {
            version_id: v1.version_id,
            new_revision: 2,
            note: valid_note.to_string(),
        }
    );

    // 3. Idempotent call with same op_id
    let res1_dup = repo
        .update_annotation(v1.version_id, "op1", 1, valid_note)
        .unwrap();
    assert_eq!(
        res1_dup,
        AnnotationResult::Updated {
            version_id: v1.version_id,
            new_revision: 2,
            note: valid_note.to_string(),
        }
    );

    // 4. Same note with new op_id -> NoChange
    let res2 = repo
        .update_annotation(v1.version_id, "op2", 2, valid_note)
        .unwrap();
    assert_eq!(
        res2,
        AnnotationResult::NoChange {
            version_id: v1.version_id,
            revision: 2,
        }
    );

    // 5. CAS revision conflict
    let res3 = repo
        .update_annotation(v1.version_id, "op3", 999, "New note")
        .unwrap();
    assert!(matches!(
        res3,
        AnnotationResult::Conflict {
            current_revision: 2,
            ..
        }
    ));
}

#[test]
fn test_h23_compare_versions_same_workspace_and_reject_cross_workspace() {
    let temp = tempdir().unwrap();
    let history_dir = temp.path().join("history");
    let ws_id1 = WorkspaceId::new();
    let ws_id2 = WorkspaceId::new();

    let mut repo1 = HistoryRepository::open(history_dir.join("ws1"), ws_id1).unwrap();
    let mut repo2 = HistoryRepository::open(history_dir.join("ws2"), ws_id2).unwrap();
    let policy = CoveragePolicy::managed_files_v2();

    let file_a1 = make_test_captured_file("Auto", b"AUTO_V1");
    let file_b1 = make_test_captured_file("Chapter_1", b"CH1");
    let v1_ws1 = repo1
        .publish_initial_baseline(Uuid::new_v4(), &[file_a1, file_b1], &[], &policy)
        .unwrap();

    let file_a2 = make_test_captured_file("Auto", b"AUTO_V2_CHANGED");
    let file_c2 = make_test_captured_file("Chapter_2", b"CH2_NEW");
    let v2_ws1 = repo1
        .publish_version(
            Uuid::new_v4(),
            [1u8; 32],
            VersionSourceKind::Save,
            &[file_a2, file_c2],
            &[],
            &policy,
            None,
        )
        .unwrap();

    let v1_ws2 = repo2
        .publish_initial_baseline(Uuid::new_v4(), &[], &[], &policy)
        .unwrap();

    // Same workspace comparison
    let cmp = repo1
        .compare_versions(v1_ws1.version_id, v2_ws1.version_id)
        .unwrap();
    assert_eq!(cmp.entries.len(), 3); // Auto (modified), Chapter_1 (removed), Chapter_2 (added)

    let auto_entry = cmp
        .entries
        .iter()
        .find(|e| e.display_path == "Auto")
        .unwrap();
    assert_eq!(auto_entry.status, FileDiffStatus::Modified);

    let ch1_entry = cmp
        .entries
        .iter()
        .find(|e| e.display_path == "Chapter_1")
        .unwrap();
    assert_eq!(ch1_entry.status, FileDiffStatus::Removed);

    let ch2_entry = cmp
        .entries
        .iter()
        .find(|e| e.display_path == "Chapter_2")
        .unwrap();
    assert_eq!(ch2_entry.status, FileDiffStatus::Added);

    // Cross-workspace comparison MUST fail
    let cross_err = repo1.compare_versions(v1_ws1.version_id, v1_ws2.version_id);
    assert!(cross_err.is_err());
}
