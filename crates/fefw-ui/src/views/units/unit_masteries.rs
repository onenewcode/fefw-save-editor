//! 13 Weapon and Tactical Masteries Panel with rank badges, direct EXP inputs, and max buttons.
//!
//! Follows NSH Design Guides:
//! - Visual rank badge progression from E (0) to S+ (2560 Max)
//! - Direct numeric editing with bounds clamping
//! - One-click Max mastery quick action

use fefw_core::app::commands::SetUnitMasteryCommand;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, card_panel, ui_badge, ui_button, ui_number_input,
};

const MASTERY_NAMES: [&str; 13] = [
    "Swords (剑)",
    "Lances (枪)",
    "Axes (斧)",
    "Bows (弓)",
    "Brawling (拳)",
    "Reason (黑魔法)",
    "Faith (白魔法)",
    "Authority (指挥)",
    "Heavy Armor (重装)",
    "Riding (马术)",
    "Flying (飞行)",
    "Infantry (步兵)",
    "Tactics (战术)",
];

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

/// Renders the 13 weapon and movement masteries panel.
pub fn render_unit_masteries(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    selected_unit: Signal<usize>,
) -> impl IntoElement {
    let exp_signals: Vec<Signal<u16>> = (0..13).map(|_| signal(0u16)).collect();

    card_panel(
        "13 Weapon & Tactical Masteries",
        Some(
            "EXP ranges 0..2560. Thresholds: E (0) -> D (80) -> C (320) -> B (960) -> A (1600) -> S+ (2560).",
        ),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_col()
                    .gap(px(6.0))
                    .children(MASTERY_NAMES.iter().enumerate().map(|(entry_idx, name)| {
                        let exp_sig = exp_signals[entry_idx];
                        let rank = mastery_rank(exp_sig.get());

                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .p(px(6.0))
                            .rounded_md()
                            .bg(colors::BG_CARD_SUBTLE)
                            .border(px(1.0))
                            .border_color(colors::BORDER_SUBTLE)
                            // Left Name & Rank Badge
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        text(*name)
                                            .w(px(120.0))
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(colors::TEXT_PRIMARY),
                                    )
                                    .child(ui_badge(rank.0, rank.1)),
                            )
                            // Right Input & MAX Button
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(ui_number_input(
                                        exp_sig,
                                        0u16,
                                        2560u16,
                                        50u16,
                                        None,
                                        Some("EXP"),
                                        move |new_exp: u16| {
                                            let unit_i = selected_unit.get();
                                            state.with(|s| {
                                                let cmd = SetUnitMasteryCommand::new(
                                                    unit_i, entry_idx, new_exp,
                                                );
                                                let _ = s.dispatch_command(Box::new(cmd));
                                                status_text.set(s.status_message.clone());
                                            });
                                        },
                                    ))
                                    .child(ui_button(
                                        "MAX",
                                        ButtonVariant::Secondary,
                                        ButtonSize::Sm,
                                        move || {
                                            let unit_i = selected_unit.get();
                                            exp_sig.set(2560);
                                            state.with(|s| {
                                                let cmd = SetUnitMasteryCommand::new(
                                                    unit_i, entry_idx, 2560,
                                                );
                                                let _ = s.dispatch_command(Box::new(cmd));
                                                status_text.set(s.status_message.clone());
                                            });
                                        },
                                    )),
                            )
                    })),
            )
            // Footer batch max
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(px(8.0))
                    .pt(px(4.0))
                    .child(ui_button(
                        "Max All Masteries (2560 S+)",
                        ButtonVariant::Primary,
                        ButtonSize::Sm,
                        move || {
                            let unit_i = selected_unit.get();
                            for sig in &exp_signals {
                                sig.set(2560);
                            }
                            state.with(|s| {
                                for i in 0..13 {
                                    let cmd = SetUnitMasteryCommand::new(unit_i, i, 2560);
                                    let _ = s.dispatch_command(Box::new(cmd));
                                }
                                status_text.set(Some((
                                    "Maxed all 13 weapon masteries to 2560 S+.".to_string(),
                                    false,
                                )));
                            });
                        },
                    )),
            ),
    )
}
