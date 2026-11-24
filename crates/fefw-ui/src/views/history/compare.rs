//! History comparison model and disabled production surface.
//!
//! No version is read or compared until WP02 exposes a facade compare port.

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::state::history::HistorySubMode;
use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, card_panel, ui_button};

use super::list::{HistoryPortMissing, disabled_action};

/// A compare executed against the working tree is a different operation from a
/// historical VersionId-to-VersionId compare and must never reuse its result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HistoryCompareMode {
    Historical,
    WorkingTree,
}

/// Returns the missing facade request when a historical compare is attempted.
#[must_use]
pub fn compare_port_request(mode: HistoryCompareMode) -> Option<HistoryPortMissing> {
    match mode {
        HistoryCompareMode::Historical => Some(HistoryPortMissing::Compare),
        HistoryCompareMode::WorkingTree => None,
    }
}

pub fn history_compare_pane(
    state: Stored<AppState>,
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
                            text(state.with(|s| s.t("history.compare_title")))
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(state.with(|s| s.t("history.compare_desc")))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        )
                        .child(
                            text(state.with(|s| s.t("history.compare_historical_notice")))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(ui_button(
                    state.with(|s| s.t("history.back_to_versions")),
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        sub_mode.set(HistorySubMode::List);
                    },
                )),
        )
        .child(card_panel(
            state.with(|s| s.t("history.compare_unavailable")),
            Some(state.with(|s| s.t("history.compare_no_selection"))),
            view()
                .flex_col()
                .gap(px(8.0))
                .p(px(8.0))
                .child(
                    text(HistoryPortMissing::Compare.request().to_string())
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                )
                .child(disabled_action(
                    state.with(|s| s.t("history.compare")),
                    ButtonVariant::Ghost,
                    ButtonSize::Sm,
                )),
        ))
}
