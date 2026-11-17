//! 9-Dimensional Gained Stats Editor with visual progress bars, bounded inputs, and presets.
//!
//! Follows NSH Design Guides:
//! - Clear separation of base values vs gained increments
//! - Bounded numeric inputs (0..=50) with stable-record batch publication
//! - God Mode and Base Reset presets with guarded modal confirmation

use fefw_core::app::workspace::{FieldId, NumericField, OpaqueRecordId, UnitStat};
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, NumberInputProps, card_panel,
    confirm_dialog, ui_button, ui_number_input,
};
use crate::views::number_input_labels;
use crate::views::units::{unit_draft_callback, unit_draft_key};

/// Stable draft field ids for the nine stats, in `UnitStat::to_array` order.
fn stat_draft_field_id(index: usize) -> &'static str {
    const IDS: [&str; 9] = [
        "unit.stat.hp",
        "unit.stat.str",
        "unit.stat.mag",
        "unit.stat.dex",
        "unit.stat.spd",
        "unit.stat.lck",
        "unit.stat.def",
        "unit.stat.res",
        "unit.stat.cha",
    ];
    IDS[index]
}

/// Renders the 9-dimensional gained battle stats panel for `unit_idx`.
pub fn render_unit_stats(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    inspector_rev: Signal<usize>,
    unit_idx: usize,
    _compact: bool,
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

    // Full names identify the field for assistive technology; the compact grid shows the
    // short form so English labels never clip in a third-width cell.
    let stat_labels = state.with(|s| {
        [
            s.t("stats.hp"),
            s.t("stats.str"),
            s.t("stats.mag"),
            s.t("stats.dex"),
            s.t("stats.spd"),
            s.t("stats.lck"),
            s.t("stats.def"),
            s.t("stats.res"),
            s.t("stats.cha"),
        ]
    });
    let stat_short_labels = state.with(|s| {
        [
            s.t("stats.hp_short"),
            s.t("stats.str_short"),
            s.t("stats.mag_short"),
            s.t("stats.dex_short"),
            s.t("stats.spd_short"),
            s.t("stats.lck_short"),
            s.t("stats.def_short"),
            s.t("stats.res_short"),
            s.t("stats.cha_short"),
        ]
    });
    let number_labels = number_input_labels(state);

    let (
        stats_title,
        stats_desc,
        god_mode_lbl,
        reset_lbl,
        reset_dlg_title,
        reset_dlg_desc,
        cancel_lbl,
    ) = state.with(|s| {
        (
            s.t("units.stats_title"),
            s.t("units.stats_desc"),
            s.t("units.stats_god_mode"),
            s.t("units.stats_reset_gained"),
            s.t("units.stats_reset_dialog_title"),
            s.t("units.stats_reset_dialog_desc"),
            s.t("action.cancel"),
        )
    });
    // Three columns of short rows: nine stats fit in three compact rows.
    let columns = 3;

    card_panel(
        stats_title,
        Some(stats_desc),
        view()
            .flex_col()
            .gap(px(8.0))
            // 1. Stats Grid
            .child(view().grid().grid_cols(columns).gap(px(6.0)).children(
                stat_labels.iter().enumerate().map(|(stat_idx, full_name)| {
                    let sig = stat_signals[stat_idx];
                    let stat = stat_fields[stat_idx];
                    let draft_key = unit_draft_key(state, record_id, &format!("stat.{stat_idx}"));
                    let draft = draft_key.as_ref().and_then(|key| {
                        state.with(|s| {
                            s.drafts
                                .get(key)
                                .map(|draft| SharedString::from(draft.raw_text.clone()))
                        })
                    });

                    // One compact row per stat: the localized name on the left, the value
                    // control on the right. Only the name is shown: the abbreviation adds
                    // no information beside it, and dropping it keeps the localized name
                    // from truncating in a third-width cell. The progress bar is gone
                    // because the number already states the value.
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .min_w(px(0.0))
                        .gap(px(4.0))
                        .px(px(5.0))
                        .py(px(2.0))
                        .rounded_sm()
                        .bg(colors::BG_CARD_SUBTLE)
                        .child(
                            view()
                                .flex_row()
                                .flex_1()
                                .min_w(px(0.0))
                                .items_center()
                                .gap(px(4.0))
                                .child(
                                    text(stat_short_labels[stat_idx].clone())
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .truncate()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors::TEXT_SECONDARY),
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
                                    let success_message =
                                        state.with(|s| s.t("units.stats_updated"));
                                    let succeeded = publish_unit_stat_batch(
                                        state,
                                        status_text,
                                        is_dirty,
                                        record_id,
                                        &[(stat, i64::from(new_val))],
                                        &success_message,
                                    );
                                    if succeeded {
                                        sig.set(new_val);
                                    } else {
                                        let confirmed = state.with(|s| {
                                            s.save_file
                                                .as_ref()
                                                .and_then(|save| save.unit_at(unit_idx).ok())
                                                .map(|unit| unit.stats.to_array()[stat_idx])
                                                .unwrap_or_default()
                                        });
                                        sig.set(confirmed);
                                    }
                                    succeeded
                                },
                            )
                            .compact()
                            .accessibility_label(full_name.clone())
                            .initial_draft(draft)
                            .on_draft(unit_draft_callback(
                                state,
                                is_dirty,
                                drafts_revision,
                                draft_key,
                                record_id,
                                stat_draft_field_id(stat_idx),
                            )),
                        ))
                }),
            ))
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
                                clear_stat_drafts(state, record_id);
                                is_dirty.set(state.with(|s| s.is_dirty()));
                                drafts_revision.update(|revision| {
                                    *revision = revision.wrapping_add(1);
                                });
                                for signal in &stat_signals {
                                    signal.set(50);
                                }
                                inspector_rev.update(|revision| {
                                    *revision = revision.wrapping_add(1);
                                });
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
                        clear_stat_drafts(state, record_id);
                        is_dirty.set(state.with(|s| s.is_dirty()));
                        drafts_revision.update(|revision| {
                            *revision = revision.wrapping_add(1);
                        });
                        for signal in &stat_signals {
                            signal.set(0);
                        }
                        inspector_rev.update(|revision| {
                            *revision = revision.wrapping_add(1);
                        });
                    }
                },
                move || {},
            )),
    )
}

/// Batch presets replace every stat, so any restored per-stat draft is stale afterwards.
fn clear_stat_drafts(state: Stored<AppState>, record_id: Option<OpaqueRecordId>) {
    let Some(record_id) = record_id else {
        return;
    };
    state.with(|s| {
        let Some(file_id) = s.current_file_id else {
            return;
        };
        for index in 0..9 {
            s.drafts.remove_field(
                file_id,
                &FieldId::new(stat_draft_field_id(index)),
                Some(record_id),
            );
        }
    });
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
