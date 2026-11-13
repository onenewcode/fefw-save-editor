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

/// Renders the 9-dimensional gained battle stats panel.
pub fn render_unit_stats(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    selected_unit: Signal<usize>,
) -> impl IntoElement {
    let confirm_reset_open = signal(false);

    let stat_signals = [
        signal(0i16), // HP
        signal(0i16), // Str
        signal(0i16), // Mag
        signal(0i16), // Dex
        signal(0i16), // Spd
        signal(0i16), // Lck
        signal(0i16), // Def
        signal(0i16), // Res
        signal(0i16), // Cha
    ];

    let stat_labels = [
        ("HP", "HP Gained"),
        ("Str", "Strength"),
        ("Mag", "Magic"),
        ("Dex", "Dexterity"),
        ("Spd", "Speed"),
        ("Lck", "Luck"),
        ("Def", "Defense"),
        ("Res", "Resistance"),
        ("Cha", "Charm"),
    ];

    card_panel(
        "9 Gained Combat Attributes",
        Some("Modify level-up stat gains (0..50). Total = Base + Gained."),
        view()
            .flex_col()
            .gap(px(12.0))
            // 1. Stats Grid
            .child(
                view()
                    .flex_col()
                    .gap(px(8.0))
                    .children(stat_labels.iter().enumerate().map(|(stat_idx, (code, full_name))| {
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
                                        text(*full_name)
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
                                    let unit_i = selected_unit.get();
                                    state.with(|s| {
                                        let mut stats = s
                                            .save_file
                                            .as_ref()
                                            .and_then(|f| f.units().ok())
                                            .and_then(|u| u.get(unit_i).map(|unit| unit.stats))
                                            .unwrap_or_default();

                                        let mut stats_arr = stats.to_array();
                                        stats_arr[stat_idx] = new_val;
                                        stats = UnitStats::from_slice(&stats_arr);

                                        let cmd = SetUnitStatsCommand::new(unit_i, stats);
                                        let _ = s.dispatch_command(Box::new(cmd));
                                        status_text.set(s.status_message.clone());
                                    });
                                },
                            ))
                    })),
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
                        "God Mode (+50 All)",
                        ButtonVariant::Primary,
                        ButtonSize::Sm,
                        move || {
                            let idx = selected_unit.get();
                            state.with(|s| {
                                let cmd = SetUnitStatsCommand::new(idx, UnitStats::all(50));
                                let _ = s.dispatch_command(Box::new(cmd));
                                status_text.set(s.status_message.clone());
                            });
                        },
                    ))
                    .child(ui_button(
                        "Reset to Base (0 All)",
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
                    title: "Reset Unit Stats to Base?",
                    message: "Are you sure you want to reset all 9 gained combat attributes for this character to 0?",
                    variant: DialogVariant::Danger,
                    confirm_text: "Reset to 0",
                    cancel_text: "Cancel",
                },
                move || {
                    let idx = selected_unit.get();
                    state.with(|s| {
                        let cmd = SetUnitStatsCommand::new(idx, UnitStats::all(0));
                        let _ = s.dispatch_command(Box::new(cmd));
                        status_text.set(s.status_message.clone());
                    });
                },
                move || {},
            )),
    )
}
