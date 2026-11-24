//! Gained-stat projection for the units inspector.
//!
//! The first units slice only presents observed gained values. WP01 evidence and a WP02
//! capability admission are required before a numeric writer can be mounted, so this leaf keeps
//! the old render entry point while exposing no direct mutation path.

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, card_panel_with_action, ui_button, ui_readonly_state_with_localizer,
};
use crate::views::units::unit_growth::{unit_evidence_state, unit_readonly_copy};

/// Renders the nine gained statistics as an evidence-gated read-only grid.
#[allow(clippy::too_many_arguments)]
pub fn render_unit_stats(
    state: Stored<AppState>,
    _status_text: Signal<Option<(String, bool)>>,
    _is_dirty: Signal<bool>,
    _drafts_revision: Signal<u64>,
    _inspector_rev: Signal<usize>,
    unit_idx: usize,
    _compact: bool,
) -> impl IntoElement {
    render_growth_card(state, unit_idx)
}

/// Renders the growth card for the merged overview-and-growth section.
///
/// Keeping this entry signal-free lets the overview compose the strip and the nine-stat grid
/// without inventing inspector state that only the section router owns.
pub(crate) fn render_growth_card(state: Stored<AppState>, unit_idx: usize) -> impl IntoElement {
    let values = state.with(|app| {
        app.save_file
            .as_ref()
            .and_then(|save| save.unit_at(unit_idx).ok())
            .map(|unit| unit.stats.to_array())
            .unwrap_or([0; 9])
    });
    let (title, description, presets_lbl) = state.with(|app| {
        (
            app.t("units.stats_title"),
            app.t("units.stats_desc"),
            app.t("units.stats_presets"),
        )
    });
    let labels = state.with(|app| {
        [
            app.t("stats.hp"),
            app.t("stats.str"),
            app.t("stats.mag"),
            app.t("stats.dex"),
            app.t("stats.spd"),
            app.t("stats.lck"),
            app.t("stats.def"),
            app.t("stats.res"),
            app.t("stats.cha"),
        ]
    });
    let read_only_state = state.with(|app| unit_evidence_state(app, "units.stats_title"));
    let copy = state.with(|app| unit_readonly_copy(app, &read_only_state));
    let field_help = state.with(|app| {
        if read_only_state.is_blocked() {
            app.t("units.growth_help_read_only")
        } else {
            app.t("units.growth_help_editable")
        }
    });
    let state_row =
        ui_readonly_state_with_localizer(read_only_state, copy.labels, Some(copy.localizer));

    let header_actions = view().child(
        ui_button(presets_lbl, ButtonVariant::Ghost, ButtonSize::Sm, || {})
            .disabled(true)
            .accessibility_label("Growth preset disabled: numeric writer is gated"),
    );

    card_panel_with_action(
        title,
        Some(description),
        header_actions,
        view().flex_col().gap(px(10.0)).child(state_row).child(
            view()
                .grid()
                .grid_cols(3)
                .gap(px(12.0))
                .children(labels.into_iter().zip(values).map(|(label, value)| {
                    view()
                        .flex_col()
                        .gap(px(4.0))
                        .child(text(label).text_xs().text_color(colors::TEXT_SECONDARY))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .w_full()
                                .px(px(10.0))
                                .py(px(8.0))
                                .rounded_md()
                                .border(px(1.0))
                                .border_color(colors::BORDER_DEFAULT)
                                .bg(colors::BG_INPUT)
                                .child(
                                    text(value.to_string())
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors::TEXT_PRIMARY),
                                ),
                        )
                        .child(
                            text(field_help.clone())
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        )
                })),
        ),
    )
}
