//! History restore guards and disabled production surface.
//!
//! Dirty/draft guards remain visible, but no version is read and no restore is
//! executed until WP02 exposes the facade preview/command port.

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::state::history::HistorySubMode;
use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, card_panel, ui_button};

use super::list::{HistoryPortMissing, disabled_action};

/// Preconditions collected before a full-directory restore is allowed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RestoreGuard {
    pub workspace_dirty: bool,
    pub draft_count: usize,
    pub pending_count: usize,
    pub busy: bool,
}

impl RestoreGuard {
    /// A draft in any file blocks restore, even when the selected file is clean.
    #[must_use]
    pub fn blocks_restore(&self) -> bool {
        self.workspace_dirty || self.draft_count > 0 || self.pending_count > 0 || self.busy
    }

    pub fn rejection_reason(&self) -> Option<RestoreBlockedReason> {
        if self.busy {
            Some(RestoreBlockedReason::Busy)
        } else if self.draft_count > 0 {
            Some(RestoreBlockedReason::Drafts)
        } else if self.pending_count > 0 || self.workspace_dirty {
            Some(RestoreBlockedReason::PendingChanges)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RestoreBlockedReason {
    Busy,
    Drafts,
    PendingChanges,
}

/// Missing public port needed for the preview to be driven by WP02/facade.
#[must_use]
pub fn restore_port_request() -> HistoryPortMissing {
    HistoryPortMissing::Restore
}

/// Stable identity of the version a restore confirmation would affect.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RestoreTarget {
    pub version_id: fefw_core::infra::history::version::VersionId,
    pub display_number: u32,
    pub file_count: usize,
}

pub fn history_restore_pane(
    state: Stored<AppState>,
    _status_text: Signal<Option<(String, bool)>>,
    sub_mode: Signal<HistorySubMode>,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(16.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    view()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            text(state.with(|s| s.t("history.restore_title")))
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(state.with(|s| s.t("history.restore_desc")))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(ui_button(
                            state.with(|s| s.t("action.cancel")),
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || {
                                sub_mode.set(HistorySubMode::List);
                            },
                        )),
                ),
        )
        // Warning Banner
        .child(
            view()
                .flex_row()
                .items_center()
                .p(px(12.0))
                .rounded_md()
                .bg(colors::BG_CARD_SUBTLE)
                .border(px(1.0))
                .border_color(colors::BORDER_DEFAULT)
                .child(
                    text(format!(
                        "⚠ {}",
                        state.with(|s| s.t("history.restore_warning"))
                    ))
                    .text_xs()
                    .text_color(colors::STATUS_WARNING),
                ),
        )
        // Guard and disabled production surface
        .child(dynamic(move || {
            let guard = state.with(|s| {
                let session = s.session.as_ref();
                RestoreGuard {
                    workspace_dirty: s.is_dirty(),
                    draft_count: s.drafts.drafts.len(),
                    pending_count: session
                        .map(|session| session.compute_pending_changes().len())
                        .unwrap_or(0),
                    busy: s.busy_operation.is_some(),
                }
            });
            let reason = match guard.rejection_reason() {
                Some(RestoreBlockedReason::Busy) => state.with(|s| s.t("status.operation_busy")),
                Some(RestoreBlockedReason::Drafts | RestoreBlockedReason::PendingChanges) => {
                    state.with(|s| s.t("history.restore_blocked_dirty"))
                }
                None => state.with(|s| s.t("history.notice")),
            };
            card_panel(
                state.with(|s| s.t("history.restore_title")),
                Some(reason),
                view()
                    .flex_col()
                    .gap(px(8.0))
                    .p(px(8.0))
                    .child(
                        text(restore_port_request().request().to_string())
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                    )
                    .child(disabled_action(
                        state.with(|s| s.t("history.confirm_restore")),
                        ButtonVariant::Danger,
                        ButtonSize::Sm,
                    )),
            )
            .into_element()
        }))
}
