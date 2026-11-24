//! Export target model and disabled production surface.
//!
//! No version is read and no export job is built or executed until WP02
//! exposes a facade export preview/command port.

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::state::history::HistorySubMode;
use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, card_panel, ui_button};

use super::list::{HistoryPortMissing, disabled_action};

/// Export reads an immutable committed version and never changes the working baseline.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ExportTarget {
    pub version_id: fefw_core::infra::history::version::VersionId,
    pub display_number: u32,
    pub file_count: usize,
}

/// Missing public port for a facade-owned export preview.
#[must_use]
pub fn export_port_request() -> HistoryPortMissing {
    HistoryPortMissing::Export
}

pub fn history_export_pane(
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
                            text(state.with(|s| s.t("history.export_title")))
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(state.with(|s| s.t("history.export_desc")))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        )
                        .child(
                            text(state.with(|s| s.t("history.export_no_baseline_change")))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(ui_button(
                    state.with(|s| s.t("action.cancel")),
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        sub_mode.set(HistorySubMode::List);
                    },
                )),
        )
        .child(card_panel(
            state.with(|s| s.t("history.export_title")),
            Some(state.with(|s| s.t("history.export_desc"))),
            view()
                .flex_col()
                .gap(px(8.0))
                .p(px(8.0))
                .child(
                    text(export_port_request().request().to_string())
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                )
                .child(disabled_action(
                    state.with(|s| s.t("history.generate_export")),
                    ButtonVariant::Primary,
                    ButtonSize::Sm,
                )),
        ))
}
