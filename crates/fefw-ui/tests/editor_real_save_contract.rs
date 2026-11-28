//! Opt-in real-save topology and capability contract.
//!
//! Set `FEFW_REAL_SAVE_DIR` to a disposable copy of a real save folder to run
//! this test. Edits affect only the in-memory session; file SHA-256 digests are
//! captured before and after the contract. No save is committed to disk.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use fefw_assets::CatalogResolver;
use fefw_core::domain::convoy_topology::{ConvoyLayoutState, EditAction};
use fefw_core::domain::{CONVOY_CAPACITY, SaveFile};
use fefw_core::error::SaveError;
use fefw_core::infra::hash::content_sha256;
use fefw_ui::application::storage::workspace_reader::{FileCapability, WorkspaceReader};
use fefw_ui::application::workspace::{
    CapabilityReason, EditorError, EditorIntent, WorkspaceActionError,
};
use fefw_ui::application::workspace::{
    ConvoyView, CoveragePolicy, FileId, FileSnapshot, FolderGeneration, NumericEditError,
    NumericField, SessionId, WorkspaceApplication, WorkspaceId,
};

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

fn session_from(root: &Path) -> TestResult<WorkspaceApplication> {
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
    WorkspaceApplication::from_captured(captured, SessionId::new())
        .map_err(|error| format!("open real workspace: {error}"))
}

fn file_id(session: &WorkspaceApplication, name: &str) -> TestResult<FileId> {
    session
        .documents()
        .iter()
        .find(|document| document.entry().display_path == name)
        .map(|document| document.entry().file_id)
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

    // Use the one registered projection: a hand-built CatalogRuleInput here would classify
    // the same save differently from both adapters and silently drift.
    let topology = fefw_catalog_bridge::project_save_topology(
        catalog.catalog_capabilities(),
        catalog.known_item_ids().iter().copied(),
        &save,
    )
    .map_err(|error| format!("project real catalog topology: {error}"))?
    .topology;

    let app = session.with_topology(topology);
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
    assert!(file.write_capability.allows_write());
    assert!(convoy.write_capability.allows_write());
    Ok(file)
}

fn assert_writer_unreachable(app: WorkspaceApplication, file: &FileSnapshot) -> TestResult<()> {
    let numeric = app
        .numeric_target(file.file_id, None, NumericField::Gold)
        .expect("real gold value remains readable");
    let expected_binding = numeric.binding();
    let convoy = file.convoy.as_ref().expect("convoy");
    let topology = convoy.topology.clone().expect("real projected topology");
    assert!(topology.scope_capability().allows(EditAction::Replace));
    let target = convoy.slots[0]
        .existing_target
        .clone()
        .expect("existing real convoy target");
    assert_eq!(target.binding(), expected_binding);
    assert_eq!(file.economy.as_ref().expect("economy").gold, 936_254);

    let protected_session = app;
    let document = protected_session
        .document(file.file_id)
        .expect("real chapter document");
    let baseline_before = document.baseline_bytes().to_vec();
    let working_before = document.working_bytes().to_vec();
    let container = document
        .working_save()
        .ok_or_else(|| "real chapter document is not domain editable".to_string())?
        .container();
    let raw_before = container.raw.clone();
    let payload_before = container.payload.clone();
    let mut app = protected_session.with_topology(topology);
    assert!(
        app.set_document_capability_for_test(file.file_id, FileCapability::ProtectedAuxiliary),
        "real chapter document"
    );
    let binding_before = app.binding();
    let snapshot_before = app.snapshot();
    let protected_file = snapshot_before
        .file(file.file_id)
        .expect("protected file snapshot");
    assert_eq!(
        protected_file.write_capability.reason(),
        &CapabilityReason::ProtectedFile
    );
    assert!(!protected_file.write_capability.allows_write());
    assert!(protected_file.records.is_empty());
    assert!(protected_file.convoy.is_none());
    assert!(protected_file.economy.is_none());

    let numeric_error = app
        .submit_intent(EditorIntent::numeric(numeric.clone(), 0))
        .expect_err("a protected file must reject numeric edits");
    assert!(matches!(
        numeric_error,
        WorkspaceActionError::Editor(EditorError::Numeric(NumericEditError::ReadOnly { file_id }))
            if file_id == file.file_id
    ));
    assert_eq!(app.binding(), binding_before);
    assert_eq!(app.snapshot(), snapshot_before);

    let inventory_error = app
        .submit_intent(EditorIntent::replace_inventory(target, 0x5003, 1))
        .expect_err("a protected file must reject convoy edits");
    assert!(matches!(
        inventory_error,
        WorkspaceActionError::Editor(EditorError::CapabilityDenied { capability, .. })
            if capability.reason() == &CapabilityReason::ProtectedFile
    ));
    assert_eq!(app.binding(), binding_before);
    assert_eq!(app.snapshot(), snapshot_before);

    let numeric_error = app
        .submit_intent(EditorIntent::numeric(numeric, 1))
        .expect_err("writer gate stays closed");
    assert!(matches!(numeric_error,
        WorkspaceActionError::Editor(EditorError::Numeric(NumericEditError::ReadOnly { file_id }))
            if file_id == file.file_id
    ));
    assert_eq!(app.binding(), binding_before);
    assert_eq!(app.snapshot(), snapshot_before);

    let session = app;
    let document = session.document(file.file_id).expect("protected document");
    assert_eq!(document.baseline_bytes(), baseline_before);
    assert_eq!(document.working_bytes(), working_before);
    let container = document
        .working_save()
        .ok_or_else(|| "real chapter document is not domain editable".to_string())?
        .container();
    assert_eq!(container.raw, raw_before);
    assert_eq!(container.payload, payload_before);
    Ok(())
}

#[test]
fn real_save_topology_and_protected_writer_gate() -> TestResult<()> {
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

    let (mut admitted, chapter_id) = setup(&root)?;
    let file = assert_real_slots(&admitted, chapter_id)?;
    let gold_before = file.economy.as_ref().expect("economy").gold;
    let numeric = admitted
        .numeric_target(chapter_id, None, NumericField::Gold)
        .map_err(|error| format!("real numeric target: {error}"))?;
    admitted
        .submit_intent(EditorIntent::numeric(numeric, i64::from(gold_before) + 1))
        .map_err(|error| format!("format-safe in-memory edit: {error}"))?;
    assert_eq!(
        admitted
            .file_snapshot(chapter_id)
            .map_err(|error| error.to_string())?
            .economy
            .expect("economy after edit")
            .gold,
        gold_before + 1
    );
    assert_eq!(admitted.snapshot().pending_changes.len(), 1);

    let (app, protected_id) = setup(&root)?;
    let file = assert_real_slots(&app, protected_id)?;
    assert_writer_unreachable(app, &file)?;

    let after = snapshot_hashes(&root)?;
    assert_unchanged(&before, &after);
    Ok(())
}
