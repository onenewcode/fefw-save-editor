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

/// Renders the 13 weapon and movement masteries panel for `unit_idx`.
pub fn render_unit_masteries(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    unit_idx: usize,
) -> impl IntoElement {
    let initial_masteries: Vec<u16> = state.with(|s| {
        let masteries = s
            .save_file
            .as_ref()
            .and_then(|f| f.units().ok())
            .and_then(|u| u.get(unit_idx).map(|unit| unit.masteries.clone()))
            .unwrap_or_default();
        (0..13)
            .map(|i| masteries.get(i).map(|m| m.exp).unwrap_or(0))
            .collect()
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

    let (title_text, desc_text, max_all_text) = state.with(|s| {
        (
            s.t("units.masteries_title"),
            s.t("units.masteries_desc"),
            s.t("units.masteries_max_all"),
        )
    });

    let all_exp_sigs = exp_signals.clone();

    card_panel(
        title_text,
        Some(desc_text),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_col()
                    .gap(px(6.0))
                    .children(mastery_names.iter().enumerate().map(|(entry_idx, name)| {
                        let exp_sig = exp_signals[entry_idx];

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
                                        text(name.clone())
                                            .w(px(120.0))
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(colors::TEXT_PRIMARY),
                                    )
                                    .child(ui_badge(
                                        move || mastery_rank(exp_sig.get()).0,
                                        mastery_rank(exp_sig.get()).1,
                                    )),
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
                                            exp_sig.set(new_exp);
                                            state.with(|s| {
                                                let cmd = SetUnitMasteryCommand::new(
                                                    unit_idx, entry_idx, new_exp,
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
                                            exp_sig.set(2560);
                                            state.with(|s| {
                                                let cmd = SetUnitMasteryCommand::new(
                                                    unit_idx, entry_idx, 2560,
                                                );
                                                let _ = s.dispatch_command(Box::new(cmd));
                                                status_text.set(s.status_message.clone());
                                            });
                                        },
                                    )),
                            )
                    })),
            )
            // Footer: Max All Masteries
            .child(view().flex_row().justify_end().pt(px(6.0)).child(ui_button(
                max_all_text,
                ButtonVariant::Primary,
                ButtonSize::Sm,
                move || {
                    for sig in &all_exp_sigs {
                        sig.set(2560);
                    }
                    state.with(|s| {
                        for entry_idx in 0..13 {
                            let cmd = SetUnitMasteryCommand::new(unit_idx, entry_idx, 2560);
                            let _ = s.dispatch_command(Box::new(cmd));
                        }
                        status_text.set(s.status_message.clone());
                    });
                },
            ))),
    )
}
