//! Weapon and tactical masteries panel with rank badges and stable-record EXP batches.
//!
//! Follows NSH Design Guides:
//! - Visual rank badge progression from E (0) to S+ (2560 Max)
//! - Bounded numeric editing with confirmation after publication
//! - One-click Max actions that update only existing mastery entries

use fefw_core::app::workspace::{NumericField, OpaqueRecordId};
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, NumberInputProps, card_panel, ui_badge, ui_button,
    ui_number_input,
};
use crate::views::number_input_labels;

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

/// Renders the weapon and movement masteries panel for `unit_idx`.
pub fn render_unit_masteries(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    unit_idx: usize,
    compact: bool,
) -> impl IntoElement {
    let record_id = state.with(|s| s.unit_record_id(unit_idx));
    let initial_masteries: Vec<u16> = state.with(|s| {
        let masteries = s
            .save_file
            .as_ref()
            .and_then(|f| f.unit_at(unit_idx).ok())
            .map(|u| u.masteries)
            .unwrap_or_default();
        masteries.into_iter().map(|mastery| mastery.exp).collect()
    });

    let exp_signals: Vec<Signal<u16>> = initial_masteries.into_iter().map(signal).collect();

    let mastery_names = state.with(|s| {
        [
            s.t("masteries.swords"),
            s.t("masteries.lances"),
            s.t("masteries.axes"),
            s.t("masteries.bows"),
            s.t("masteries.brawling"),
            s.t("masteries.reason"),
            s.t("masteries.faith"),
            s.t("masteries.authority"),
            s.t("masteries.armor"),
            s.t("masteries.riding"),
            s.t("masteries.flying"),
            s.t("masteries.infantry"),
            s.t("masteries.tactics"),
        ]
    });

    // The row already names the value as experience EXP, so a per-field suffix only repeats it.
    let (title_text, masteries_desc, max_all_text, max_label) = state.with(|s| {
        (
            s.t("units.masteries_title"),
            s.t("units.masteries_desc"),
            s.t("units.masteries_max_all"),
            s.t("units.mastery_max_button"),
        )
    });
    let number_labels = number_input_labels(state);

    let mastery_count = exp_signals.len().min(mastery_names.len());
    let visible_exp_signals = exp_signals[..mastery_count].to_vec();
    let all_exp_sigs = visible_exp_signals.clone();
    let has_masteries = mastery_count > 0;
    // Two columns keep each category name readable beside its value; four squeezed the name
    // away and left unlabelled numbers.
    let _ = compact;
    let columns: u16 = 2;

    card_panel(
        title_text,
        Some(masteries_desc),
        view()
            .flex_col()
            .gap(px(8.0))
            .child(
                view().grid().grid_cols(columns).gap(px(6.0)).children(
                    visible_exp_signals
                        .into_iter()
                        .enumerate()
                        .map(|(entry_idx, exp_sig)| {
                            let name = mastery_names[entry_idx].clone();

                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .min_w(px(0.0))
                                .gap(px(6.0))
                                .px(px(5.0))
                                .py(px(2.0))
                                .rounded_md()
                                .bg(colors::BG_CARD_SUBTLE)
                                .border(px(1.0))
                                .border_color(colors::BORDER_SUBTLE)
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .items_center()
                                        .gap(px(4.0))
                                        .child(
                                            text(name.clone())
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .truncate()
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(colors::TEXT_PRIMARY),
                                        )
                                        .child(ui_badge(
                                            move || mastery_rank(exp_sig.get()).0,
                                            mastery_rank(exp_sig.get()).1,
                                        )),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(4.0))
                                        .child(ui_number_input(
                                            NumberInputProps::new(
                                                exp_sig,
                                                0u16,
                                                2560u16,
                                                50u16,
                                                number_labels.clone(),
                                                move |new_exp: u16| {
                                                    let success_message = state
                                                        .with(|s| s.t("units.mastery_updated"));
                                                    let succeeded = publish_unit_mastery_batch(
                                                        state,
                                                        status_text,
                                                        is_dirty,
                                                        record_id,
                                                        &[(entry_idx, i64::from(new_exp))],
                                                        &success_message,
                                                    );
                                                    if succeeded {
                                                        exp_sig.set(new_exp);
                                                    } else {
                                                        let confirmed = state.with(|s| {
                                                            s.save_file
                                                                .as_ref()
                                                                .and_then(|save| {
                                                                    save.unit_at(unit_idx).ok()
                                                                })
                                                                .and_then(|unit| {
                                                                    unit.masteries
                                                                        .get(entry_idx)
                                                                        .map(|mastery| mastery.exp)
                                                                })
                                                                .unwrap_or_default()
                                                        });
                                                        exp_sig.set(confirmed);
                                                    }
                                                },
                                            )
                                            .accessibility_label(name.clone())
                                            .compact(),
                                        ))
                                        .child(ui_button(
                                            max_label.clone(),
                                            ButtonVariant::Secondary,
                                            ButtonSize::Sm,
                                            move || {
                                                let success_message =
                                                    state.with(|s| s.t("units.mastery_max"));
                                                if publish_unit_mastery_batch(
                                                    state,
                                                    status_text,
                                                    is_dirty,
                                                    record_id,
                                                    &[(entry_idx, 2560)],
                                                    &success_message,
                                                ) {
                                                    exp_sig.set(2560);
                                                }
                                            },
                                        )),
                                )
                        }),
                ),
            )
            .child(when(
                move || has_masteries,
                move || {
                    let button_text = max_all_text.clone();
                    let mastery_signals = all_exp_sigs.clone();
                    view().flex_row().justify_end().pt(px(2.0)).child(ui_button(
                        button_text,
                        ButtonVariant::Primary,
                        ButtonSize::Sm,
                        move || {
                            let edits: Vec<(usize, i64)> = (0..mastery_signals.len())
                                .map(|entry_idx| (entry_idx, 2560))
                                .collect();
                            let success_message = state.with(|s| s.t("units.masteries_all_max"));
                            if publish_unit_mastery_batch(
                                state,
                                status_text,
                                is_dirty,
                                record_id,
                                &edits,
                                &success_message,
                            ) {
                                for signal in &mastery_signals {
                                    signal.set(2560);
                                }
                            }
                        },
                    ))
                },
            )),
    )
}

fn publish_unit_mastery_batch(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    record_id: Option<OpaqueRecordId>,
    values: &[(usize, i64)],
    success_message: &str,
) -> bool {
    let result = state.with(|state| apply_unit_mastery_batch(state, record_id, values));
    is_dirty.set(state.with(|state| state.is_dirty()));
    let succeeded = result.is_ok();
    status_text.set(Some(match result {
        Ok(()) => (success_message.to_string(), false),
        Err(error) => {
            tracing::warn!(%error, "failed to update mastery");
            (
                state.with(|state| state.t("units.mastery_edit_failed")),
                true,
            )
        }
    }));
    succeeded
}

fn apply_unit_mastery_batch(
    state: &mut AppState,
    record_id: Option<OpaqueRecordId>,
    values: &[(usize, i64)],
) -> Result<(), String> {
    let Some(record_id) = record_id else {
        return Err(state.t("units.units_mutation_failed"));
    };
    let edits: Vec<_> = values
        .iter()
        .map(|&(entry_idx, exp)| (NumericField::UnitMastery(entry_idx), exp))
        .collect();
    state
        .apply_record_numeric_edits(record_id, &edits)
        .map(|_| ())
        .map_err(|error| error.to_string())
}
