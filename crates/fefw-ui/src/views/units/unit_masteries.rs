//! Existing weapon and tactical mastery projection for the units inspector.
//!
//! A missing evidence profile keeps mastery entries read-only. Existing entries remain visible
//! with their derived rank, while no zero-valued entries or direct writer are fabricated.

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{BadgeVariant, card_panel, ui_badge, ui_readonly_state_with_localizer};
use crate::views::units::unit_growth::{unit_evidence_state, unit_readonly_copy};

/// Computes the rank letter and badge variant for a given EXP amount (0..=2560).
fn mastery_rank(exp: u16) -> (&'static str, BadgeVariant) {
    match exp {
        2560.. => ("S+", BadgeVariant::Success),
        2240..=2559 => ("S", BadgeVariant::Success),
        1920..=2239 => ("A+", BadgeVariant::Accent),
        1600..=1919 => ("A", BadgeVariant::Accent),
        1280..=1599 => ("B+", BadgeVariant::Info),
        960..=1279 => ("B", BadgeVariant::Info),
        640..=959 => ("C+", BadgeVariant::Default),
        320..=639 => ("C", BadgeVariant::Default),
        160..=319 => ("D+", BadgeVariant::Default),
        80..=159 => ("D", BadgeVariant::Default),
        _ => ("E", BadgeVariant::Default),
    }
}

/// Renders existing mastery entries without inventing a missing entry or exposing a writer.
#[allow(clippy::too_many_arguments)]
pub fn render_unit_masteries(
    state: Stored<AppState>,
    _status_text: Signal<Option<(String, bool)>>,
    _is_dirty: Signal<bool>,
    _drafts_revision: Signal<u64>,
    _inspector_rev: Signal<usize>,
    unit_idx: usize,
    _compact: bool,
) -> impl IntoElement {
    let values: Vec<u16> = state.with(|app| {
        app.save_file
            .as_ref()
            .and_then(|save| save.unit_at(unit_idx).ok())
            .map(|unit| unit.masteries.iter().map(|mastery| mastery.exp).collect())
            .unwrap_or_default()
    });
    let names = state.with(|app| {
        [
            app.t("masteries.swords_short"),
            app.t("masteries.lances_short"),
            app.t("masteries.axes_short"),
            app.t("masteries.bows_short"),
            app.t("masteries.brawling_short"),
            app.t("masteries.reason_short"),
            app.t("masteries.faith_short"),
            app.t("masteries.authority_short"),
            app.t("masteries.armor_short"),
            app.t("masteries.riding_short"),
            app.t("masteries.flying_short"),
            app.t("masteries.infantry_short"),
            app.t("masteries.tactics_short"),
        ]
    });
    let (title, description) = state.with(|app| {
        (
            app.t("units.masteries_title"),
            app.t("units.masteries_desc"),
        )
    });
    let read_only_state = state.with(|app| unit_evidence_state(app, "units.masteries_title"));
    let copy = state.with(|app| unit_readonly_copy(app, &read_only_state));
    let state_row =
        ui_readonly_state_with_localizer(read_only_state, copy.labels, Some(copy.localizer));
    let rows = values.into_iter().enumerate().map(|(index, exp)| {
        let label = names
            .get(index)
            .cloned()
            .unwrap_or_else(|| format!("Mastery #{index}"));
        view()
            .flex_row()
            .items_center()
            .min_w(px(0.0))
            .gap(px(4.0))
            .px(px(6.0))
            .py(px(4.0))
            .rounded_md()
            .bg(colors::BG_CARD_SUBTLE)
            .border(px(1.0))
            .border_color(colors::BORDER_SUBTLE)
            .child(
                text(label)
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::TEXT_PRIMARY),
            )
            .child(ui_badge(
                move || mastery_rank(exp).0,
                move || mastery_rank(exp).1,
            ))
            .child(
                text(exp.to_string())
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(colors::TEXT_PRIMARY),
            )
            .into_element()
    });

    card_panel(
        title,
        Some(description),
        view()
            .flex_col()
            .gap(px(8.0))
            .child(state_row)
            .child(view().grid().grid_cols(2).gap(px(6.0)).children(rows)),
    )
}
