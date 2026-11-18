//! Save and restore persistence: atomic writes, backups, pre-image checks, and crash recovery.

use std::fs;
use std::path::Path;

use fefw_core::app::workspace::{FileId, PathKey, WorkspaceId};
use fefw_core::infra::hash::content_sha256;
use fefw_core::infra::history::HistoryRepository;
use fefw_core::infra::persist::{self, PlanAction, PlanActionKind, SavePlan};
use fefw_core::infra::workspace_reader::{CapturedFile, FileCapability};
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

    persist::recover_pending(&root, &history_dir).unwrap();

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
        fefw_core::infra::history::version::VersionSourceKind::Restore
    );
    assert_eq!(fs::read(root.join("Auto")).unwrap(), b"AUTO_BASELINE");
    assert_eq!(fs::read(root.join("Chapter_1")).unwrap(), b"CHAPTER_1");
    assert!(!root.join("Extra").exists());
}
