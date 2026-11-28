use std::fs::{self, File};
use std::io::Write;
use tempfile::tempdir;

use fefw_core::domain::{CoveragePolicy, FolderGeneration, PathKey, WorkspaceId};
use fefw_ui::application::storage::workspace_reader::{WorkspaceReader, WorkspaceReaderConfig};
use sha2::{Digest, Sha256};

#[test]
fn capture_and_streaming_reverification_keep_all_bytes_across_chunk_boundaries() {
    let directory = tempdir().expect("temporary workspace");
    let bytes: Vec<_> = (0..65_551).map(|index| (index % 251) as u8).collect();
    fs::write(directory.path().join("raw"), &bytes).expect("raw managed file");
    let expected_hash: [u8; 32] = Sha256::digest(&bytes).into();
    for chunk_size in [0, 7, 64 * 1024] {
        let reader = WorkspaceReader::new(WorkspaceReaderConfig {
            max_retries: 0,
            chunk_size,
        });
        let capture = reader
            .capture_workspace(
                directory.path(),
                WorkspaceId::new(),
                FolderGeneration::initial(),
                &CoveragePolicy::managed_files_v2(),
            )
            .expect("stable capture");
        assert_eq!(capture.files.len(), 1);
        let file = &capture.files[0];
        assert_eq!(file.bytes, bytes);
        assert_eq!(file.byte_len, bytes.len() as u64);
        assert_eq!(file.content_sha256, expected_hash);
    }
}

#[test]
fn test_r01_root_global_strict_exclusion_zero_content_read() {
    let temp = tempdir().unwrap();
    let root = temp.path();

    // Create root Global with specific content
    let global_path = root.join("Global");
    {
        let mut f = File::create(&global_path).unwrap();
        f.write_all(b"CONFIDENTIAL_GLOBAL_DATA").unwrap();
    }

    // Create a regular save file
    let auto_path = root.join("Auto");
    {
        let mut f = File::create(&auto_path).unwrap();
        f.write_all(b"FEFW_AUTO_CONTENT").unwrap();
    }

    let policy = CoveragePolicy::managed_files_v2();
    let reader = WorkspaceReader::with_default_config();
    let workspace = reader
        .capture_workspace(
            root,
            WorkspaceId::new(),
            FolderGeneration::initial(),
            &policy,
        )
        .unwrap();

    // Verify root Global was excluded
    assert_eq!(workspace.excluded.len(), 1);
    assert_eq!(workspace.excluded[0].display_path, "Global");
    assert_eq!(workspace.excluded[0].byte_len, Some(24));

    // Verify no captured file is named "Global"
    for file in &workspace.files {
        assert_ne!(file.display_path, "Global");
    }

    // Only "Auto" is captured
    assert_eq!(workspace.files.len(), 1);
    assert_eq!(workspace.files[0].display_path, "Auto");
}

#[test]
fn test_r01_root_global_directory_exclusion_no_subtree_traversal() {
    let temp = tempdir().unwrap();
    let root = temp.path();

    // Root Global as a directory containing files
    let global_dir = root.join("Global");
    fs::create_dir(&global_dir).unwrap();
    let child_in_global = global_dir.join("inner.bin");
    {
        let mut f = File::create(&child_in_global).unwrap();
        f.write_all(b"INSIDE_GLOBAL_DIR").unwrap();
    }

    // Regular file
    let chapter = root.join("Chapter_1");
    {
        let mut f = File::create(&chapter).unwrap();
        f.write_all(b"CHAPTER_BYTES").unwrap();
    }

    let policy = CoveragePolicy::managed_files_v2();
    let reader = WorkspaceReader::with_default_config();
    let workspace = reader
        .capture_workspace(
            root,
            WorkspaceId::new(),
            FolderGeneration::initial(),
            &policy,
        )
        .unwrap();

    assert_eq!(workspace.excluded.len(), 1);
    assert_eq!(workspace.excluded[0].display_path, "Global");
    assert_eq!(
        workspace.excluded[0].file_type.as_deref(),
        Some("directory")
    );

    // Child inside Global directory MUST NOT be enumerated or captured
    assert_eq!(workspace.files.len(), 1);
    assert_eq!(workspace.files[0].display_path, "Chapter_1");
}

#[test]
fn test_r02_non_root_global_variants_are_managed() {
    let temp = tempdir().unwrap();
    let root = temp.path();

    // 1. subdir/Global (managed)
    let sub = root.join("subdir");
    fs::create_dir(&sub).unwrap();
    let sub_global = sub.join("Global");
    {
        let mut f = File::create(&sub_global).unwrap();
        f.write_all(b"SUB_GLOBAL").unwrap();
    }

    // 2. global (lowercase, managed)
    let lower_global = root.join("global");
    {
        let mut f = File::create(&lower_global).unwrap();
        f.write_all(b"LOWER_GLOBAL").unwrap();
    }

    // 3. Global.bak (excluded backup)
    let bak_global = root.join("Global.bak");
    {
        let mut f = File::create(&bak_global).unwrap();
        f.write_all(b"BAK_GLOBAL").unwrap();
    }

    // Check if the underlying filesystem distinguishes case in this directory:
    let is_case_sensitive = {
        let probe_lower = root.join("_case_probe");
        let probe_upper = root.join("_CASE_PROBE");
        let _ = fs::write(&probe_lower, b"lower");
        let is_cs = match fs::write(&probe_upper, b"upper") {
            Ok(_) => fs::read(&probe_lower)
                .map(|c| c == b"lower")
                .unwrap_or(false),
            Err(_) => false,
        };
        let _ = fs::remove_file(&probe_lower);
        let _ = fs::remove_file(&probe_upper);
        is_cs
    };

    // 4. Exact root Global (excluded; on case-insensitive filesystems this would collide with lower_global)
    if is_case_sensitive {
        let root_global = root.join("Global");
        let mut f = File::create(&root_global).unwrap();
        f.write_all(b"ROOT_GLOBAL").unwrap();
    }

    let policy = CoveragePolicy::managed_files_v2();
    let reader = WorkspaceReader::with_default_config();
    let workspace = reader
        .capture_workspace(
            root,
            WorkspaceId::new(),
            FolderGeneration::initial(),
            &policy,
        )
        .unwrap();

    let excluded_paths: Vec<_> = workspace
        .excluded
        .iter()
        .map(|item| item.display_path.as_str())
        .collect();

    if is_case_sensitive {
        assert_eq!(workspace.excluded.len(), 2);
        assert!(excluded_paths.contains(&"Global"));
        assert!(excluded_paths.contains(&"Global.bak"));
    } else {
        assert_eq!(workspace.excluded.len(), 1);
        assert!(excluded_paths.contains(&"Global.bak"));
    }

    let paths: Vec<String> = workspace
        .files
        .iter()
        .map(|f| f.display_path.clone())
        .collect();
    assert!(paths.contains(&"subdir/Global".to_string()));
    assert!(paths.contains(&"global".to_string()));
    assert!(!paths.contains(&"Global.bak".to_string()));
    assert!(!paths.contains(&"Global".to_string()));
}

#[test]
fn test_r04_dynamic_file_types_included() {
    let temp = tempdir().unwrap();
    let root = temp.path();

    // Unknown format file
    let unknown = root.join("unknown.dat");
    {
        let mut f = File::create(&unknown).unwrap();
        f.write_all(b"UNKNOWN_BINARY_DATA").unwrap();
    }

    // Dot file
    let dot = root.join(".save_state");
    {
        let mut f = File::create(&dot).unwrap();
        f.write_all(b"DOT_STATE").unwrap();
    }

    // Temporary file
    let tmp = root.join("saving.tmp");
    {
        let mut f = File::create(&tmp).unwrap();
        f.write_all(b"TMP_DATA").unwrap();
    }

    let policy = CoveragePolicy::managed_files_v2();
    let reader = WorkspaceReader::with_default_config();
    let workspace = reader
        .capture_workspace(
            root,
            WorkspaceId::new(),
            FolderGeneration::initial(),
            &policy,
        )
        .unwrap();

    assert_eq!(workspace.files.len(), 3);
    let paths: Vec<String> = workspace
        .files
        .iter()
        .map(|f| f.display_path.clone())
        .collect();
    assert!(paths.contains(&"unknown.dat".to_string()));
    assert!(paths.contains(&".save_state".to_string()));
    assert!(paths.contains(&"saving.tmp".to_string()));
}

#[test]
fn test_r13_path_key_deterministic_sorting() {
    let pk_a = PathKey::from_relative_path(std::path::Path::new("Auto")).unwrap();
    let pk_b = PathKey::from_relative_path(std::path::Path::new("Chapter_1")).unwrap();
    let pk_c = PathKey::from_relative_path(std::path::Path::new("subdir/file.bin")).unwrap();

    let mut keys = vec![pk_c.clone(), pk_a.clone(), pk_b.clone()];
    keys.sort();

    assert_eq!(keys, vec![pk_a, pk_b, pk_c]);
}
