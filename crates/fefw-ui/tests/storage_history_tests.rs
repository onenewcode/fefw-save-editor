//! History repository behavior: publishing, listing, comparison, reading, and collection.

use std::path::Path;

use fefw_core::domain::{FileId, PathKey, WorkspaceId};
use fefw_core::infra::hash::content_sha256;
use fefw_ui::application::storage::history::HistoryRepository;
use fefw_ui::application::storage::history::version::{FileDiffStatus, VersionSourceKind};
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
fn publish_list_compare_and_read_round_trip() {
    let temp = tempdir().unwrap();
    let mut repo = HistoryRepository::open(temp.path(), WorkspaceId::new()).unwrap();

    let baseline = repo
        .publish_initial_baseline(&[captured("Auto", b"AUTO_V1")])
        .unwrap();
    assert_eq!(baseline.display_number, 1);
    assert_eq!(baseline.source_kind, VersionSourceKind::InitialBaseline);
    assert_eq!(baseline.previous_version_id, None);

    let auto_v2 = captured("Auto", b"AUTO_V2");
    let chapter = captured("Chapter_1", b"CHAPTER_1");
    let second = repo
        .publish_version(
            VersionSourceKind::Save,
            &[auto_v2.clone(), chapter.clone()],
            None,
            None,
        )
        .unwrap();
    assert_eq!(second.display_number, 2);
    assert_eq!(second.previous_version_id, Some(baseline.version_id));

    let versions = repo.list_versions().unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[0].version_id, second.version_id, "newest first");
    assert_eq!(versions[1].version_id, baseline.version_id);

    let loaded = repo.get_version(second.version_id).unwrap().unwrap();
    assert_eq!(loaded.files.len(), 2);
    assert_eq!(
        repo.read_file_bytes(&auto_v2.content_sha256).unwrap(),
        b"AUTO_V2"
    );

    let comparison = repo
        .compare_versions(baseline.version_id, second.version_id)
        .unwrap();
    let auto = comparison
        .entries
        .iter()
        .find(|entry| entry.path_key.as_str() == "Auto")
        .unwrap();
    assert_eq!(auto.status, FileDiffStatus::Modified);
    let chapter = comparison
        .entries
        .iter()
        .find(|entry| entry.path_key.as_str() == "Chapter_1")
        .unwrap();
    assert_eq!(chapter.status, FileDiffStatus::Added);
}

#[test]
fn deleting_a_version_collects_only_unreferenced_objects() {
    let temp = tempdir().unwrap();
    let mut repo = HistoryRepository::open(temp.path(), WorkspaceId::new()).unwrap();

    let baseline_file = captured("Auto", b"AUTO_BASELINE");
    repo.publish_initial_baseline(std::slice::from_ref(&baseline_file))
        .unwrap();
    let unique = captured("Auto", b"AUTO_UNIQUE_SECOND");
    let second = repo
        .publish_version(
            VersionSourceKind::Save,
            std::slice::from_ref(&unique),
            None,
            None,
        )
        .unwrap();

    let removed = repo.delete_versions(&[second.version_id]).unwrap();
    assert_eq!(removed, 1, "the unreferenced blob should be collected");
    assert_eq!(repo.list_versions().unwrap().len(), 1);
    assert!(
        repo.read_file_bytes(&unique.content_sha256).is_err(),
        "collected blob must no longer be readable"
    );
    assert_eq!(
        repo.read_file_bytes(&baseline_file.content_sha256).unwrap(),
        b"AUTO_BASELINE"
    );
}

#[test]
fn legacy_catalog_file_is_ignored_and_removed() {
    let temp = tempdir().unwrap();
    let legacy = temp.path().join("catalog.redb");
    std::fs::write(&legacy, b"not a redb database").unwrap();

    let repo = HistoryRepository::open(temp.path(), WorkspaceId::new()).unwrap();
    assert!(repo.list_versions().unwrap().is_empty());
    assert!(
        !legacy.exists(),
        "the previous engine's database is deleted"
    );
    assert!(temp.path().join("history.redb").is_file());
}

#[test]
fn reopening_a_history_keeps_its_versions() {
    let temp = tempdir().unwrap();
    let workspace = WorkspaceId::new();
    {
        let mut repo = HistoryRepository::open(temp.path(), workspace).unwrap();
        repo.publish_initial_baseline(&[captured("Auto", b"AUTO")])
            .unwrap();
    }
    let repo = HistoryRepository::open(temp.path(), workspace).unwrap();
    assert_eq!(repo.list_versions().unwrap().len(), 1);
}
