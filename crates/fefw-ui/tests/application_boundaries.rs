//! Canonical C01/C12 contract suite for document-bound edit application through
//! the public workspace application API.
//!
//! These tests use only the public workspace API and the shared synthetic
//! fixture in `tests/common`. Every rejection snapshots and compares the full
//! observable session/document state, including raw working and baseline bytes.
//!
//! Boundary note: `EditIntent::apply` and `execute_candidate` are crate-internal,
//! so there is no public unbound intent-apply bypass. `WorkspaceSession`
//! identity/revision fields, `documents`, `get_document_mut`, and mutable
//! `DocumentBuffer` state are still public and remain adapter-migration debt.
//! This suite writes them only where needed to isolate guard cases and never
//! forges private fields.

#[path = "application_common/mod.rs"]
mod common;

use std::collections::HashSet;
use std::path::Path;

use fefw_core::SaveError;
use fefw_ui::application::storage::workspace_reader::{CapturedWorkspace, WorkspaceReader};
use fefw_ui::application::workspace::editing::{BoundEditError, DocumentBinding, EditBindingError};
use fefw_ui::application::workspace::{
    CoveragePolicy, DocumentBuffer, DocumentEntry, DocumentRevision, EditIntent, EditResult,
    FileId, FolderGeneration, OpaqueRecordId, PendingChangeSet, RecordIndex, SessionId,
    WorkspaceId, WorkspaceSession,
};

#[derive(Clone, Debug, PartialEq, Eq)]
struct DocumentSnapshot {
    entry: DocumentEntry,
    revision: DocumentRevision,
    working_bytes: Vec<u8>,
    baseline_bytes: Vec<u8>,
    record_index: RecordIndex,
    baseline_record_index: RecordIndex,
    known_support_hashes: HashSet<u32>,
    has_changes: bool,
    economy: Option<(u32, u32, u32)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SessionSnapshot {
    workspace_id: WorkspaceId,
    session_id: SessionId,
    folder_generation: FolderGeneration,
    session_revision: u64,
    has_pending_changes: bool,
    pending_changes: PendingChangeSet,
    documents: Vec<DocumentSnapshot>,
}

fn capture_dir(
    directory: &Path,
    workspace_id: WorkspaceId,
    folder_generation: FolderGeneration,
) -> CapturedWorkspace {
    WorkspaceReader::with_default_config()
        .capture_workspace(
            directory,
            workspace_id,
            folder_generation,
            &CoveragePolicy::managed_files_v2(),
        )
        .expect("capture fixture directory")
}

fn session_from(capture: CapturedWorkspace, session_id: SessionId) -> WorkspaceSession {
    WorkspaceSession::from_captured(capture, session_id).expect("fixture session")
}

fn fixture_directory(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let directory = tempfile::tempdir().expect("workspace directory");
    for (name, bytes) in files {
        std::fs::write(directory.path().join(name), bytes).expect("write fixture file");
    }
    directory
}

fn workspace_from_files(files: &[(&str, &[u8])]) -> (tempfile::TempDir, WorkspaceSession) {
    let directory = fixture_directory(files);
    let capture = capture_dir(
        directory.path(),
        WorkspaceId::new(),
        FolderGeneration::initial(),
    );
    let session = session_from(capture, SessionId::new());
    (directory, session)
}

fn workspace_with_two_documents() -> (tempfile::TempDir, WorkspaceSession, FileId, FileId) {
    let bytes = common::save_bytes();
    let (directory, session) = workspace_from_files(&[("Auto", &bytes), ("Chapter_1", &bytes)]);
    let auto = file_id_for(&session, "Auto");
    let chapter = file_id_for(&session, "Chapter_1");
    (directory, session, auto, chapter)
}

fn file_id_for(session: &WorkspaceSession, display_path: &str) -> FileId {
    session
        .documents
        .iter()
        .find(|document| document.entry.display_path == display_path)
        .map(|document| document.entry.file_id)
        .unwrap_or_else(|| panic!("missing fixture document {display_path}"))
}

fn snapshot_document(document: &DocumentBuffer) -> DocumentSnapshot {
    let economy = document.working_save().ok().and_then(|save| {
        save.economy()
            .ok()
            .flatten()
            .map(|economy| (economy.gold, economy.renown, economy.karma_shards))
    });
    DocumentSnapshot {
        entry: document.entry.clone(),
        revision: document.revision,
        working_bytes: document.working_bytes.clone(),
        baseline_bytes: document.baseline_bytes.clone(),
        record_index: document.record_index.clone(),
        baseline_record_index: document.baseline_record_index.clone(),
        known_support_hashes: document.known_support_hashes.clone(),
        has_changes: document.has_changes(),
        economy,
    }
}

fn snapshot_session(session: &WorkspaceSession) -> SessionSnapshot {
    SessionSnapshot {
        workspace_id: session.workspace_id,
        session_id: session.session_id,
        folder_generation: session.folder_generation,
        session_revision: session.session_revision,
        has_pending_changes: session.has_pending_changes(),
        pending_changes: session.compute_pending_changes(),
        documents: session.documents.iter().map(snapshot_document).collect(),
    }
}

fn snapshot_document_by_id(snapshot: &SessionSnapshot, file_id: FileId) -> &DocumentSnapshot {
    snapshot
        .documents
        .iter()
        .find(|document| document.entry.file_id == file_id)
        .expect("document snapshot")
}

fn assert_binding_failure(error: &BoundEditError, expected: DocumentBinding) {
    assert_eq!(error.binding(), Some(expected));
    let binding = error
        .binding()
        .expect("stale Binding error must retain its binding");
    assert_eq!(binding, expected);
    assert_eq!(binding.workspace_id(), expected.workspace_id());
    assert_eq!(binding.session_id(), expected.session_id());
    assert_eq!(binding.folder_generation(), expected.folder_generation());
    assert_eq!(binding.file_id(), expected.file_id());
    assert_eq!(
        binding.document_generation(),
        expected.document_generation()
    );
    assert_eq!(binding.document_revision(), expected.document_revision());
}

fn assert_document_metadata_unchanged(
    context: &str,
    before: &DocumentSnapshot,
    after: &DocumentSnapshot,
) {
    assert_eq!(
        after.entry, before.entry,
        "{context}: document entry changed"
    );
    assert_eq!(
        after.entry.document_generation, before.entry.document_generation,
        "{context}: document generation changed"
    );
    assert_eq!(
        after.working_bytes, before.working_bytes,
        "{context}: raw working bytes changed"
    );
    assert_eq!(
        after.baseline_bytes, before.baseline_bytes,
        "{context}: baseline bytes changed"
    );
    assert_eq!(
        after.record_index, before.record_index,
        "{context}: record index changed"
    );
    assert_eq!(
        after.baseline_record_index, before.baseline_record_index,
        "{context}: baseline record index changed"
    );
    assert_eq!(
        after.known_support_hashes, before.known_support_hashes,
        "{context}: known support hashes changed"
    );
}

fn assert_document_unchanged(context: &str, before: &DocumentSnapshot, after: &DocumentSnapshot) {
    assert_document_metadata_unchanged(context, before, after);
    assert_eq!(
        after.revision, before.revision,
        "{context}: document revision changed"
    );
    assert_eq!(
        after.has_changes, before.has_changes,
        "{context}: document dirty flag changed"
    );
    assert_eq!(
        after.economy, before.economy,
        "{context}: key domain values changed"
    );
}

fn assert_session_identity_unchanged(
    context: &str,
    before: &SessionSnapshot,
    after: &SessionSnapshot,
) {
    assert_eq!(
        after.workspace_id, before.workspace_id,
        "{context}: workspace id changed"
    );
    assert_eq!(
        after.session_id, before.session_id,
        "{context}: session id changed"
    );
    assert_eq!(
        after.folder_generation, before.folder_generation,
        "{context}: folder generation changed"
    );
}

fn assert_session_unchanged(context: &str, before: &SessionSnapshot, after: &SessionSnapshot) {
    assert_session_identity_unchanged(context, before, after);
    assert_eq!(
        after.session_revision, before.session_revision,
        "{context}: session revision changed"
    );
    assert_eq!(
        after.has_pending_changes, before.has_pending_changes,
        "{context}: session dirty flag changed"
    );
    assert_eq!(
        after.pending_changes, before.pending_changes,
        "{context}: pending change set changed"
    );
    assert_eq!(
        after.documents.len(),
        before.documents.len(),
        "{context}: document count changed"
    );
    for (before_document, after_document) in before.documents.iter().zip(&after.documents) {
        assert_document_unchanged(context, before_document, after_document);
    }
}

#[test]
fn binding_from_one_workspace_is_rejected_in_another_without_mutating_it() {
    let (_directory_a, session_a) = common::workspace();
    let (_directory_b, mut session_b) = common::workspace();
    let file_a = file_id_for(&session_a, "Auto");
    let file_b = file_id_for(&session_b, "Auto");
    assert_ne!(session_a.workspace_id, session_b.workspace_id);

    let bound = EditIntent::SetGold {
        file_id: file_a,
        gold: 500,
    }
    .bind(&session_a)
    .expect("bind source session");
    let expected_binding = bound.binding();

    let before = snapshot_session(&session_b);
    let error = session_b
        .apply_bound_intent(bound)
        .expect_err("foreign workspace binding must be rejected");
    assert_binding_failure(&error, expected_binding);
    match error {
        BoundEditError::Binding {
            reason: EditBindingError::WorkspaceChanged { expected, actual },
            ..
        } => {
            assert_eq!(expected, session_a.workspace_id);
            assert_eq!(actual, session_b.workspace_id);
        }
        other => panic!("expected typed WorkspaceChanged, got {other:?}"),
    }
    let after = snapshot_session(&session_b);
    assert_session_unchanged("foreign workspace binding", &before, &after);
    assert_eq!(
        snapshot_document_by_id(&after, file_b).economy,
        Some((100, 200, 300))
    );
}

#[test]
fn same_path_recapture_with_new_session_and_equal_revision_rejects_old_binding() {
    let (directory, session_a) = common::workspace();
    let file_a = file_id_for(&session_a, "Auto");
    let bound = EditIntent::SetGold {
        file_id: file_a,
        gold: 500,
    }
    .bind(&session_a)
    .expect("bind source session");
    let expected_binding = bound.binding();

    let capture = capture_dir(
        directory.path(),
        session_a.workspace_id,
        session_a.folder_generation,
    );
    let mut session_b = session_from(capture, SessionId::new());
    let file_b = file_id_for(&session_b, "Auto");

    assert_eq!(session_b.workspace_id, session_a.workspace_id);
    assert_eq!(session_b.folder_generation, session_a.folder_generation);
    assert_ne!(session_b.session_id, session_a.session_id);
    assert_eq!(file_b, file_a);
    assert_eq!(
        snapshot_document_by_id(&snapshot_session(&session_b), file_b).revision,
        bound.binding().document_revision(),
        "recapture must reproduce the same numeric revision"
    );
    assert_eq!(
        session_b
            .get_document(file_b)
            .expect("recaptured document")
            .entry
            .document_generation,
        bound.binding().document_generation()
    );

    let before = snapshot_session(&session_b);
    let error = session_b
        .apply_bound_intent(bound)
        .expect_err("new session must reject an old binding");
    assert_binding_failure(&error, expected_binding);
    match error {
        BoundEditError::Binding {
            reason: EditBindingError::SessionChanged { expected, actual },
            ..
        } => {
            assert_eq!(expected, session_a.session_id);
            assert_eq!(actual, session_b.session_id);
        }
        other => panic!("expected typed SessionChanged, got {other:?}"),
    }
    let after = snapshot_session(&session_b);
    assert_session_unchanged("recaptured session binding", &before, &after);
    assert_eq!(
        snapshot_document_by_id(&after, file_b).economy,
        Some((100, 200, 300))
    );
}

#[test]
fn binding_is_rejected_when_folder_generation_changes_without_mutating_state() {
    let (_directory, mut session) = common::workspace();
    let file_id = file_id_for(&session, "Auto");
    let bound = EditIntent::SetGold { file_id, gold: 500 }
        .bind(&session)
        .expect("bind source session");
    let expected_binding = bound.binding();
    let original_folder_generation = expected_binding.folder_generation();
    let changed_folder_generation = original_folder_generation.next();

    // Public mutable session identity is adapter-migration debt; this isolates
    // the folder-generation guard without forging a private field.
    session.folder_generation = changed_folder_generation;

    let before = snapshot_session(&session);
    let error = session
        .apply_bound_intent(bound)
        .expect_err("changed folder generation must reject the binding");
    assert_binding_failure(&error, expected_binding);
    match error {
        BoundEditError::Binding {
            reason: EditBindingError::FolderGenerationChanged { expected, actual },
            ..
        } => {
            assert_eq!(expected, original_folder_generation);
            assert_eq!(actual, changed_folder_generation);
        }
        other => panic!("expected typed FolderGenerationChanged, got {other:?}"),
    }
    let after = snapshot_session(&session);
    assert_session_unchanged("folder generation binding", &before, &after);
    assert_eq!(session.folder_generation, changed_folder_generation);
    assert_eq!(
        snapshot_document_by_id(&after, file_id).economy,
        Some((100, 200, 300))
    );
}

#[test]
fn binding_is_rejected_when_document_generation_changes_without_mutating_state() {
    let (_directory, mut session) = common::workspace();
    let file_id = file_id_for(&session, "Auto");
    let bound = EditIntent::SetGold { file_id, gold: 500 }
        .bind(&session)
        .expect("bind source session");
    let expected_binding = bound.binding();
    let original_document_generation = expected_binding.document_generation();
    let changed_document_generation = original_document_generation.next();

    // Public mutable document state is adapter-migration debt; this isolates
    // the document-generation guard without forging a private field.
    session
        .get_document_mut(file_id)
        .expect("fixture document")
        .entry
        .document_generation = changed_document_generation;

    let before = snapshot_session(&session);
    let error = session
        .apply_bound_intent(bound)
        .expect_err("changed document generation must reject the binding");
    assert_binding_failure(&error, expected_binding);
    match error {
        BoundEditError::Binding {
            reason:
                EditBindingError::DocumentGenerationChanged {
                    file_id: stale_file_id,
                    expected,
                    actual,
                },
            ..
        } => {
            assert_eq!(stale_file_id, file_id);
            assert_eq!(expected, original_document_generation);
            assert_eq!(actual, changed_document_generation);
        }
        other => panic!("expected typed DocumentGenerationChanged, got {other:?}"),
    }
    let after = snapshot_session(&session);
    assert_session_unchanged("document generation binding", &before, &after);
    assert_eq!(
        session
            .get_document(file_id)
            .expect("fixture document")
            .entry
            .document_generation,
        changed_document_generation
    );
    assert_eq!(
        snapshot_document_by_id(&after, file_id).economy,
        Some((100, 200, 300))
    );
}

#[test]
fn applying_a_binding_after_target_document_removal_reports_missing_document() {
    let (_directory, mut session, target, survivor) = workspace_with_two_documents();
    let bound = EditIntent::SetGold {
        file_id: target,
        gold: 500,
    }
    .bind(&session)
    .expect("bind target document");
    let expected_binding = bound.binding();

    let before_removal = snapshot_session(&session);
    // `documents` is public; removing the captured target is the only
    // public-API way to model a document disappearing from an open session.
    session
        .documents
        .retain(|document| document.entry.file_id != target);
    let after_removal = snapshot_session(&session);
    assert!(session.get_document(target).is_none());
    assert_eq!(
        after_removal.session_revision, before_removal.session_revision,
        "removing a document must not advance the session revision"
    );
    assert!(!after_removal.has_pending_changes);
    assert!(after_removal.pending_changes.is_empty());
    assert_eq!(
        after_removal.documents.len(),
        before_removal.documents.len() - 1
    );
    assert_document_unchanged(
        "removing a document",
        snapshot_document_by_id(&before_removal, survivor),
        snapshot_document_by_id(&after_removal, survivor),
    );

    let error = session
        .apply_bound_intent(bound)
        .expect_err("removed target must be rejected");
    assert_binding_failure(&error, expected_binding);
    match error {
        BoundEditError::Binding {
            reason: EditBindingError::MissingDocument { file_id },
            ..
        } => {
            assert_eq!(file_id, target);
        }
        other => panic!("expected typed MissingDocument, got {other:?}"),
    }
    let after = snapshot_session(&session);
    assert_session_unchanged("missing document binding", &after_removal, &after);
    assert_eq!(
        snapshot_document_by_id(&after, survivor).economy,
        Some((100, 200, 300))
    );
}

#[test]
fn unrelated_document_edit_does_not_invalidate_target_binding() {
    let (_directory, mut session, target, other) = workspace_with_two_documents();
    let target_revision = snapshot_document_by_id(&snapshot_session(&session), target).revision;
    let bound = EditIntent::SetGold {
        file_id: target,
        gold: 500,
    }
    .bind(&session)
    .expect("bind target document");
    assert_eq!(bound.binding().document_revision(), target_revision);

    let before = snapshot_session(&session);
    let applied = session
        .apply_intent(EditIntent::SetGold {
            file_id: other,
            gold: 600,
        })
        .expect("edit unrelated document");
    assert!(matches!(applied, EditResult::Applied { file_id, .. } if file_id == other));
    let after_other = snapshot_session(&session);

    assert_session_identity_unchanged("unrelated document edit", &before, &after_other);
    assert_eq!(after_other.session_revision, before.session_revision + 1);
    assert_eq!(after_other.pending_changes.len(), 1);
    assert_eq!(after_other.pending_changes.affected_file_count(), 1);
    assert!(after_other.pending_changes.has_file_changes(other));
    assert_document_unchanged(
        "unrelated target after other-file edit",
        snapshot_document_by_id(&before, target),
        snapshot_document_by_id(&after_other, target),
    );
    let other_before = snapshot_document_by_id(&before, other);
    let other_after = snapshot_document_by_id(&after_other, other);
    assert_document_metadata_unchanged("unrelated other after edit", other_before, other_after);
    assert_eq!(other_after.revision, other_before.revision.next());
    assert!(other_after.has_changes);
    assert_eq!(other_after.economy, Some((600, 200, 300)));

    let before_target_apply = after_other;
    let applied = session
        .apply_bound_intent(bound)
        .expect("unrelated document change must not stale the binding");
    match applied {
        EditResult::Applied {
            file_id,
            new_revision,
            structure_change,
        } => {
            assert_eq!(file_id, target);
            assert_eq!(new_revision, target_revision.next());
            assert!(structure_change.is_none());
        }
        other => panic!("expected applied target edit, got {other:?}"),
    }
    let after_target = snapshot_session(&session);

    assert_session_identity_unchanged("target bound apply", &before_target_apply, &after_target);
    assert_eq!(
        after_target.session_revision,
        before_target_apply.session_revision + 1
    );
    assert_eq!(after_target.pending_changes.len(), 2);
    assert_eq!(after_target.pending_changes.affected_file_count(), 2);
    assert!(after_target.pending_changes.has_file_changes(target));
    assert!(after_target.pending_changes.has_file_changes(other));
    assert_document_unchanged(
        "unrelated document after target apply",
        snapshot_document_by_id(&before_target_apply, other),
        snapshot_document_by_id(&after_target, other),
    );
    let target_before = snapshot_document_by_id(&before_target_apply, target);
    let target_after = snapshot_document_by_id(&after_target, target);
    assert_document_metadata_unchanged("target after bound apply", target_before, target_after);
    assert_eq!(target_after.revision, target_before.revision.next());
    assert!(target_after.has_changes);
    assert_eq!(target_after.economy, Some((500, 200, 300)));
}

#[test]
fn binding_accessors_match_the_captured_identity_and_do_not_follow_later_edits() {
    let (_directory, mut session) = common::workspace();
    let file_id = file_id_for(&session, "Auto");
    let intent = EditIntent::SetGold { file_id, gold: 500 };

    let workspace_id = session.workspace_id;
    let session_id = session.session_id;
    let folder_generation = session.folder_generation;
    let document_generation = session
        .get_document(file_id)
        .expect("fixture document")
        .entry
        .document_generation;
    let captured_document_revision =
        snapshot_document_by_id(&snapshot_session(&session), file_id).revision;

    let before_bind = snapshot_session(&session);
    let bound = intent.bind(&session).expect("bind current document");
    let after_bind = snapshot_session(&session);
    assert_session_unchanged("binding capture", &before_bind, &after_bind);

    let binding = bound.binding();
    assert_eq!(binding.workspace_id(), workspace_id);
    assert_eq!(binding.session_id(), session_id);
    assert_eq!(binding.folder_generation(), folder_generation);
    assert_eq!(binding.file_id(), file_id);
    assert_eq!(binding.document_generation(), document_generation);
    assert_eq!(binding.document_revision(), captured_document_revision);
    assert_eq!(bound.intent(), &intent);

    let retained = bound.clone();
    let before_apply = after_bind;
    let applied = session
        .apply_bound_intent(bound)
        .expect("apply captured binding");
    assert!(matches!(
        applied,
        EditResult::Applied {
            file_id: applied_file,
            new_revision,
            ..
        } if applied_file == file_id && new_revision == captured_document_revision.next()
    ));
    let after_apply = snapshot_session(&session);

    assert_session_identity_unchanged("accessor bound apply", &before_apply, &after_apply);
    assert_eq!(
        after_apply.session_revision,
        before_apply.session_revision + 1
    );
    assert_eq!(after_apply.pending_changes.len(), 1);
    let document_before = snapshot_document_by_id(&before_apply, file_id);
    let document_after = snapshot_document_by_id(&after_apply, file_id);
    assert_document_metadata_unchanged(
        "accessor target after apply",
        document_before,
        document_after,
    );
    assert_eq!(document_after.revision, document_before.revision.next());
    assert!(document_after.has_changes);
    assert_eq!(document_after.economy, Some((500, 200, 300)));
    assert_eq!(
        retained.binding().document_revision(),
        captured_document_revision
    );
    assert_eq!(
        retained.binding().document_generation(),
        document_generation
    );
}

#[test]
fn applying_the_same_binding_twice_fails_stale_on_the_second_attempt() {
    let (_directory, mut session) = common::workspace();
    let file_id = file_id_for(&session, "Auto");
    let bound = EditIntent::SetGold { file_id, gold: 500 }
        .bind(&session)
        .expect("bind document");
    let expected_revision = bound.binding().document_revision();
    let expected_binding = bound.binding();

    // `apply_bound_intent` consumes the value; clone only to retain the exact
    // same captured binding for the second attempt. Re-binding here would
    // capture a fresh revision and would not exercise the stale path.
    let first = bound.clone();
    let applied = session
        .apply_bound_intent(first)
        .expect("first application");
    assert!(matches!(
        applied,
        EditResult::Applied {
            file_id: applied_file,
            ..
        } if applied_file == file_id
    ));
    let after_first = snapshot_session(&session);
    assert_eq!(
        snapshot_document_by_id(&after_first, file_id).revision,
        expected_revision.next()
    );

    let error = session
        .apply_bound_intent(bound)
        .expect_err("the same binding must be stale on the second application");
    assert_binding_failure(&error, expected_binding);
    match error {
        BoundEditError::Binding {
            reason:
                EditBindingError::DocumentRevisionChanged {
                    file_id: error_file,
                    expected,
                    actual,
                },
            ..
        } => {
            assert_eq!(error_file, file_id);
            assert_eq!(expected, expected_revision);
            assert_eq!(
                actual,
                snapshot_document_by_id(&after_first, file_id).revision
            );
        }
        other => panic!("expected typed DocumentRevisionChanged, got {other:?}"),
    }
    let after_second = snapshot_session(&session);
    assert_session_unchanged("repeated binding application", &after_first, &after_second);
    assert_eq!(after_second.pending_changes.len(), 1);
    assert_eq!(
        snapshot_document_by_id(&after_second, file_id).economy,
        Some((500, 200, 300))
    );
}

#[test]
fn bound_domain_and_capability_failures_are_edit_errors_without_mutation() {
    let valid = common::save_bytes();
    let (_directory, mut session) =
        workspace_from_files(&[("Auto", &valid), ("Broken", &b"not a fefw save"[..])]);
    let auto = file_id_for(&session, "Auto");
    let broken = file_id_for(&session, "Broken");
    assert!(
        !session
            .get_document(broken)
            .expect("read-only fixture document")
            .is_domain_editable()
    );

    let bound = EditIntent::SetGold {
        file_id: broken,
        gold: 500,
    }
    .bind(&session)
    .expect("bind non-editable document");
    let before = snapshot_session(&session);
    let error = session
        .apply_bound_intent(bound)
        .expect_err("non-editable document must fail");
    assert!(error.binding().is_none());
    match error {
        BoundEditError::Edit(SaveError::Corrupted(message)) => {
            assert!(
                message.contains("not domain editable"),
                "unexpected capability error: {message}"
            );
        }
        other => panic!("expected capability failure through BoundEditError::Edit, got {other:?}"),
    }
    let after = snapshot_session(&session);
    assert_session_unchanged("non-editable document edit", &before, &after);

    let bound = EditIntent::SetUnitLevelExp {
        file_id: auto,
        record_id: OpaqueRecordId(u64::MAX),
        level: 5,
        exp: 0,
    }
    .bind(&session)
    .expect("bind editable document");
    let before = snapshot_session(&session);
    let error = session
        .apply_bound_intent(bound)
        .expect_err("unknown record must fail");
    assert!(error.binding().is_none());
    match error {
        BoundEditError::Edit(SaveError::Corrupted(message)) => {
            assert!(
                message.contains("Record"),
                "unexpected domain error: {message}"
            );
        }
        other => panic!("expected domain failure through BoundEditError::Edit, got {other:?}"),
    }
    let after = snapshot_session(&session);
    assert_session_unchanged("unknown record edit", &before, &after);

    let record_id = session
        .get_document(auto)
        .expect("editable fixture document")
        .record_index
        .ordered_ids()[0];
    let before = snapshot_session(&session);
    let error = session
        .try_apply_intent(EditIntent::SetUnitMastery {
            file_id: auto,
            record_id,
            entry_idx: 99,
            exp: 2560,
        })
        .expect_err("invalid mastery target must preserve the domain error");
    assert!(error.binding().is_none());
    match error {
        BoundEditError::Edit(SaveError::Corrupted(_)) => {}
        other => panic!("expected typed try_apply_intent domain error, got {other:?}"),
    }
    let after = snapshot_session(&session);
    assert_session_unchanged("typed try_apply_intent domain error", &before, &after);
}

#[test]
fn legacy_apply_intent_stays_stringified_while_try_apply_intent_preserves_typed_resolve() {
    let (_directory, mut session, target, survivor) = workspace_with_two_documents();
    session
        .documents
        .retain(|document| document.entry.file_id != target);
    assert!(session.get_document(target).is_none());
    let before = snapshot_session(&session);

    let error = session
        .apply_intent(EditIntent::SetGold {
            file_id: target,
            gold: 500,
        })
        .expect_err("compatibility entry point must reject a missing document");
    // The legacy compatibility path still stringifies binding failures into
    // SaveError::Corrupted; try_apply_intent below preserves the typed reason.
    match error {
        SaveError::Corrupted(message) => {
            assert!(
                message.contains(&format!("document {target} does not exist")),
                "unexpected legacy compatibility error: {message}"
            );
        }
        other => panic!("expected legacy SaveError::Corrupted, got {other:?}"),
    }
    let after = snapshot_session(&session);
    assert_session_unchanged("legacy missing-document apply_intent", &before, &after);
    assert_document_unchanged(
        "legacy missing-document survivor",
        snapshot_document_by_id(&before, survivor),
        snapshot_document_by_id(&after, survivor),
    );

    let before_typed = snapshot_session(&session);
    let error = session
        .try_apply_intent(EditIntent::SetGold {
            file_id: target,
            gold: 500,
        })
        .expect_err("typed compatibility entry point must reject a missing document");
    assert!(error.binding().is_none());
    match error {
        BoundEditError::Resolve(EditBindingError::MissingDocument { file_id }) => {
            assert_eq!(file_id, target);
        }
        other => panic!("expected typed Resolve(MissingDocument), got {other:?}"),
    }
    let after_typed = snapshot_session(&session);
    assert_session_unchanged(
        "typed missing-document try_apply_intent",
        &before_typed,
        &after_typed,
    );
    assert_document_unchanged(
        "typed missing-document survivor",
        snapshot_document_by_id(&before_typed, survivor),
        snapshot_document_by_id(&after_typed, survivor),
    );
}
