//! Contract tests for WP03's presentation-only shared UI models.

use std::cell::Cell;

use fefw_ui::ui::{
    ActionError, ActionErrorKind, ActionRecovery, ActionRequestId, CandidateAvailability,
    CandidateUnknownReason, CatalogCandidate, CatalogPickerModel, CatalogPickerStatus,
    CatalogQueryError, CatalogSearchOutcome, CatalogSearchResult, CatalogSnapshotId,
    PickerCloseReason, PickerEvent, PickerFocus, PickerKey, PickerRequest, PickerRequestId,
    PickerTriggerId, QueryGeneration, ReadOnlyReason, ReadOnlyState, StaleAction, StaleReason,
    ValidationAction, ValidationReason, project_cached,
};

fn request(snapshot: u64) -> PickerRequest<String, u32> {
    PickerRequest::new(
        PickerRequestId::new(7),
        "session-a".to_owned(),
        42,
        CatalogSnapshotId::new(snapshot),
    )
}

fn candidate(id: u32, availability: CandidateAvailability) -> CatalogCandidate<u32> {
    CatalogCandidate::new(id, format!("item-{id}"), format!("Item {id}"), availability)
}

fn ready_result(
    snapshot: u64,
    candidates: Vec<CatalogCandidate<u32>>,
) -> CatalogSearchOutcome<u32> {
    CatalogSearchOutcome::Ready(CatalogSearchResult {
        snapshot: CatalogSnapshotId::new(snapshot),
        directory_size: candidates.len(),
        total_matches: candidates.len(),
        candidates,
    })
}

#[test]
fn picker_distinguishes_loading_empty_failure_unknown_and_disabled_candidates() {
    let mut picker = CatalogPickerModel::open(request(11), PickerTriggerId::new(99));
    assert!(matches!(
        picker.status(),
        CatalogPickerStatus::Loading {
            generation: QueryGeneration(0)
        }
    ));

    let query = picker.begin_query("item");
    assert!(matches!(
        picker.status(),
        CatalogPickerStatus::Loading { .. }
    ));
    assert!(picker.apply_search_outcome(
        &query,
        ready_result(
            11,
            vec![
                candidate(1, CandidateAvailability::Available),
                candidate(2, CandidateAvailability::Disabled),
                candidate(
                    3,
                    CandidateAvailability::Unknown(CandidateUnknownReason::MissingMetadata),
                ),
            ],
        ),
    ));
    assert!(matches!(picker.status(), CatalogPickerStatus::Ready { .. }));
    assert_eq!(picker.directory_size(), 3);

    assert!(matches!(
        picker.handle_key(PickerKey::Down),
        PickerEvent::Highlighted(Some(0))
    ));
    assert!(matches!(
        picker.handle_key(PickerKey::Down),
        PickerEvent::Highlighted(Some(1))
    ));
    assert!(matches!(
        picker.handle_key(PickerKey::Enter),
        PickerEvent::CandidateUnavailable {
            id: 2,
            availability: CandidateAvailability::Disabled
        }
    ));
    assert!(picker.selected().is_none());

    let empty_query = picker.begin_query("missing");
    let mut no_match_result = ready_result(11, Vec::new());
    if let CatalogSearchOutcome::Ready(result) = &mut no_match_result {
        result.directory_size = 3;
    }
    assert!(picker.apply_search_outcome(&empty_query, no_match_result));
    assert!(matches!(picker.status(), CatalogPickerStatus::Empty));
    assert_eq!(picker.directory_size(), 3);

    let failed_query = picker.begin_query("failed");
    assert!(picker.apply_search_result(&failed_query, Err(CatalogQueryError::Unavailable)));
    assert!(matches!(
        picker.status(),
        CatalogPickerStatus::Failed {
            error: CatalogQueryError::Unavailable
        }
    ));

    let unknown_query = picker.begin_query("unknown");
    assert!(picker.apply_search_outcome(
        &unknown_query,
        CatalogSearchOutcome::Unknown {
            snapshot: CatalogSnapshotId::new(11),
            reason: CandidateUnknownReason::UnknownVersion,
        },
    ));
    assert!(matches!(
        picker.status(),
        CatalogPickerStatus::Unknown {
            reason: CandidateUnknownReason::UnknownVersion
        }
    ));
}

#[test]
fn picker_keyboard_requires_explicit_primary_action_and_returns_trigger_on_escape() {
    let mut picker = CatalogPickerModel::open(request(12), PickerTriggerId::new(123));
    let query = picker.begin_query("");
    assert!(picker.apply_search_outcome(
        &query,
        ready_result(12, vec![candidate(7, CandidateAvailability::Available)]),
    ));

    assert_eq!(picker.focus(), PickerFocus::Search);
    assert!(matches!(
        picker.handle_key(PickerKey::Down),
        PickerEvent::Highlighted(Some(0))
    ));
    assert!(matches!(
        picker.handle_key(PickerKey::Enter),
        PickerEvent::CandidateChosen(7)
    ));
    assert_eq!(picker.selected(), Some(&7));
    assert!(matches!(
        picker.handle_key(PickerKey::Tab),
        PickerEvent::FocusChanged(PickerFocus::PrimaryAction)
    ));
    let event = picker.handle_key(PickerKey::Enter);
    let PickerEvent::Confirmed(confirmation) = event else {
        panic!("Enter on the primary action must confirm the selected candidate")
    };
    assert_eq!(confirmation.candidate, 7);
    assert_eq!(confirmation.catalog_snapshot, CatalogSnapshotId::new(12));

    let mut cancelled = CatalogPickerModel::open(request(12), PickerTriggerId::new(123));
    let query = cancelled.begin_query("");
    assert!(cancelled.apply_search_outcome(
        &query,
        ready_result(12, vec![candidate(1, CandidateAvailability::Available)]),
    ));
    let PickerEvent::Dismissed(dismissal) = cancelled.handle_key(PickerKey::Escape) else {
        panic!("Escape must close the picker")
    };
    assert_eq!(dismissal.trigger, PickerTriggerId::new(123));
    assert_eq!(dismissal.reason, PickerCloseReason::Escape);
    assert!(!cancelled.is_open());
}

#[test]
fn picker_discards_old_query_and_context_results() {
    let mut picker = CatalogPickerModel::open(request(22), PickerTriggerId::new(1));
    let old_query = picker.begin_query("old");
    let new_query = picker.begin_query("new");

    assert!(!picker.apply_search_outcome(
        &old_query,
        ready_result(22, vec![candidate(1, CandidateAvailability::Available)]),
    ));
    assert!(matches!(
        picker.status(),
        CatalogPickerStatus::Loading { .. }
    ));
    assert!(!picker.apply_search_outcome(
        &new_query,
        ready_result(99, vec![candidate(2, CandidateAvailability::Available)]),
    ));
    assert!(matches!(
        picker.status(),
        CatalogPickerStatus::Loading { .. }
    ));

    let current = request(22);
    assert!(picker.accepts_request(&current));
    let changed = PickerRequest::new(
        PickerRequestId::new(8),
        "session-b".to_owned(),
        42,
        CatalogSnapshotId::new(22),
    );
    let dismissal = picker
        .dismiss_if_stale(&changed)
        .expect("stale target closes picker");
    assert_eq!(dismissal.reason, PickerCloseReason::StaleRequest);
    assert_eq!(dismissal.trigger, PickerTriggerId::new(1));
}

#[test]
fn readonly_and_action_errors_keep_typed_recovery_and_drafts() {
    let state = ReadOnlyState::ReadOnly {
        reason: ReadOnlyReason::Capability {
            action: "Set HP".to_owned(),
            subject: "Unit 7".to_owned(),
        },
    };
    assert!(state.is_blocked());
    assert_eq!(state.title(), "Read-only");
    assert!(state.detail().contains("Set HP"));

    let stale = ActionError::Stale(StaleAction {
        reason: StaleReason::RevisionConflict,
        request_id: ActionRequestId::new(4),
        expected_revision: Some(8),
        actual_revision: Some(9),
    });
    assert_eq!(stale.kind(), ActionErrorKind::Stale);
    assert_eq!(stale.recovery(), ActionRecovery::Refresh);
    assert!(stale.preserves_draft());

    let validation = ActionError::Validation(ValidationAction {
        field: "Level".to_owned(),
        raw_input: "999".to_owned(),
        reason: ValidationReason::OutOfRange {
            minimum: "1".to_owned(),
            maximum: "99".to_owned(),
        },
    });
    assert_eq!(validation.recovery(), ActionRecovery::KeepDraft);
    assert!(validation.detail().contains("Level"));
    assert!(validation.preserves_draft());
}

#[test]
fn cached_projection_reuses_dense_rows_when_only_page_changes() {
    let cache = std::cell::RefCell::new(None);
    let calls = Cell::new(0);
    let first = project_cached(&cache, ("all", 50_u16), || {
        calls.set(calls.get() + 1);
        vec![1, 2, 3]
    });
    let second = project_cached(&cache, ("all", 50_u16), || {
        calls.set(calls.get() + 1);
        vec![4, 5, 6]
    });
    assert_eq!(first, second);
    assert_eq!(calls.get(), 1);
}
