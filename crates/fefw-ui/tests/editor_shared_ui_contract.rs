//! Contract tests for the presentation-only shared UI models.

use std::cell::Cell;

use fefw_ui::ui::{
    ActionError, ActionErrorKind, ActionRecovery, ActionRequestId, ReadOnlyReason, ReadOnlyState,
    StaleAction, StaleReason, ValidationAction, ValidationReason, project_cached,
};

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
