//! WP10 real-save, read-only cross-feature contract.
//!
//! Set `FEFW_REAL_SAVE_DIR` to a disposable copy of a real save folder to run
//! this test. The files are only read; their SHA-256 digests are captured before
//! and after every load. No real save is committed or modified.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use fefw_assets::CatalogResolver;
use fefw_catalog_bridge::{
    ASSETS_RULE_SCHEMA_ID, ASSETS_RULE_SCHEMA_VERSION, CORE_RULE_SCHEMA_ID,
    CORE_RULE_SCHEMA_VERSION, CatalogRuleInput,
};
use fefw_core::app::workspace::editor_actions::{EditorError, EditorIntent, WorkspaceActionError};
use fefw_core::app::workspace::operations::{WorkspaceApplication, WorkspaceOperationState};
use fefw_core::app::workspace::read_model::{ConvoyView, FileSnapshot};
use fefw_core::app::workspace::{
    CoveragePolicy, FileId, FolderGeneration, NumericField, SessionId, WorkspaceId,
    WorkspaceSession,
};
use fefw_core::domain::convoy_topology::ConvoyLayoutState;
use fefw_core::domain::{CONVOY_CAPACITY, SaveFile};
use fefw_core::error::SaveError;
use fefw_core::infra::hash::content_sha256;
use fefw_core::infra::workspace_reader::{FileCapability, WorkspaceReader};

const CATALOG_LANGUAGE: &str = "en";
const EXPECTED_UNITS: usize = 21;
const EXPECTED_REGULAR_SLOTS: u16 = 999;
const EXPECTED_FIXED_STACK_SLOTS: u16 = 330;
const EXPECTED_OBSERVED_SLOTS: u16 = 1329;

type TestResult<T> = Result<T, String>;

fn real_save_dir() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("FEFW_REAL_SAVE_DIR")?);
    path.is_dir().then_some(path)
}

fn sha256(path: &Path) -> TestResult<[u8; 32]> {
    let bytes = fs::read(path).map_err(|error| format!("read {}: {error}", path.display()))?;
    Ok(content_sha256(&bytes))
}

fn snapshot_hashes(root: &Path) -> TestResult<BTreeMap<String, [u8; 32]>> {
    let entries = fs::read_dir(root).map_err(|error| format!("read dir: {error}"))?;
    let mut hashes = BTreeMap::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("read dir entry: {error}"))?;
        if !entry
            .file_type()
            .map_err(|error| format!("file type: {error}"))?
            .is_file()
        {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        hashes.insert(name, sha256(&entry.path())?);
    }
    Ok(hashes)
}

fn assert_unchanged(before: &BTreeMap<String, [u8; 32]>, after: &BTreeMap<String, [u8; 32]>) {
    assert_eq!(
        before, after,
        "real save copy changed during read-only contract"
    );
}

fn session_from(root: &Path) -> TestResult<WorkspaceSession> {
    let captured = WorkspaceReader::with_default_config()
        .capture_workspace(
            root,
            WorkspaceId::from_folder_path(root),
            FolderGeneration::initial(),
            &CoveragePolicy::managed_files_v2(),
        )
        .map_err(|error| format!("capture real workspace: {error}"))?;
    assert!(
        captured
            .files
            .iter()
            .any(|file| file.path_key.as_str() == "Global"
                && file.capability == FileCapability::Excluded)
            || captured
                .excluded
                .iter()
                .any(|entry| entry.path_key.as_str() == "Global"),
        "root Global must be metadata-only and excluded from managed files"
    );
    WorkspaceSession::from_captured(captured, SessionId::new())
        .map_err(|error| format!("open real workspace: {error}"))
}

fn file_id(session: &WorkspaceSession, name: &str) -> TestResult<FileId> {
    session
        .documents
        .iter()
        .find(|document| document.entry.display_path == name)
        .map(|document| document.entry.file_id)
        .ok_or_else(|| format!("missing real slot {name}"))
}

fn setup(root: &Path) -> TestResult<(WorkspaceApplication, FileId)> {
    let session = session_from(root)?;
    let auto = file_id(&session, "Auto")?;
    let chapter = file_id(&session, "Chapter_Led_1_6")?;
    assert_ne!(
        auto, chapter,
        "Auto and Chapter_Led_1_6 need stable file identities"
    );

    let mut catalog = CatalogResolver::new();
    catalog
        .load_active_language(CATALOG_LANGUAGE)
        .map_err(|error| format!("load catalog: {error}"))?;
    let save = SaveFile::from_file(root.join("Chapter_Led_1_6"))
        .map_err(|error| format!("load real save: {error}"))?;
    let convoy = save
        .convoy()
        .map_err(|error| format!("parse real convoy: {error}"))?
        .ok_or_else(|| "real save has no Transporter convoy".to_owned())?;
    assert_eq!(convoy.slots.len(), usize::from(EXPECTED_OBSERVED_SLOTS));

    let mut item_hashes = std::collections::BTreeSet::new();
    for slot in &convoy.slots {
        if let Some(item) = &slot.item {
            item_hashes.insert(item.id);
        }
    }
    for index in 0..save.unit_count() {
        let unit = save
            .unit_at(index)
            .map_err(|error| format!("parse real unit {index}: {error}"))?;
        item_hashes.extend(unit.items.iter().map(|item| item.id));
    }

    let capabilities = catalog.catalog_capabilities();
    let items = item_hashes
        .into_iter()
        .map(|item_hash| {
            capabilities.item(item_hash).cloned().unwrap_or_else(|| {
                fefw_assets::catalog::CatalogItemCapability::display_only(
                    item_hash,
                    fefw_assets::ItemKind::Other,
                )
            })
        })
        .collect();
    let topology = fefw_catalog_bridge::convert(CatalogRuleInput {
        schema_id: ASSETS_RULE_SCHEMA_ID.to_owned(),
        schema_version: ASSETS_RULE_SCHEMA_VERSION,
        core_schema_id: CORE_RULE_SCHEMA_ID.to_owned(),
        core_schema_version: CORE_RULE_SCHEMA_VERSION,
        build: "wp10-real-save".to_owned(),
        save_version: None,
        format_family: fefw_core::domain::FormatFamily::Transporter999Plus330,
        codec_version: 1,
        scope: fefw_core::domain::ScopeId::main_transporter(),
        observed_slot_count: Some(EXPECTED_OBSERVED_SLOTS),
        assets_fingerprint: capabilities.fingerprint(),
        expected_core_fingerprint: None,
        evidence: capabilities.evidence(),
        items,
    })
    .map_err(|error| format!("convert real catalog topology: {error}"))?
    .topology;

    let app = WorkspaceApplication::from_session(session).with_topology(topology);
    Ok((app, chapter))
}

fn assert_real_slots(app: &WorkspaceApplication, file_id: FileId) -> TestResult<FileSnapshot> {
    let snapshot = app.snapshot();
    assert_eq!(
        snapshot.files.len(),
        10,
        "Global must not be a managed save slot"
    );
    assert!(
        snapshot.pending_changes.is_empty(),
        "read-only load must not create pending changes"
    );
    assert!(matches!(
        app.operation_state(),
        WorkspaceOperationState::Idle
    ));

    let file = app
        .file_snapshot(file_id)
        .map_err(|error| format!("real file snapshot: {error}"))?;
    assert_eq!(file.records.len(), EXPECTED_UNITS);

    let convoy: &ConvoyView = file
        .convoy
        .as_ref()
        .ok_or_else(|| "real save has no convoy projection".to_owned())?;
    let topology = convoy
        .topology
        .as_ref()
        .ok_or_else(|| "real save has no converted topology".to_owned())?;
    assert_eq!(topology.regular_slots(), EXPECTED_REGULAR_SLOTS);
    assert_eq!(topology.stack_slots(), EXPECTED_FIXED_STACK_SLOTS);
    assert_eq!(convoy.observed_slot_count, Some(EXPECTED_OBSERVED_SLOTS));
    assert_eq!(convoy.slots.len(), CONVOY_CAPACITY);
    assert_eq!(convoy.regular_range, (0, 998));
    assert_eq!(convoy.stack_range, (999, 1328));
    assert!(matches!(
        convoy.layout,
        ConvoyLayoutState::Initialized {
            observed_slots: EXPECTED_OBSERVED_SLOTS
        }
    ));
    assert!(!file.write_capability.allows_write());
    assert!(!convoy.write_capability.allows_write());
    Ok(file)
}

fn assert_writer_unreachable(
    app: &mut WorkspaceApplication,
    file: &FileSnapshot,
    expected_binding: fefw_core::app::workspace::editing::DocumentBinding,
) {
    let numeric = app
        .numeric_target(file.file_id, None, NumericField::Gold)
        .expect("real gold value remains readable");
    let numeric_error = app
        .submit_intent(EditorIntent::numeric(numeric, 0))
        .expect_err("no numeric writer is admitted for a real save");
    assert!(matches!(
        numeric_error,
        WorkspaceActionError::Editor(EditorError::CapabilityDenied { .. })
    ));
    assert_eq!(file.economy.as_ref().expect("economy").gold, 936_254);

    let target = file.convoy.as_ref().expect("convoy").slots[0]
        .existing_target
        .clone()
        .expect("existing real convoy target");
    assert_eq!(target.binding(), expected_binding);
    let inventory_error = app
        .submit_intent(EditorIntent::replace_inventory(target, 0x5003, 1))
        .expect_err("no convoy writer is admitted for a real save");
    assert!(matches!(
        inventory_error,
        WorkspaceActionError::Editor(EditorError::CapabilityDenied { .. })
    ));

    let before = app.binding();
    app.submit_intent(EditorIntent::numeric(
        app.numeric_target(file.file_id, None, NumericField::Gold)
            .expect("gold target"),
        1,
    ))
    .expect_err("writer gate stays closed");
    assert_eq!(
        app.binding(),
        before,
        "rejected intent must not mutate the session"
    );
    assert!(matches!(
        app.operation_state(),
        WorkspaceOperationState::Idle
    ));
}

#[test]
fn real_save_read_only_topology_and_writer_gate() -> TestResult<()> {
    let Some(root) = real_save_dir() else {
        eprintln!("skipping WP10 real-save contract: set FEFW_REAL_SAVE_DIR");
        return Ok(());
    };

    let before = snapshot_hashes(&root)?;
    let global = root.join("Global");
    let global_bytes = fs::read(&global).map_err(|error| error.to_string())?;
    assert_eq!(
        global_bytes.len(),
        64,
        "Global is 64-byte metadata, not a save"
    );
    assert!(matches!(
        SaveFile::from_bytes(global_bytes, None),
        Err(SaveError::PayloadTooShort(64, 292))
    ));

    let (mut app, chapter_id) = setup(&root)?;
    let file = assert_real_slots(&app, chapter_id)?;
    let expected_binding = file.records[0]
        .carried_items
        .first()
        .map(|item| item.target.binding())
        .unwrap_or_else(|| {
            app.numeric_target(file.file_id, None, NumericField::Gold)
                .expect("binding")
                .binding()
        });
    assert_writer_unreachable(&mut app, &file, expected_binding);

    let after = snapshot_hashes(&root)?;
    assert_unchanged(&before, &after);
    Ok(())
}
