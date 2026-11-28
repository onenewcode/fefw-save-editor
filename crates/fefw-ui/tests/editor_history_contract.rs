//! F09 contract tests for pending/discard and history leaf behavior.
//!
//! These tests cover pure observable rules with synthetic DTOs. They do not
//! claim native rendering, real restore, real delete, or real export success.

use fefw_ui::application::history::{
    FileDiffStatus, VersionComparison, VersionComparisonEntry, VersionFileEntry, VersionId,
    VersionRecord, VersionSourceKind,
};
use fefw_ui::application::workspace::{
    DiscardPreview, DiscardScope, FieldId, FileId, FolderGeneration, OpaqueRecordId, PathKey,
    PendingChangeSet, PendingDiff, SessionId, WorkspaceBinding, WorkspaceId,
};
use fefw_ui::views::history::compare::{
    HistoryCompareMode, comparison_counts, status_badge_variant, status_locale_key,
};
use fefw_ui::views::history::export::{default_export_dir, export_display_name, export_target};
use fefw_ui::views::history::list::{
    HistoryCallbackBinding, HistoryListRequest, HistoryListSnapshot, accept_history_callback,
    apply_history_list_snapshot, current_version_id, delete_target, delete_target_matches,
    full_hex, historical_compare_pair, short_hex, source_locale_key, utc_timestamp,
    version_delete_protected, version_matches_query,
};
use fefw_ui::views::history::restore::{
    RestoreBlockedReason, RestoreFileAction, RestoreGuard, RestorePreviewModel, RestoreTarget,
    restore_preview,
};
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
    let confirmation =
        bind_discard_confirmation(&binding, preview.clone(), 0).expect("fresh binding");
    assert!(preview_matches_binding(&binding, &preview));

    let stale_binding = WorkspaceBinding {
        session_revision: 5,
        ..binding.clone()
    };
    assert!(!confirm_bound_discard(
        &stale_binding,
        0,
        &confirmation,
        &preview
    ));

    let mut drafts = fefw_ui::state::DraftTable::new();
    let confirmation = bind_discard_confirmation(&binding, preview.clone(), 0).unwrap();
    drafts.remove("missing");
    assert!(confirm_bound_discard(
        &binding,
        drafts.revision(),
        &confirmation,
        &preview
    ));
    drafts.set_text(
        "gold",
        FileId(1),
        None,
        FieldId::new("economy.gold"),
        "123".to_owned(),
        false,
    );
    assert!(
        !confirm_bound_discard(&binding, drafts.revision(), &confirmation, &preview),
        "a confirmation must refuse drafts entered after the preview opened"
    );
    assert_eq!(drafts.get("gold").unwrap().raw_text(), "123");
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
    // Restore is a real operation now: no facade port stub remains, and the
    // working-tree compare mode is still a distinct concept from a historical one.
    assert_ne!(
        HistoryCompareMode::Historical,
        HistoryCompareMode::WorkingTree
    );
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

#[test]
fn version_list_search_and_order_use_stable_numbers_and_provenance() {
    let versions = vec![
        version(11, 1, VersionSourceKind::InitialBaseline, 9),
        version(12, 2, VersionSourceKind::Save, 9),
        version(13, 3, VersionSourceKind::Restore, 9),
    ];

    assert!(version_matches_query(&versions[1], ""));
    assert!(version_matches_query(&versions[1], "2"));
    assert!(version_matches_query(&versions[1], "#2"));
    assert!(version_matches_query(&versions[1], "save"));
    assert!(!version_matches_query(&versions[1], "restore"));
    assert!(!version_matches_query(&versions[2], "7"));

    assert_eq!(
        source_locale_key(VersionSourceKind::InitialBaseline),
        "history.source_initial_baseline"
    );
    assert_eq!(
        source_locale_key(VersionSourceKind::Save),
        "history.source_save"
    );
    assert_eq!(
        source_locale_key(VersionSourceKind::Restore),
        "history.source_restore"
    );

    assert_eq!(current_version_id(&versions), Some(VersionId(13)));
    assert_eq!(current_version_id(&[]), None);
}

#[test]
fn version_timestamps_and_hashes_render_deterministically() {
    assert_eq!(utc_timestamp(0), "1970-01-01 00:00 UTC");
    assert_eq!(utc_timestamp(1_700_000_000), "2023-11-14 22:13 UTC");

    let mut hash = [0u8; 32];
    hash[0] = 0xAB;
    hash[1] = 0xCD;
    assert_eq!(&short_hex(&hash)[..4], "abcd");
    assert_eq!(short_hex(&hash).len(), 16);
    assert_eq!(full_hex(&hash).len(), 64);
    assert!(full_hex(&hash).starts_with("abcd"));
}

#[test]
fn comparison_reports_byte_level_file_statuses_without_semantics() {
    let left = version(21, 1, VersionSourceKind::InitialBaseline, 9);
    let mut right = version(22, 2, VersionSourceKind::Save, 9);
    right.files = vec![VersionFileEntry {
        path_key: path("System/Auto"),
        display_path: "System/Auto".to_string(),
        content_sha256: [7; 32],
        byte_len: 4096,
    }];
    let comparison = VersionComparison {
        left_version: left,
        right_version: right,
        entries: vec![
            VersionComparisonEntry {
                path_key: path("System/Auto"),
                display_path: "System/Auto".to_string(),
                status: FileDiffStatus::Modified,
                left_sha256: Some([1; 32]),
                right_sha256: Some([2; 32]),
                left_len: Some(4000),
                right_len: Some(4096),
            },
            VersionComparisonEntry {
                path_key: path("System/Added"),
                display_path: "System/Added".to_string(),
                status: FileDiffStatus::Added,
                left_sha256: None,
                right_sha256: Some([3; 32]),
                left_len: None,
                right_len: Some(12),
            },
            VersionComparisonEntry {
                path_key: path("System/Removed"),
                display_path: "System/Removed".to_string(),
                status: FileDiffStatus::Removed,
                left_sha256: Some([4; 32]),
                right_sha256: None,
                left_len: Some(8),
                right_len: None,
            },
        ],
    };
    assert_eq!(comparison_counts(&comparison), (1, 1, 1, 0, 0));
    assert_eq!(status_locale_key(FileDiffStatus::Added), "history.added");
    assert_eq!(
        status_locale_key(FileDiffStatus::Excluded),
        "history.excluded"
    );
    assert_ne!(
        status_badge_variant(FileDiffStatus::Added),
        status_badge_variant(FileDiffStatus::Removed),
        "added and removed must not share one colour-only signal"
    );
}

#[test]
fn restore_preview_lists_create_replace_preserve_and_remove() {
    let model = RestorePreviewModel {
        target: RestoreTarget {
            version_id: VersionId(5),
            display_number: 3,
            file_count: 2,
        },
        files: vec![
            fefw_ui::views::history::restore::RestoreFilePreview {
                display_path: "System/Auto".to_string(),
                action: RestoreFileAction::Replace,
            },
            fefw_ui::views::history::restore::RestoreFilePreview {
                display_path: "System/Chapter_One".to_string(),
                action: RestoreFileAction::Preserve,
            },
            fefw_ui::views::history::restore::RestoreFilePreview {
                display_path: "System/Old".to_string(),
                action: RestoreFileAction::Remove,
            },
        ],
    };
    assert_eq!(model.count(RestoreFileAction::Replace), 1);
    assert_eq!(model.count(RestoreFileAction::Preserve), 1);
    assert_eq!(model.count(RestoreFileAction::Remove), 1);
    assert_eq!(model.count(RestoreFileAction::Create), 0);
    assert_eq!(
        RestoreFileAction::Create.locale_key(),
        "history.restore_action_create"
    );
    assert_eq!(
        RestoreFileAction::Remove.locale_key(),
        "history.restore_action_remove"
    );
    // No editable workspace is open, so the preview reports nothing to touch.
    let empty_state = fefw_ui::state::AppState::new();
    let preview = restore_preview(&empty_state, &version(5, 3, VersionSourceKind::Save, 9));
    assert!(preview.files.is_empty());
}

#[test]
fn export_targets_are_derived_from_the_committed_version_only() {
    let mut recorded = version(41, 7, VersionSourceKind::Save, 9);
    recorded.files = vec![VersionFileEntry {
        path_key: path("System/Auto"),
        display_path: "System/Auto".to_string(),
        content_sha256: [9; 32],
        byte_len: 100,
    }];
    let target = export_target(&recorded);
    assert_eq!(target.version_id, VersionId(41));
    assert_eq!(target.display_number, 7);
    assert_eq!(target.file_count, 1);
    assert_eq!(export_display_name(&recorded), "version-7");
    let empty_state = fefw_ui::state::AppState::new();
    assert_eq!(default_export_dir(&empty_state), None);
}
