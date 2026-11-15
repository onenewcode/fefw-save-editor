use std::fs;
use std::io::Write;
use std::path::Path;
use tempfile::tempdir;
use uuid::Uuid;

use fefw_core::app::workspace::{
    CompositeFreezeToken, CoveragePolicy, FileId, FolderGeneration, PathKey, SessionId, WorkspaceId,
};
use fefw_core::infra::history::HistoryRepository;
use fefw_core::infra::history::version::VersionSourceKind;
use fefw_core::infra::transactions::compensation::CompensationExecutor;
use fefw_core::infra::transactions::coordinator::TransactionCoordinator;
use fefw_core::infra::transactions::export::ExportCoordinator;
use fefw_core::infra::transactions::journal::{TransactionJournal, TransactionPhase};
use fefw_core::infra::transactions::plan::{PlanAction, PlanActionKind, SavePlan};
use fefw_core::infra::transactions::recovery::{RecoveryOutcome, RecoveryScanner};
use fefw_core::infra::workspace_reader::{CapturedFile, FileCapability, WorkspaceReader};

fn compute_hash(data: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize().into()
}

fn make_captured_file(name: &str, content: &[u8]) -> CapturedFile {
    let hash = compute_hash(content);
    let pk = PathKey::from_relative_path(Path::new(name)).unwrap();
    CapturedFile {
        file_id: FileId(1),
        path_key: pk.clone(),
        display_path: pk.display_path(),
        byte_len: content.len() as u64,
        content_sha256: hash,
        bytes: content.to_vec(),
        capability: FileCapability::ReadOnlyRaw,
    }
}

fn dummy_freeze_token(
    session_id: SessionId,
    folder_gen: FolderGeneration,
    manifest_hash: [u8; 32],
    policy_hash: [u8; 32],
) -> CompositeFreezeToken {
    CompositeFreezeToken {
        save_attempt_id: Uuid::new_v4(),
        freeze_id: Uuid::new_v4(),
        session_id,
        folder_generation: folder_gen,
        core_revision: 1,
        baseline_manifest_hash: manifest_hash,
        coverage_policy_hash: policy_hash,
        draft_set_revision: 1,
        input_watermark: 1,
        apply_watermark: 1,
        settled_generations: Vec::new(),
    }
}

#[test]
fn test_t01_t04_normal_save_transaction_and_global_exclusion() {
    let temp = tempdir().unwrap();
    let ws_root = temp.path().join("workspace");
    fs::create_dir_all(&ws_root).unwrap();

    // Create files in workspace: Auto, Chapter_1, and root Global
    let auto_v1 = b"AUTO_INITIAL_CONTENT";
    let ch1_v1 = b"CHAPTER_1_CONTENT";
    let global_bytes = b"ROOT_GLOBAL_PROTECTED_DATA";

    fs::write(ws_root.join("Auto"), auto_v1).unwrap();
    fs::write(ws_root.join("Chapter_1"), ch1_v1).unwrap();
    fs::write(ws_root.join("Global"), global_bytes).unwrap();

    let history_dir = temp.path().join("history");
    let journal_dir = temp.path().join("journal");
    let ws_id = WorkspaceId::new();
    let mut history = HistoryRepository::open(&history_dir, ws_id).unwrap();

    // 1. Initial baseline read
    let policy = CoveragePolicy::managed_files_v2();
    let reader = WorkspaceReader::with_default_config();
    let initial_capture = reader
        .capture_workspace(&ws_root, ws_id, FolderGeneration::initial(), &policy)
        .unwrap();
    assert_eq!(initial_capture.files.len(), 2); // Auto & Chapter_1; Global strictly excluded!

    let v1 = history
        .publish_initial_baseline(
            Uuid::new_v4(),
            &initial_capture.files,
            &initial_capture.excluded,
            &policy,
        )
        .unwrap();

    // 2. Prepare Save: Auto is updated, Chapter_1 is preserved, Global is excluded
    let auto_v2 = b"AUTO_UPDATED_CONTENT_V2";
    let auto_v2_hash = compute_hash(auto_v2);
    let auto_file_v2 = make_captured_file("Auto", auto_v2);
    let ch1_file = initial_capture
        .files
        .iter()
        .find(|f| f.path_key.as_str() == "Chapter_1")
        .unwrap()
        .clone();

    let tx_id = Uuid::new_v4();
    let freeze_token = dummy_freeze_token(
        SessionId::new(),
        initial_capture.folder_generation,
        v1.manifest_hash,
        policy.policy_hash(),
    );

    let plan = SavePlan::new(
        tx_id,
        ws_id,
        Some(v1.version_id),
        policy.policy_id.clone(),
        policy.policy_hash(),
        freeze_token,
        vec![
            PlanAction {
                path_key: PathKey::from_relative_path(Path::new("Auto")).unwrap(),
                kind: PlanActionKind::Replace {
                    pre_sha256: compute_hash(auto_v1),
                    post_sha256: auto_v2_hash,
                    byte_len: auto_v2.len() as u64,
                },
            },
            PlanAction {
                path_key: PathKey::from_relative_path(Path::new("Chapter_1")).unwrap(),
                kind: PlanActionKind::Preserve {
                    sha256: compute_hash(ch1_v1),
                },
            },
            PlanAction {
                path_key: PathKey::from_relative_path(Path::new("Global")).unwrap(),
                kind: PlanActionKind::Exclude {
                    reason: "Root Global strict exclusion".to_string(),
                },
            },
        ],
    );

    // 3. Execute Save
    let v2_rec = TransactionCoordinator::execute_save(
        &ws_root,
        &plan,
        &[auto_file_v2, ch1_file],
        &initial_capture.excluded,
        &policy,
        &mut history,
        &journal_dir,
    )
    .unwrap();

    assert_eq!(v2_rec.display_number, 2);
    assert_eq!(v2_rec.source_kind, VersionSourceKind::Save);

    // 4. Verify disk state
    let disk_auto = fs::read(ws_root.join("Auto")).unwrap();
    assert_eq!(disk_auto, auto_v2);

    let disk_ch1 = fs::read(ws_root.join("Chapter_1")).unwrap();
    assert_eq!(disk_ch1, ch1_v1);

    // Global must remain 100% untouched
    let disk_global = fs::read(ws_root.join("Global")).unwrap();
    assert_eq!(disk_global, global_bytes);

    // Committed operation must exist in SQLite
    let op = history.get_committed_operation(tx_id).unwrap();
    assert!(op.is_some());
    let (committed_hash, v_id) = op.unwrap();
    assert_eq!(committed_hash, plan.plan_hash);
    assert_eq!(v_id, v2_rec.version_id);
}

#[test]
fn test_global_and_protected_files_invariants() {
    let temp = tempdir().unwrap();
    let ws_root = temp.path().join("workspace");
    fs::create_dir_all(&ws_root).unwrap();

    let history_dir = temp.path().join("history");
    let journal_dir = temp.path().join("journal");
    let ws_id = WorkspaceId::new();
    let mut history = HistoryRepository::open(&history_dir, ws_id).unwrap();
    let policy = CoveragePolicy::managed_files_v2();

    let freeze_token = dummy_freeze_token(
        SessionId::new(),
        FolderGeneration::initial(),
        [0u8; 32],
        policy.policy_hash(),
    );

    // 1. Violation: Attempting to Replace root Global
    let plan_invalid_global = SavePlan::new(
        Uuid::new_v4(),
        ws_id,
        None,
        policy.policy_id.clone(),
        policy.policy_hash(),
        freeze_token.clone(),
        vec![PlanAction {
            path_key: PathKey::from_relative_path(Path::new("Global")).unwrap(),
            kind: PlanActionKind::Replace {
                pre_sha256: [1u8; 32],
                post_sha256: [2u8; 32],
                byte_len: 10,
            },
        }],
    );

    let err1 = TransactionCoordinator::execute_save(
        &ws_root,
        &plan_invalid_global,
        &[],
        &[],
        &policy,
        &mut history,
        &journal_dir,
    );
    assert!(err1.is_err());
    assert!(err1.unwrap_err().to_string().contains("Root Global"));

    // 2. Violation: Attempting to Replace a .bak file
    let plan_invalid_bak = SavePlan::new(
        Uuid::new_v4(),
        ws_id,
        None,
        policy.policy_id.clone(),
        policy.policy_hash(),
        freeze_token.clone(),
        vec![PlanAction {
            path_key: PathKey::from_relative_path(Path::new("Auto.bak")).unwrap(),
            kind: PlanActionKind::Replace {
                pre_sha256: [1u8; 32],
                post_sha256: [2u8; 32],
                byte_len: 10,
            },
        }],
    );

    let err2 = TransactionCoordinator::execute_save(
        &ws_root,
        &plan_invalid_bak,
        &[],
        &[],
        &policy,
        &mut history,
        &journal_dir,
    );
    assert!(err2.is_err());
    assert!(err2.unwrap_err().to_string().contains("Protected file"));

    // 3. Violation: Attempting to Remove a file in _snapshots/
    let plan_invalid_snap = SavePlan::new(
        Uuid::new_v4(),
        ws_id,
        None,
        policy.policy_id.clone(),
        policy.policy_hash(),
        freeze_token,
        vec![PlanAction {
            path_key: PathKey::from_relative_path(Path::new("_snapshots/old_save")).unwrap(),
            kind: PlanActionKind::Remove {
                pre_sha256: [1u8; 32],
            },
        }],
    );

    let err3 = TransactionCoordinator::execute_save(
        &ws_root,
        &plan_invalid_snap,
        &[],
        &[],
        &policy,
        &mut history,
        &journal_dir,
    );
    assert!(err3.is_err());
    assert!(err3.unwrap_err().to_string().contains("Protected file"));
}

#[test]
fn test_t07_t12_reverse_cas_compensation() {
    let temp = tempdir().unwrap();
    let ws_root = temp.path().join("workspace");
    fs::create_dir_all(&ws_root).unwrap();

    let auto_v1 = b"AUTO_INITIAL_BYTES";
    let auto_v1_hash = compute_hash(auto_v1);
    fs::write(ws_root.join("Auto"), auto_v1).unwrap();

    let history_dir = temp.path().join("history");
    let ws_id = WorkspaceId::new();
    let mut history = HistoryRepository::open(&history_dir, ws_id).unwrap();

    // Store pre-image object in history repository
    history.store_object(auto_v1).unwrap();

    let auto_v2 = b"AUTO_MODIFIED_BYTES";
    let auto_v2_hash = compute_hash(auto_v2);
    let tx_id = Uuid::new_v4();

    // Simulate that Auto was modified to v2 during applying phase
    fs::write(ws_root.join("Auto"), auto_v2).unwrap();

    let actions = vec![PlanAction {
        path_key: PathKey::from_relative_path(Path::new("Auto")).unwrap(),
        kind: PlanActionKind::Replace {
            pre_sha256: auto_v1_hash,
            post_sha256: auto_v2_hash,
            byte_len: auto_v2.len() as u64,
        },
    }];

    // 1. Compensate: must restore Auto to auto_v1
    CompensationExecutor::reverse_compensate(&ws_root, &actions, &history, tx_id).unwrap();
    let restored_bytes = fs::read(ws_root.join("Auto")).unwrap();
    assert_eq!(restored_bytes, auto_v1);

    // 2. Conflict detection: external process altered Auto to third content
    fs::write(ws_root.join("Auto"), b"THIRD_PARTY_UNEXPECTED_BYTES").unwrap();
    let conflict_err =
        CompensationExecutor::reverse_compensate(&ws_root, &actions, &history, tx_id);
    assert!(matches!(
        conflict_err,
        Err(fefw_core::error::SaveError::Corrupted(_))
    ));
    assert_eq!(
        fs::read(ws_root.join("Auto")).unwrap(),
        b"THIRD_PARTY_UNEXPECTED_BYTES",
        "a compensation conflict must preserve external content"
    );
}

#[test]
fn test_t13_t15_crash_recovery_dual_authority() {
    let temp = tempdir().unwrap();
    let ws_root = temp.path().join("workspace");
    fs::create_dir_all(&ws_root).unwrap();

    let history_dir = temp.path().join("history");
    let journal_dir = temp.path().join("journal");
    let ws_id = WorkspaceId::new();
    let mut history = HistoryRepository::open(&history_dir, ws_id).unwrap();
    let policy = CoveragePolicy::managed_files_v2();

    let auto_v1 = b"AUTO_ORIGINAL";
    let auto_v1_hash = compute_hash(auto_v1);
    fs::write(ws_root.join("Auto"), auto_v1).unwrap();
    history.store_object(auto_v1).unwrap();

    let auto_v2 = b"AUTO_CRASHED_DRAFT";
    let auto_v2_hash = compute_hash(auto_v2);

    let tx_id = Uuid::new_v4();
    let freeze_token = dummy_freeze_token(
        SessionId::new(),
        FolderGeneration::initial(),
        [0u8; 32],
        policy.policy_hash(),
    );

    let plan = SavePlan::new(
        tx_id,
        ws_id,
        None,
        policy.policy_id.clone(),
        policy.policy_hash(),
        freeze_token,
        vec![PlanAction {
            path_key: PathKey::from_relative_path(Path::new("Auto")).unwrap(),
            kind: PlanActionKind::Replace {
                pre_sha256: auto_v1_hash,
                post_sha256: auto_v2_hash,
                byte_len: auto_v2.len() as u64,
            },
        }],
    );

    // Scenario A: Journal exists, Auto was modified on disk, but SQLite was NEVER committed
    let _journal = TransactionJournal::create(&journal_dir, &plan).unwrap();
    fs::write(ws_root.join("Auto"), auto_v2).unwrap();

    let outcomes_a = RecoveryScanner::recover_workspace(&ws_root, &journal_dir, &history).unwrap();
    assert_eq!(outcomes_a.len(), 1);
    assert_eq!(outcomes_a[0], RecoveryOutcome::Compensated { tx_id });

    // Auto must have been restored back to auto_v1
    assert_eq!(fs::read(ws_root.join("Auto")).unwrap(), auto_v1);
    // Journal must be removed
    assert!(!journal_dir.join(tx_id.to_string()).exists());

    // Scenario B: Version WAS committed in SQLite, but journal wasn't cleaned before crash
    let auto_file_v2 = make_captured_file("Auto", auto_v2);
    let v_rec = history
        .publish_version(
            tx_id,
            plan.plan_hash,
            VersionSourceKind::Save,
            &[auto_file_v2],
            &[],
            &policy,
            None,
        )
        .unwrap();

    let _journal_b = TransactionJournal::create(&journal_dir, &plan).unwrap();
    fs::write(ws_root.join("Auto"), auto_v2).unwrap();

    let outcomes_b = RecoveryScanner::recover_workspace(&ws_root, &journal_dir, &history).unwrap();
    assert_eq!(outcomes_b.len(), 1);
    assert_eq!(
        outcomes_b[0],
        RecoveryOutcome::AlreadyCommitted(v_rec.clone())
    );

    // Auto must NOT be reverted; it remains auto_v2
    assert_eq!(fs::read(ws_root.join("Auto")).unwrap(), auto_v2);
    assert!(!journal_dir.join(tx_id.to_string()).exists());
}

#[test]
fn test_t03_journal_truncated_tail_recovery() {
    let temp = tempdir().unwrap();
    let journal_dir = temp.path().join("journal");
    let ws_id = WorkspaceId::new();
    let policy = CoveragePolicy::managed_files_v2();

    let tx_id = Uuid::new_v4();
    let freeze_token = dummy_freeze_token(
        SessionId::new(),
        FolderGeneration::initial(),
        [0u8; 32],
        policy.policy_hash(),
    );

    let plan = SavePlan::new(
        tx_id,
        ws_id,
        None,
        policy.policy_id.clone(),
        policy.policy_hash(),
        freeze_token,
        vec![PlanAction {
            path_key: PathKey::from_relative_path(Path::new("Auto")).unwrap(),
            kind: PlanActionKind::Preserve { sha256: [1u8; 32] },
        }],
    );

    let mut journal = TransactionJournal::create(&journal_dir, &plan).unwrap();
    journal
        .append_event(
            TransactionPhase::Applying,
            Some(0),
            Some("Auto"),
            None,
            None,
        )
        .unwrap();

    let tx_dir = journal_dir.join(tx_id.to_string());
    let events_path = tx_dir.join("events");

    // 1. Simulate process kill mid-write of a subsequent event (truncated line)
    {
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&events_path)
            .unwrap();
        f.write_all(b"{\"seq\":3,\"timestamp\":123456,\"pha")
            .unwrap(); // Incomplete JSON!
    }

    // Opening journal must succeed by gracefully discarding the incomplete tail line
    let (reopened_plan, events) = TransactionJournal::open(&tx_dir).unwrap();
    assert_eq!(reopened_plan.plan_hash, plan.plan_hash);
    assert_eq!(events.len(), 2); // Initial Prepared + Applying event

    // 2. Intermediate corruption must trigger error
    {
        // Corrupt file by prepending garbled data
        fs::write(&events_path, b"CORRUPTED_EVENT_DATA\n").unwrap();
    }
    let err = TransactionJournal::open(&tx_dir);
    assert!(err.is_err());
}

#[test]
fn test_x06_x08_x13_managed_export() {
    let temp = tempdir().unwrap();
    let history_dir = temp.path().join("history");
    let export_dir = temp.path().join("exports");
    let ws_id = WorkspaceId::new();
    let mut history = HistoryRepository::open(&history_dir, ws_id).unwrap();
    let policy = CoveragePolicy::managed_files_v2();

    let auto_bytes = b"AUTO_EXPORT_CONTENT";
    let ch1_bytes = b"CHAPTER_1_EXPORT_CONTENT";

    let file_auto = make_captured_file("Auto", auto_bytes);
    let file_ch1 = make_captured_file("Chapter_1", ch1_bytes);

    let v1 = history
        .publish_initial_baseline(Uuid::new_v4(), &[file_auto, file_ch1], &[], &policy)
        .unwrap();

    // Export version
    let pkg =
        ExportCoordinator::export_version(&history, v1.version_id, &export_dir, "fortune-save")
            .unwrap();

    // Check package layout
    assert!(pkg.package_root.exists());
    assert!(pkg.files_dir.exists());
    assert!(pkg.manifest_path.exists());
    assert!(pkg.coverage_path.exists());
    assert!(pkg.export_path.exists());

    // Verify files in files/
    let exported_auto = fs::read(pkg.files_dir.join("Auto")).unwrap();
    assert_eq!(exported_auto, auto_bytes);

    let exported_ch1 = fs::read(pkg.files_dir.join("Chapter_1")).unwrap();
    assert_eq!(exported_ch1, ch1_bytes);

    // Invariant: Root Global must NOT exist in files/
    assert!(!pkg.files_dir.join("Global").exists());

    // Verify coverage.json explicit statement
    let cov_json = fs::read_to_string(&pkg.coverage_path).unwrap();
    assert!(cov_json.contains("未包含根目录 Global"));

    // Verify manifest.json
    let man_json = fs::read_to_string(&pkg.manifest_path).unwrap();
    assert!(man_json.contains("Auto"));
    assert!(man_json.contains("Chapter_1"));
}

#[test]
fn test_t12_h03_full_set_verification_rejects_unaccounted_or_omitted_files() {
    let temp = tempdir().unwrap();
    let ws_root = temp.path().join("workspace");
    fs::create_dir_all(&ws_root).unwrap();

    let auto_v1 = b"AUTO_INITIAL_CONTENT";
    let ch1_v1 = b"CHAPTER_1_CONTENT";
    fs::write(ws_root.join("Auto"), auto_v1).unwrap();
    fs::write(ws_root.join("Chapter_1"), ch1_v1).unwrap();

    let history_dir = temp.path().join("history");
    let journal_dir = temp.path().join("journal");
    let ws_id = WorkspaceId::new();
    let mut history = HistoryRepository::open(&history_dir, ws_id).unwrap();

    let policy = CoveragePolicy::managed_files_v2();
    let reader = WorkspaceReader::with_default_config();
    let initial_capture = reader
        .capture_workspace(&ws_root, ws_id, FolderGeneration::initial(), &policy)
        .unwrap();
    assert_eq!(initial_capture.files.len(), 2);

    history
        .publish_initial_baseline(
            Uuid::new_v4(),
            &initial_capture.files,
            &initial_capture.excluded,
            &policy,
        )
        .unwrap();

    // 1. Incomplete plan: Only plans Auto, omits Chapter_1
    let auto_v2 = b"AUTO_V2_DATA";
    let freeze_token = dummy_freeze_token(
        SessionId::new(),
        FolderGeneration::initial(),
        initial_capture.manifest_hash,
        policy.policy_hash(),
    );
    let incomplete_plan = SavePlan::new(
        Uuid::new_v4(),
        ws_id,
        None,
        policy.policy_id.clone(),
        policy.policy_hash(),
        freeze_token.clone(),
        vec![PlanAction {
            path_key: PathKey::from_relative_path(Path::new("Auto")).unwrap(),
            kind: PlanActionKind::Replace {
                pre_sha256: compute_hash(auto_v1),
                post_sha256: compute_hash(auto_v2),
                byte_len: auto_v2.len() as u64,
            },
        }],
    );

    let payload_files = vec![make_captured_file("Auto", auto_v2)];
    let err = TransactionCoordinator::execute_save(
        &ws_root,
        &incomplete_plan,
        &payload_files,
        &[],
        &policy,
        &mut history,
        &journal_dir,
    )
    .unwrap_err();

    // Must be rejected by full set verification
    let err_msg = err.to_string();
    assert!(
        err_msg.contains("Managed file count") || err_msg.contains("not accounted for in plan"),
        "Unexpected error message: {err_msg}"
    );

    // Auto must have been compensated and restored to original v1 content!
    assert_eq!(fs::read(ws_root.join("Auto")).unwrap(), auto_v1);
    assert_eq!(fs::read(ws_root.join("Chapter_1")).unwrap(), ch1_v1);

    // 2. Extra unexpected file in workspace not in plan actions
    fs::write(ws_root.join("Chapter_Unexpected"), b"UNEXPECTED").unwrap();
    let full_two_file_plan = SavePlan::new(
        Uuid::new_v4(),
        ws_id,
        None,
        policy.policy_id.clone(),
        policy.policy_hash(),
        freeze_token,
        vec![
            PlanAction {
                path_key: PathKey::from_relative_path(Path::new("Auto")).unwrap(),
                kind: PlanActionKind::Replace {
                    pre_sha256: compute_hash(auto_v1),
                    post_sha256: compute_hash(auto_v2),
                    byte_len: auto_v2.len() as u64,
                },
            },
            PlanAction {
                path_key: PathKey::from_relative_path(Path::new("Chapter_1")).unwrap(),
                kind: PlanActionKind::Preserve {
                    sha256: compute_hash(ch1_v1),
                },
            },
        ],
    );
    let payload_files_2 = vec![
        make_captured_file("Auto", auto_v2),
        make_captured_file("Chapter_1", ch1_v1),
    ];

    let err2 = TransactionCoordinator::execute_save(
        &ws_root,
        &full_two_file_plan,
        &payload_files_2,
        &[],
        &policy,
        &mut history,
        &journal_dir,
    )
    .unwrap_err();

    let err2_msg = err2.to_string();
    assert!(
        err2_msg.contains("Managed file count") || err2_msg.contains("not accounted for in plan"),
        "Unexpected error message: {err2_msg}"
    );
    // Original Auto still safely restored
    assert_eq!(fs::read(ws_root.join("Auto")).unwrap(), auto_v1);
}
