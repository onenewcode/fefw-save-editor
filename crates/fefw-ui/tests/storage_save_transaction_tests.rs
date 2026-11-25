//! Save and restore persistence: atomic writes, backups, pre-image checks, and crash recovery.

use std::fs;
use std::path::Path;

use fefw_core::domain::{FileId, PathKey, WorkspaceId};
use fefw_core::infra::hash::content_sha256;
use fefw_ui::application::storage::history::HistoryRepository;
use fefw_ui::application::storage::persist::{self, PlanAction, PlanActionKind, SavePlan};
use fefw_ui::application::storage::workspace_reader::{CapturedFile, FileCapability};
use tempfile::tempdir;

fn captured(name: &str, bytes: &[u8]) -> CapturedFile {
    let path_key = PathKey::from_relative_path(Path::new(name)).unwrap();
    CapturedFile {
        file_id: FileId(1),
        path_key: path_key.clone(),
        display_path: path_key.display_path(),
        byte_len: bytes.len() as u64,
        content_sha256: content_sha256(bytes),
        bytes: bytes.to_vec(),
        capability: FileCapability::ReadOnlyRaw,
    }
}

#[test]
fn save_replaces_files_keeps_a_backup_and_publishes_a_version() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("workspace");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("Auto"), b"AUTO_V1").unwrap();
    fs::write(root.join("Chapter_1"), b"CHAPTER_1").unwrap();
    fs::write(root.join("Global"), b"GLOBAL").unwrap();

    let workspace = WorkspaceId::new();
    let mut history = HistoryRepository::open(temp.path().join("history"), workspace).unwrap();
    let auto_v1 = captured("Auto", b"AUTO_V1");
    let chapter = captured("Chapter_1", b"CHAPTER_1");
    history
        .publish_initial_baseline(&[auto_v1.clone(), chapter.clone()])
        .unwrap();

    let auto_v2 = captured("Auto", b"AUTO_V2");
    let plan = SavePlan::new(
        workspace,
        vec![
            PlanAction {
                path_key: auto_v2.path_key.clone(),
                kind: PlanActionKind::Replace {
                    pre_sha256: auto_v1.content_sha256,
                    post_sha256: auto_v2.content_sha256,
                    byte_len: auto_v2.byte_len,
                },
            },
            PlanAction {
                path_key: chapter.path_key.clone(),
                kind: PlanActionKind::Preserve {
                    sha256: chapter.content_sha256,
                },
            },
        ],
    );

    let record = persist::execute_save(
        &root,
        &plan,
        &[auto_v2.clone(), chapter.clone()],
        &mut history,
    )
    .unwrap();

    assert_eq!(record.display_number, 2);
    assert_eq!(fs::read(root.join("Auto")).unwrap(), b"AUTO_V2");
    assert_eq!(fs::read(root.join("Chapter_1")).unwrap(), b"CHAPTER_1");
    assert_eq!(fs::read(root.join("Global")).unwrap(), b"GLOBAL");
    assert_eq!(
        fs::read(root.join("Auto.bak")).unwrap(),
        b"AUTO_V1",
        "the pre-image is kept once as a sibling backup"
    );
    assert!(!temp.path().join("history").join("pending.json").exists());
    assert_eq!(history.list_versions().unwrap().len(), 2);
}

#[test]
fn a_changed_pre_image_aborts_without_touching_the_workspace() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("workspace");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("Auto"), b"EXTERNALLY_CHANGED").unwrap();

    let workspace = WorkspaceId::new();
    let mut history = HistoryRepository::open(temp.path().join("history"), workspace).unwrap();
    let auto_v1 = captured("Auto", b"AUTO_V1");
    history
        .publish_initial_baseline(std::slice::from_ref(&auto_v1))
        .unwrap();

    let auto_v2 = captured("Auto", b"AUTO_V2");
    let plan = SavePlan::new(
        workspace,
        vec![PlanAction {
            path_key: auto_v2.path_key.clone(),
            kind: PlanActionKind::Replace {
                pre_sha256: auto_v1.content_sha256,
                post_sha256: auto_v2.content_sha256,
                byte_len: auto_v2.byte_len,
            },
        }],
    );

    let error = persist::execute_save(&root, &plan, &[auto_v2], &mut history).unwrap_err();
    assert!(error.to_string().contains("changed on disk"));
    assert_eq!(fs::read(root.join("Auto")).unwrap(), b"EXTERNALLY_CHANGED");
    assert!(!temp.path().join("history").join("pending.json").exists());
    assert_eq!(history.list_versions().unwrap().len(), 1);
}

#[test]
fn an_interrupted_save_is_rolled_back_from_the_marker() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("workspace");
    let history_dir = temp.path().join("history");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(history_dir.join("pending").join("7")).unwrap();
    fs::write(root.join("Auto"), b"TORN_WRITE").unwrap();

    let rollback = history_dir.join("pending").join("7").join("0.bak");
    fs::write(&rollback, b"AUTO_PRE_IMAGE").unwrap();
    let marker = serde_json::json!({
        "tx_id": 7,
        "workspace_root": root.to_string_lossy(),
        "entries": [{
            "path": "Auto",
            "tmp": root.join(".Auto.7.tmp").to_string_lossy(),
            "rollback": rollback.to_string_lossy(),
            "kind": "Replace",
        }],
    });
    fs::write(
        history_dir.join("pending.json"),
        serde_json::to_vec(&marker).unwrap(),
    )
    .unwrap();

    let history = HistoryRepository::open(&history_dir, WorkspaceId::new()).unwrap();
    persist::recover_pending(&root, &history).unwrap();

    assert_eq!(fs::read(root.join("Auto")).unwrap(), b"AUTO_PRE_IMAGE");
    assert!(!history_dir.join("pending.json").exists());
    assert!(!history_dir.join("pending").exists());
}

#[test]
fn restore_writes_target_bytes_and_removes_extra_files() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("workspace");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("Auto"), b"AUTO_EDITED").unwrap();
    fs::write(root.join("Chapter_1"), b"CHAPTER_1").unwrap();
    fs::write(root.join("Extra"), b"EXTRA_FILE").unwrap();

    let workspace = WorkspaceId::new();
    let mut history = HistoryRepository::open(temp.path().join("history"), workspace).unwrap();
    let target_auto = captured("Auto", b"AUTO_BASELINE");
    let chapter = captured("Chapter_1", b"CHAPTER_1");
    let target = history
        .publish_initial_baseline(&[target_auto.clone(), chapter.clone()])
        .unwrap();

    let plan = SavePlan::new(
        workspace,
        vec![
            PlanAction {
                path_key: target_auto.path_key.clone(),
                kind: PlanActionKind::Replace {
                    pre_sha256: content_sha256(b"AUTO_EDITED"),
                    post_sha256: target_auto.content_sha256,
                    byte_len: target_auto.byte_len,
                },
            },
            PlanAction {
                path_key: chapter.path_key.clone(),
                kind: PlanActionKind::Preserve {
                    sha256: chapter.content_sha256,
                },
            },
            PlanAction {
                path_key: PathKey::from_relative_path(Path::new("Extra")).unwrap(),
                kind: PlanActionKind::Remove {
                    pre_sha256: content_sha256(b"EXTRA_FILE"),
                },
            },
        ],
    );

    let record = persist::execute_restore(
        &root,
        &plan,
        &[target_auto, chapter],
        target.version_id,
        &mut history,
    )
    .unwrap();

    assert_eq!(
        record.source_kind,
        fefw_ui::application::storage::history::version::VersionSourceKind::Restore
    );
    assert_eq!(fs::read(root.join("Auto")).unwrap(), b"AUTO_BASELINE");
    assert_eq!(fs::read(root.join("Chapter_1")).unwrap(), b"CHAPTER_1");
    assert!(!root.join("Extra").exists());
}

fn captured_with(
    name: &str,
    declared_hash: [u8; 32],
    declared_len: u64,
    bytes: &[u8],
) -> CapturedFile {
    let path_key = PathKey::from_relative_path(Path::new(name)).unwrap();
    CapturedFile {
        file_id: FileId(1),
        path_key: path_key.clone(),
        display_path: path_key.display_path(),
        byte_len: declared_len,
        content_sha256: declared_hash,
        bytes: bytes.to_vec(),
        capability: FileCapability::ReadOnlyRaw,
    }
}

/// Sets up a workspace with a single `Auto` at AUTO_V1 and an initial baseline version.
fn baseline_auto(
    baseline: &[u8],
) -> (
    tempfile::TempDir,
    std::path::PathBuf,
    HistoryRepository,
    CapturedFile,
) {
    let temp = tempdir().unwrap();
    let root = temp.path().join("workspace");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("Auto"), baseline).unwrap();
    let workspace = WorkspaceId::new();
    let mut history = HistoryRepository::open(temp.path().join("history"), workspace).unwrap();
    let auto = captured("Auto", baseline);
    history
        .publish_initial_baseline(std::slice::from_ref(&auto))
        .unwrap();
    (temp, root, history, auto)
}

fn replace_plan(workspace: WorkspaceId, auto: &CapturedFile, post: [u8; 32], len: u64) -> SavePlan {
    SavePlan::new(
        workspace,
        vec![PlanAction {
            path_key: auto.path_key.clone(),
            kind: PlanActionKind::Replace {
                pre_sha256: auto.content_sha256,
                post_sha256: post,
                byte_len: len,
            },
        }],
    )
}

#[test]
fn caller_digest_paired_with_other_bytes_is_rejected_before_writing() {
    let (temp, root, mut history, auto_v1) = baseline_auto(b"AUTO_V1");
    let workspace = history.workspace_id();
    let declared = content_sha256(b"AUTO_V2");
    // Declares AUTO_V2's digest but carries different bytes.
    let bad = captured_with("Auto", declared, 7, b"AUTO_V9");
    let plan = replace_plan(workspace, &auto_v1, declared, 7);

    let error =
        persist::execute_save(&root, &plan, std::slice::from_ref(&bad), &mut history).unwrap_err();
    assert!(
        error.to_string().contains("does not match its bytes"),
        "{error}"
    );
    assert_eq!(fs::read(root.join("Auto")).unwrap(), b"AUTO_V1");
    assert_eq!(history.list_versions().unwrap().len(), 1);
    assert!(!temp.path().join("history").join("pending.json").exists());
}

#[test]
fn caller_byte_len_mismatch_is_rejected() {
    let (_temp, root, mut history, auto_v1) = baseline_auto(b"AUTO_V1");
    let workspace = history.workspace_id();
    let declared = content_sha256(b"AUTO_V2");
    let bad = captured_with("Auto", declared, 999, b"AUTO_V2");
    let plan = replace_plan(workspace, &auto_v1, declared, 999);

    let error =
        persist::execute_save(&root, &plan, std::slice::from_ref(&bad), &mut history).unwrap_err();
    assert!(error.to_string().contains("length for"), "{error}");
    assert_eq!(fs::read(root.join("Auto")).unwrap(), b"AUTO_V1");
}

#[test]
fn duplicate_payload_keys_are_rejected() {
    let (_temp, root, mut history, auto_v1) = baseline_auto(b"AUTO_V1");
    let workspace = history.workspace_id();
    let a = captured("Auto", b"AUTO_V2");
    let b = captured("Auto", b"AUTO_V2");
    let plan = replace_plan(workspace, &auto_v1, a.content_sha256, 7);

    let error = persist::execute_save(&root, &plan, &[a, b], &mut history).unwrap_err();
    assert!(
        error.to_string().contains("duplicate payload entry"),
        "{error}"
    );
    assert_eq!(fs::read(root.join("Auto")).unwrap(), b"AUTO_V1");
}

#[test]
fn missing_and_extra_payload_entries_are_rejected() {
    let (_temp, root, mut history, auto_v1) = baseline_auto(b"AUTO_V1");
    let workspace = history.workspace_id();

    // Missing: plan wants a replace but no payload was supplied.
    let plan = replace_plan(workspace, &auto_v1, content_sha256(b"AUTO_V2"), 7);
    let error = persist::execute_save(&root, &plan, &[], &mut history).unwrap_err();
    assert!(error.to_string().contains("payload missing"), "{error}");

    // Extra: payload has a file the plan never mentions.
    let only_header = PathKey::from_relative_path(Path::new("Header")).unwrap();
    let extra = captured("Header", b"HEADER");
    let plan = SavePlan::new(workspace, vec![]);
    let error = persist::execute_save(&root, &plan, std::slice::from_ref(&extra), &mut history)
        .unwrap_err();
    assert!(error.to_string().contains("has no plan action"), "{error}");
    let _ = only_header;
}

#[test]
fn corrupted_preserved_payload_is_rejected() {
    let (_temp, root, mut history, auto_v1) = baseline_auto(b"AUTO_V1");
    let workspace = history.workspace_id();
    let plan = SavePlan::new(
        workspace,
        vec![PlanAction {
            path_key: auto_v1.path_key.clone(),
            kind: PlanActionKind::Preserve {
                sha256: auto_v1.content_sha256,
            },
        }],
    );
    // Payload for the preserved file carries different bytes than the on-disk file.
    let stale = captured("Auto", b"STALE_BYTES");
    let error = persist::execute_save(&root, &plan, std::slice::from_ref(&stale), &mut history)
        .unwrap_err();
    assert!(error.to_string().contains("preserved file"), "{error}");
    assert_eq!(fs::read(root.join("Auto")).unwrap(), b"AUTO_V1");
}

#[test]
fn plan_workspace_id_mismatch_is_rejected() {
    let (_temp, root, mut history, auto_v1) = baseline_auto(b"AUTO_V1");
    let other_workspace = WorkspaceId::new();
    let good = captured("Auto", b"AUTO_V2");
    let plan = replace_plan(other_workspace, &auto_v1, good.content_sha256, 7);

    let error =
        persist::execute_save(&root, &plan, std::slice::from_ref(&good), &mut history).unwrap_err();
    assert!(error.to_string().contains("workspace id"), "{error}");
    assert_eq!(fs::read(root.join("Auto")).unwrap(), b"AUTO_V1");
}

#[test]
fn published_version_digest_matches_stored_bytes() {
    let (_temp, root, mut history, auto_v1) = baseline_auto(b"AUTO_V1");
    let workspace = history.workspace_id();
    let auto_v2 = captured("Auto", b"AUTO_V2");
    let plan = replace_plan(
        workspace,
        &auto_v1,
        auto_v2.content_sha256,
        auto_v2.byte_len,
    );

    let record =
        persist::execute_save(&root, &plan, std::slice::from_ref(&auto_v2), &mut history).unwrap();
    let entry = record.file(&auto_v2.path_key).expect("version entry");
    assert_eq!(entry.content_sha256, content_sha256(b"AUTO_V2"));
    assert_eq!(entry.byte_len, 7);
    assert_eq!(
        history.read_file_bytes(&entry.content_sha256).unwrap(),
        b"AUTO_V2"
    );
}

#[test]
fn a_committed_transaction_is_not_rolled_back_on_recovery() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("workspace");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("Auto"), b"AUTO_V2").unwrap();
    let workspace = WorkspaceId::new();
    let mut history = HistoryRepository::open(temp.path().join("history"), workspace).unwrap();
    let v2 = captured("Auto", b"AUTO_V2");
    history
        .publish_version(
            fefw_ui::application::storage::history::version::VersionSourceKind::Save,
            std::slice::from_ref(&v2),
            None,
            Some(7),
        )
        .unwrap();

    // Simulate a crash after the redb commit but before the marker was removed.
    let history_dir = history.history_dir().to_path_buf();
    fs::create_dir_all(history_dir.join("pending").join("7")).unwrap();
    let rollback = history_dir.join("pending").join("7").join("0.bak");
    fs::write(&rollback, b"AUTO_V1").unwrap();
    let marker = serde_json::json!({
        "tx_id": 7,
        "workspace_root": root.to_string_lossy(),
        "entries": [{
            "path": "Auto",
            "tmp": root.join(".Auto.7.tmp").to_string_lossy(),
            "rollback": rollback.to_string_lossy(),
            "kind": "Replace",
        }],
    });
    fs::write(
        history_dir.join("pending.json"),
        serde_json::to_vec(&marker).unwrap(),
    )
    .unwrap();

    persist::recover_pending(&root, &history).unwrap();

    assert_eq!(
        fs::read(root.join("Auto")).unwrap(),
        b"AUTO_V2",
        "committed bytes must survive recovery"
    );
    assert!(!history_dir.join("pending.json").exists());
    assert!(!history_dir.join("pending").exists());
    assert_eq!(history.list_versions().unwrap().len(), 1);
}

#[test]
fn a_marker_for_another_workspace_is_rejected_without_touching_files() {
    let temp = tempdir().unwrap();
    let root = temp.path().join("workspace");
    let other = temp.path().join("other");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&other).unwrap();
    fs::write(root.join("Auto"), b"AUTO_CURRENT").unwrap();
    let workspace = WorkspaceId::new();
    let history = HistoryRepository::open(temp.path().join("history"), workspace).unwrap();
    let history_dir = history.history_dir().to_path_buf();
    let rollback = history_dir.join("pending").join("9").join("0.bak");
    fs::create_dir_all(rollback.parent().unwrap()).unwrap();
    fs::write(&rollback, b"AUTO_OTHER").unwrap();
    let marker = serde_json::json!({
        "tx_id": 9,
        "workspace_root": other.to_string_lossy(),
        "entries": [{
            "path": "Auto",
            "tmp": other.join(".Auto.9.tmp").to_string_lossy(),
            "rollback": rollback.to_string_lossy(),
            "kind": "Replace",
        }],
    });
    fs::write(
        history_dir.join("pending.json"),
        serde_json::to_vec(&marker).unwrap(),
    )
    .unwrap();

    let error = persist::recover_pending(&root, &history).unwrap_err();
    assert!(
        error.to_string().contains("belongs to workspace"),
        "{error}"
    );
    assert_eq!(fs::read(root.join("Auto")).unwrap(), b"AUTO_CURRENT");
    assert!(history_dir.join("pending.json").exists());
}
