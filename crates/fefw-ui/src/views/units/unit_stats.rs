//! 9-Dimensional Gained Stats Editor with visual progress bars, bounded inputs, and presets.
//!
//! Follows NSH Design Guides:
//! - Clear separation of base values vs gained increments
//! - Bounded numeric inputs (0..=50) with stable-record batch publication
//! - God Mode and Base Reset presets with guarded modal confirmation

use fefw_core::app::workspace::{NumericField, OpaqueRecordId, UnitStat};
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, NumberInputProps, card_panel,
    confirm_dialog, ui_button, ui_number_input,
};
use crate::views::number_input_labels;

/// Renders the 9-dimensional gained battle stats panel for `unit_idx`.
pub fn render_unit_stats(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    unit_idx: usize,
    compact: bool,
) -> impl IntoElement {
    let confirm_reset_open = signal(false);
    let record_id = state.with(|s| s.unit_record_id(unit_idx));
    let stat_fields = [
        UnitStat::HpGained,
        UnitStat::Strength,
        UnitStat::Magic,
        UnitStat::Dexterity,
        UnitStat::Speed,
        UnitStat::Luck,
        UnitStat::Defense,
        UnitStat::Resistance,
        UnitStat::Charm,
    ];

    let initial_stats = state.with(|s| {
        s.save_file
            .as_ref()
            .and_then(|f| f.unit_at(unit_idx).ok())
            .map(|u| u.stats.to_array())
            .unwrap_or([0i16; 9])
    });

    let stat_signals = [
        signal(initial_stats[0]), // HP
        signal(initial_stats[1]), // Str
        signal(initial_stats[2]), // Mag
        signal(initial_stats[3]), // Dex
        signal(initial_stats[4]), // Spd
        signal(initial_stats[5]), // Lck
        signal(initial_stats[6]), // Def
        signal(initial_stats[7]), // Res
        signal(initial_stats[8]), // Cha
    ];

    let stat_labels = state.with(|s| {
        [
            ("HP", s.t("stats.hp")),
            ("Str", s.t("stats.str")),
            ("Mag", s.t("stats.mag")),
            ("Dex", s.t("stats.dex")),
            ("Spd", s.t("stats.spd")),
            ("Lck", s.t("stats.lck")),
            ("Def", s.t("stats.def")),
            ("Res", s.t("stats.res")),
            ("Cha", s.t("stats.cha")),
        ]
    });
    let number_labels = number_input_labels(state);

    let (stats_title, god_mode_lbl, reset_lbl, reset_dlg_title, reset_dlg_desc, cancel_lbl) = state
        .with(|s| {
            (
                s.t("units.stats_title"),
                s.t("units.stats_god_mode"),
                s.t("units.stats_reset_gained"),
                s.t("units.stats_reset_dialog_title"),
                s.t("units.stats_reset_dialog_desc"),
                s.t("action.cancel"),
            )
        });
    let columns = if compact { 3 } else { 2 };

    card_panel(
        stats_title,
        None::<String>,
        view()
            .flex_col()
            .gap(px(8.0))
            // 1. Stats Grid
            .child(
                view().grid().grid_cols(columns).gap(px(6.0)).children(
                    stat_labels
                        .iter()
                        .enumerate()
                        .map(|(stat_idx, (code, full_name))| {
                            let sig = stat_signals[stat_idx];
                            let stat = stat_fields[stat_idx];

                            view()
                                .flex_col()
                                .min_w(px(0.0))
                                .gap(px(4.0))
                                .p(px(5.0))
                                .rounded_md()
                                .bg(colors::BG_CARD_SUBTLE)
                                .border(px(1.0))
                                .border_color(colors::BORDER_SUBTLE)
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            text(*code)
                                                .w(px(28.0))
                                                .text_xs()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(colors::TEXT_ACCENT),
                                        )
                                        .child(
                                            text(full_name.clone())
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .truncate()
                                                .text_xs()
                                                .text_color(colors::TEXT_SECONDARY),
                                        ),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(6.0))
                                        .child(
                                            view()
                                                .flex_1()
                                                .min_w(px(24.0))
                                                .h(px(4.0))
                                                .bg(colors::BG_INPUT)
                                                .rounded_full()
                                                .child(
                                                    view()
                                                        .h_full()
                                                        .rounded_full()
                                                        .bg(colors::TEXT_ACCENT)
                                                        .w(move || {
                                                            let val = sig.get().clamp(0, 50) as f32;
                                                            relative(val / 50.0)
                                                        }),
                                                ),
                                        )
                                        .child(ui_number_input(
                                            NumberInputProps::new(
                                                sig,
                                                0i16,
                                                50i16,
                                                1i16,
                                                number_labels.clone(),
                                                move |new_val: i16| {
                                                    sig.set(new_val);
                                                    let success_message =
                                                        state.with(|s| s.t("units.stats_updated"));
                                                    publish_unit_stat_batch(
                                                        state,
                                                        status_text,
                                                        is_dirty,
                                                        record_id,
                                                        &[(stat, i64::from(new_val))],
                                                        &success_message,
                                                    );
                                                },
                                            )
                                            .accessibility_label(full_name.clone()),
                                        )),
                                )
                        }),
                ),
            )
            // 2. Presets Action Bar
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(px(8.0))
                    .pt(px(2.0))
                    .child(ui_button(
                        god_mode_lbl,
                        ButtonVariant::Primary,
                        ButtonSize::Sm,
                        move || {
                            let values = stat_fields.map(|stat| (stat, 50));
                            let success_message = state.with(|s| s.t("units.stats_all_max"));
                            if publish_unit_stat_batch(
                                state,
                                status_text,
                                is_dirty,
                                record_id,
                                &values,
                                &success_message,
                            ) {
                                for signal in &stat_signals {
                                    signal.set(50);
                                }
                            }
                        },
                    ))
                    .child(ui_button(
                        reset_lbl.clone(),
                        ButtonVariant::Danger,
                        ButtonSize::Sm,
                        move || {
                            confirm_reset_open.set(true);
                        },
                    )),
            )
            // Confirmation Dialog for Reset
            .child(confirm_dialog(
                confirm_reset_open,
                ConfirmDialogProps {
                    title: reset_dlg_title,
                    message: reset_dlg_desc,
                    variant: DialogVariant::Danger,
                    badge_text: state.with(|s| s.t("dialog.danger")),
                    confirm_text: reset_lbl,
                    cancel_text: cancel_lbl,
                },
                move || {
                    let values = stat_fields.map(|stat| (stat, 0));
                    let success_message = state.with(|s| s.t("units.stats_reset"));
                    if publish_unit_stat_batch(
                        state,
                        status_text,
                        is_dirty,
                        record_id,
                        &values,
                        &success_message,
                    ) {
                        for signal in &stat_signals {
                            signal.set(0);
                        }
                    }
                },
                move || {},
            )),
    )
}

fn publish_unit_stat_batch(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    record_id: Option<OpaqueRecordId>,
    values: &[(UnitStat, i64)],
    success_message: &str,
) -> bool {
    let result = state.with(|state| apply_unit_stat_batch(state, record_id, values));
    is_dirty.set(state.with(|state| state.is_dirty()));
    let succeeded = result.is_ok();
    status_text.set(Some(match result {
        Ok(()) => (success_message.to_string(), false),
        Err(error) => {
            tracing::warn!(%error, "failed to update gained stats");
            (state.with(|state| state.t("units.stats_edit_failed")), true)
        }
    }));
    succeeded
}

fn apply_unit_stat_batch(
    state: &mut AppState,
    record_id: Option<OpaqueRecordId>,
    values: &[(UnitStat, i64)],
) -> Result<(), String> {
    let Some(record_id) = record_id else {
        return Err(state.t("units.units_mutation_failed"));
    };
    let edits: Vec<_> = values
        .iter()
        .map(|&(stat, value)| (NumericField::UnitStat(stat), value))
        .collect();
    state
        .apply_record_numeric_edits(record_id, &edits)
        .map(|_| ())
        .map_err(|error| error.to_string())
}
