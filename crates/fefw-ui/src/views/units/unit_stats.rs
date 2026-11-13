//! 9-Dimensional Gained Stats Editor with visual progress bars, bounded inputs, and presets.
//!
//! Follows NSH Design Guides:
//! - Clear separation of base values vs gained increments
//! - Bounded numeric inputs (0..=50) for each stat with immediate CQRS command dispatch
//! - God Mode and Base Reset presets with guarded modal confirmation

use fefw_core::app::commands::SetUnitStatsCommand;
use fefw_core::domain::unit::UnitStats;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, card_panel, confirm_dialog,
    ui_button, ui_number_input,
};

/// Renders the 9-dimensional gained battle stats panel for `unit_idx`.
pub fn render_unit_stats(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    unit_idx: usize,
) -> impl IntoElement {
    let confirm_reset_open = signal(false);

    let initial_stats = state.with(|s| {
        s.save_file
            .as_ref()
            .and_then(|f| f.units().ok())
            .and_then(|u| u.get(unit_idx).map(|unit| unit.stats.to_array()))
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

    card_panel(
        stats_title,
        Some(stats_desc),
        view()
            .flex_col()
            .gap(px(12.0))
            // 1. Stats Grid
            .child(
                view()
                    .flex_col()
                    .gap(px(8.0))
                    .children(stat_labels.iter().enumerate().map(
                        |(stat_idx, (code, full_name))| {
                            let sig = stat_signals[stat_idx];

                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .p(px(6.0))
                                .rounded_md()
                                .bg(colors::BG_CARD_SUBTLE)
                                .border(px(1.0))
                                .border_color(colors::BORDER_SUBTLE)
                                // Stat Name
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            text(*code)
                                                .w(px(32.0))
                                                .text_xs()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(colors::TEXT_ACCENT),
                                        )
                                        .child(
                                            text(full_name.clone())
                                                .text_xs()
                                                .text_color(colors::TEXT_SECONDARY),
                                        ),
                                )
                                // Center Progress Bar
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            view()
                                                .w(px(120.0))
                                                .h(px(6.0))
                                                .bg(colors::BG_INPUT)
                                                .rounded_full()
                                                .child(
                                                    view()
                                                        .h_full()
                                                        .rounded_full()
                                                        .bg(colors::TEXT_ACCENT)
                                                        .w(move || {
                                                            let val = sig.get().clamp(0, 50) as f32;
                                                            px((val / 50.0) * 120.0)
                                                        }),
                                                ),
                                        )
                                        .child(
                                            text(move || format!("{}/50", sig.get()))
                                                .w(px(40.0))
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(colors::TEXT_MUTED),
                                        ),
                                )
                                // Right NumberInput
                                .child(ui_number_input(
                                    sig,
                                    0i16,
                                    50i16,
                                    1i16,
                                    None,
                                    None,
                                    move |new_val: i16| {
                                        sig.set(new_val);
                                        state.with(|s| {
                                            let mut stats = s
                                                .save_file
                                                .as_ref()
                                                .and_then(|f| f.units().ok())
                                                .and_then(|u| {
                                                    u.get(unit_idx).map(|unit| unit.stats)
                                                })
                                                .unwrap_or_default();

                                            let mut stats_arr = stats.to_array();
                                            stats_arr[stat_idx] = new_val;
                                            stats = UnitStats::from_slice(&stats_arr);

                                            let cmd = SetUnitStatsCommand::new(unit_idx, stats);
                                            let _ = s.dispatch_command(Box::new(cmd));
                                            status_text.set(s.status_message.clone());
                                        });
                                    },
                                ))
                        },
                    )),
            )
            // 2. Presets Action Bar
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(px(8.0))
                    .pt(px(6.0))
                    .child(ui_button(
                        god_mode_lbl,
                        ButtonVariant::Primary,
                        ButtonSize::Sm,
                        move || {
                            for sig in &stat_signals {
                                sig.set(50);
                            }
                            state.with(|s| {
                                let cmd = SetUnitStatsCommand::new(unit_idx, UnitStats::all(50));
                                let _ = s.dispatch_command(Box::new(cmd));
                                status_text.set(s.status_message.clone());
                            });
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
                    confirm_text: reset_lbl,
                    cancel_text: cancel_lbl,
                },
                move || {
                    for sig in &stat_signals {
                        sig.set(0);
                    }
                    state.with(|s| {
                        let cmd = SetUnitStatsCommand::new(unit_idx, UnitStats::all(0));
                        let _ = s.dispatch_command(Box::new(cmd));
                        status_text.set(s.status_message.clone());
                    });
                },
                move || {},
            )),
    )
}
