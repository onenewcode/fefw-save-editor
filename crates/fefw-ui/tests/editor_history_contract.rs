//! F09 contract tests for pending/discard and history leaf behavior.
//!
//! These tests cover pure observable rules with synthetic DTOs. They do not
//! claim native rendering, real restore, real delete, or real export success.

use fefw_core::app::workspace::changes::{
    DiscardPreview, DiscardScope, PendingChangeSet, PendingDiff,
};
use fefw_core::app::workspace::identity::{FieldId, FileId, OpaqueRecordId, PathKey};
use fefw_core::app::workspace::read_model::WorkspaceBinding;
use fefw_core::app::workspace::{FolderGeneration, SessionId, WorkspaceId};
use fefw_core::infra::history::version::{VersionId, VersionRecord, VersionSourceKind};
use fefw_ui::views::history::compare::{HistoryCompareMode, compare_port_request};
use fefw_ui::views::history::export::export_port_request;
use fefw_ui::views::history::list::{
    HistoryCallbackBinding, HistoryListRequest, HistoryListSnapshot, HistoryPortMissing,
    accept_history_callback, apply_history_list_snapshot, delete_target, delete_target_matches,
    historical_compare_pair, version_delete_protected,
};
use fefw_ui::views::history::restore::{RestoreBlockedReason, RestoreGuard, restore_port_request};
use fefw_ui::views::pending_changes::{
    PendingDiscardScope, bind_discard_confirmation, confirm_bound_discard,
    discard_scope_unavailable, field_scope, group_pending_changes, preview_matches_binding,
};

fn path(name: &str) -> PathKey {
    PathKey::from_relative_path(std::path::Path::new(name)).expect("relative fixture path")
}

fn diff(file_id: u64, record_id: Option<u64>, field: &str) -> PendingDiff {
    PendingDiff {
        file_id: FileId(file_id),
        path_key: path("System/Auto"),
        field_id: FieldId::new(field),
        record_id: record_id.map(OpaqueRecordId),
        category: "Unit".to_string(),
        entity_name: format!("record-{record_id:?}"),
        field_name: field.to_string(),
        baseline_display: "1".to_string(),
        current_display: "2".to_string(),
    }
}

fn version(id: u64, number: u32, source: VersionSourceKind, workspace: u64) -> VersionRecord {
    VersionRecord {
        version_id: VersionId(id),
        workspace_id: WorkspaceId(workspace),
        display_number: number,
        source_kind: source,
        created_at: 1_700_000_000,
        manifest_hash: [id as u8; 32],
        previous_version_id: None,
        restore_source_version_id: None,
        tx_id: None,
        files: Vec::new(),
    }
}

#[test]
fn duplicate_record_identities_and_whole_file_fallback_stay_separate() {
    let changes = PendingChangeSet {
        diffs: vec![
            diff(1, Some(7), "unit.stats.str"),
            diff(1, Some(7), "unit.level"),
            diff(1, None, "document.content"),
            diff(2, None, "economy.gold"),
        ],
    };
    let groups = group_pending_changes(&changes);
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].rows.len(), 3);
    assert_eq!(
        groups[0].rows[0].key.record_id,
        groups[0].rows[1].key.record_id
    );
    assert_ne!(
        groups[0].rows[0].key.field_id,
        groups[0].rows[1].key.field_id
    );
    assert!(groups[0].rows[2].whole_file_fallback);
    assert_eq!(groups[0].rows[2].scope, PendingDiscardScope::File(1));
    assert!(discard_scope_unavailable(&PendingDiscardScope::Unsupported));
    assert!(field_scope(&groups[0].rows[0]).is_some());
    assert!(field_scope(&groups[0].rows[2]).is_none());
}

#[test]
fn field_discard_never_widens_to_record_or_file() {
    let changes = PendingChangeSet {
        diffs: vec![
            diff(1, Some(7), "unit.stats.str"),
            diff(1, Some(7), "unit.level"),
        ],
    };
    let groups = group_pending_changes(&changes);
    let scope = field_scope(&groups[0].rows[0]).expect("field scope");
    match scope {
        DiscardScope::Field {
            file_id,
            record_id,
            field_id,
        } => {
            assert_eq!(file_id, FileId(1));
            assert_eq!(record_id, Some(OpaqueRecordId(7)));
            assert_eq!(field_id.as_str(), "unit.stats.str");
        }
        other => panic!("field row widened to {other:?}"),
    }
}

#[test]
fn drafts_are_reported_separately_from_domain_diffs() {
    let changes = PendingChangeSet {
        diffs: vec![diff(1, None, "document.content")],
    };
    let groups = group_pending_changes(&changes);
    assert_eq!(groups.len(), 1);
    assert!(groups[0].rows[0].whole_file_fallback);
    assert_ne!(
        groups[0].rows[0].key.field_id, "draft-key",
        "draft keys must not be mixed into domain diff rows"
    );
}

#[test]
fn stale_discard_preview_is_rejected_without_mutating_drafts() {
    let (session_id, folder_generation) = (SessionId::new(), FolderGeneration::initial());
    let binding = WorkspaceBinding {
        workspace_id: WorkspaceId(9),
        session_id,
        folder_generation,
        session_revision: 4,
        baseline_manifest_hash: [0; 32],
    };
    let preview = DiscardPreview {
        session_id,
        folder_generation,
        session_revision: 4,
        document_revisions: Vec::new(),
        scope: DiscardScope::Workspace,
        discarded_diffs: Vec::new(),
        remaining_diff_count: 0,
    };
    let confirmation = bind_discard_confirmation(&binding, preview.clone()).expect("fresh binding");
    assert!(preview_matches_binding(&binding, &preview));

    let stale_binding = WorkspaceBinding {
        session_revision: 5,
        ..binding
    };
    assert!(!confirm_bound_discard(
        &stale_binding,
        &confirmation,
        &preview
    ));
}

#[test]
fn draft_in_any_file_blocks_restore_and_missing_ports_stay_explicit() {
    let blocked = RestoreGuard {
        workspace_dirty: true,
        draft_count: 1,
        pending_count: 0,
        busy: false,
    };
    assert!(blocked.blocks_restore());
    assert_eq!(
        blocked.rejection_reason(),
        Some(RestoreBlockedReason::Drafts)
    );
    let clean = RestoreGuard {
        workspace_dirty: false,
        draft_count: 0,
        pending_count: 0,
        busy: false,
    };
    assert!(!clean.blocks_restore());
    assert_eq!(restore_port_request(), HistoryPortMissing::Restore);
    assert_eq!(export_port_request(), HistoryPortMissing::Export);
    assert_eq!(
        compare_port_request(HistoryCompareMode::Historical),
        Some(HistoryPortMissing::Compare)
    );
    assert_eq!(compare_port_request(HistoryCompareMode::WorkingTree), None);
}

#[test]
fn historical_compare_uses_stable_ids_and_never_means_working_tree_compare() {
    let versions = vec![
        version(101, 1, VersionSourceKind::InitialBaseline, 9),
        version(202, 2, VersionSourceKind::Save, 9),
        version(303, 3, VersionSourceKind::Restore, 9),
    ];
    assert_eq!(
        historical_compare_pair(&versions, VersionId(202)),
        Some((VersionId(101), VersionId(202)))
    );
    assert_eq!(historical_compare_pair(&versions, VersionId(999)), None);
    assert_eq!(
        historical_compare_pair(&versions[..1], VersionId(101)),
        None
    );
}

#[test]
fn delete_confirmation_follows_stable_version_id_and_protection() {
    let baseline = version(1, 1, VersionSourceKind::InitialBaseline, 9);
    let current = version(2, 2, VersionSourceKind::Save, 9);
    let deletable = version(3, 3, VersionSourceKind::Save, 9);
    assert!(version_delete_protected(&baseline, false));
    assert!(version_delete_protected(&current, true));
    assert!(!version_delete_protected(&deletable, false));

    let target = delete_target(&deletable);
    assert!(delete_target_matches(&target, &deletable));
    let changed = version(3, 4, VersionSourceKind::Save, 9);
    assert!(!delete_target_matches(&target, &changed));
}

#[test]
fn stale_session_callbacks_never_override_current_workspace() {
    let versions = vec![version(1, 1, VersionSourceKind::InitialBaseline, 42)];
    let expected = HistoryCallbackBinding {
        workspace_id: 42,
        generation: 7,
    };
    assert!(accept_history_callback(
        &expected,
        &HistoryListRequest {
            workspace_id: 42,
            generation: 7,
        },
        &versions
    ));
    assert!(!accept_history_callback(
        &expected,
        &HistoryListRequest {
            workspace_id: 7,
            generation: 7,
        },
        &versions
    ));
    assert!(!accept_history_callback(
        &expected,
        &HistoryListRequest {
            workspace_id: 42,
            generation: 6,
        },
        &versions
    ));
}

#[test]
fn stale_list_callback_leaves_the_visible_workspace_selection_untouched() {
    let expected = HistoryListRequest {
        workspace_id: 42,
        generation: 9,
    };
    let fresh = HistoryListSnapshot {
        request: Some(expected),
        versions: vec![version(1, 1, VersionSourceKind::InitialBaseline, 42)],
    };
    assert!(apply_history_list_snapshot(&expected, fresh).is_some());

    let stale = HistoryListSnapshot {
        request: Some(HistoryListRequest {
            workspace_id: 7,
            generation: 9,
        }),
        versions: vec![version(2, 1, VersionSourceKind::InitialBaseline, 7)],
    };
    assert!(apply_history_list_snapshot(&expected, stale).is_none());
}
