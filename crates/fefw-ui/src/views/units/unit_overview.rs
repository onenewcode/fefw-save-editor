//! Right Detail: Top Unit Overview Strip with identity, class, level, EXP, and HP controls.
//!
//! Follows NSH Design Guides:
//! - Concentric layout grouping identity and baseline battlefield status
//! - Real-time two-way numeric inputs for Level, EXP, and HP
//! - Dynamic catalog resolution for character names and class designations

use fefw_core::app::commands::{SetUnitHpCommand, SetUnitLevelExpCommand};
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{BadgeVariant, icon_swords, ui_badge, ui_number_input};

/// Renders the overview strip for the unit at `unit_idx`.
pub fn render_unit_overview(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    unit_idx: usize,
) -> impl IntoElement {
    let (name, class_name, pid, jid, l, e, h, mh) = state.with(|s| {
        s.save_file
            .as_ref()
            .and_then(|f| f.units().ok())
            .and_then(|units| units.get(unit_idx).cloned())
            .map(|u| {
                let name = s.unit_name(u.person_id, Some(unit_idx));
                let class_name = s.job_name(u.active_class);
                (
                    name,
                    class_name,
                    u.person_id,
                    u.active_class,
                    u.level,
                    u.exp,
                    u.hp,
                    u.max_hp,
                )
            })
            .unwrap_or_else(|| {
                (
                    format!("Unit #{}", unit_idx + 1),
                    "Unknown Class".to_string(),
                    0,
                    0,
                    1,
                    0,
                    20,
                    20,
                )
            })
    });

    let level_sig = signal(l);
    let exp_sig = signal(e);
    let hp_sig = signal(h);
    let max_hp_sig = signal(mh);

    view()
        .flex_col()
        .w_full()
        .p(px(16.0))
        .bg(colors::BG_CARD)
        .rounded_lg()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .gap(px(12.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                // Left Hero Identity
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        .child(
                            view()
                                .w(px(44.0))
                                .h(px(44.0))
                                .rounded_md()
                                .bg(colors::BG_CARD_SUBTLE)
                                .border(px(1.0))
                                .border_color(colors::BORDER_DEFAULT)
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .child(icon_swords(20.0)),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            text(name)
                                                .text_lg()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(colors::TEXT_HEADING),
                                        )
                                        .child(ui_badge(class_name, BadgeVariant::Accent)),
                                )
                                .child(
                                    text(format!("PID: {pid:#010x} | JID: {jid:#010x}"))
                                        .text_xs()
                                        .text_color(colors::TEXT_MUTED),
                                ),
                        ),
                )
                // Right Stats Micro-Controls (Level, EXP, HP)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(12.0))
                        // Level
                        .child(ui_number_input(
                            level_sig,
                            1u8,
                            99u8,
                            1u8,
                            Some("Lv"),
                            None,
                            move |new_lvl: u8| {
                                let cur_exp = exp_sig.get();
                                state.with(|s| {
                                    let cmd =
                                        SetUnitLevelExpCommand::new(unit_idx, new_lvl, cur_exp);
                                    let _ = s.dispatch_command(Box::new(cmd));
                                    status_text.set(s.status_message.clone());
                                });
                            },
                        ))
                        // EXP
                        .child(ui_number_input(
                            exp_sig,
                            0u8,
                            99u8,
                            10u8,
                            Some("EXP"),
                            Some("/99"),
                            move |new_exp: u8| {
                                let cur_lvl = level_sig.get();
                                state.with(|s| {
                                    let cmd =
                                        SetUnitLevelExpCommand::new(unit_idx, cur_lvl, new_exp);
                                    let _ = s.dispatch_command(Box::new(cmd));
                                    status_text.set(s.status_message.clone());
                                });
                            },
                        ))
                        // Current HP
                        .child(ui_number_input(
                            hp_sig,
                            0u32,
                            999u32,
                            5u32,
                            Some("HP"),
                            None,
                            move |new_hp: u32| {
                                let cur_max = max_hp_sig.get();
                                state.with(|s| {
                                    let cmd = SetUnitHpCommand::new(unit_idx, new_hp, cur_max);
                                    let _ = s.dispatch_command(Box::new(cmd));
                                    status_text.set(s.status_message.clone());
                                });
                            },
                        ))
                        // Max HP
                        .child(ui_number_input(
                            max_hp_sig,
                            1u32,
                            999u32,
                            5u32,
                            Some("Max"),
                            None,
                            move |new_max: u32| {
                                let cur_hp = hp_sig.get();
                                state.with(|s| {
                                    let cmd = SetUnitHpCommand::new(unit_idx, cur_hp, new_max);
                                    let _ = s.dispatch_command(Box::new(cmd));
                                    status_text.set(s.status_message.clone());
                                });
                            },
                        )),
                ),
        )
}
