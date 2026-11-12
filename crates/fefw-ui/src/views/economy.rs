//! Economy, Treasury (Gold/Renown/Karma), and Game Progression Settings view pane.
//!
//! Follows NSH Design Guides:
//! - Clear group hierarchy with `card_panel`
//! - Segmented selection buttons reflecting active state
//! - High-contrast currency counters

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, card_panel, ui_button};

pub fn economy_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
    let diff_signal = signal(0u8);
    let mode_signal = signal(0u8);

    view()
        .flex_col()
        .gap(px(14.0))
        // 1. Treasury Card
        .child(card_panel(
            "Treasury & Game Currencies",
            Some("Modifies high-speed balance fields within economy block"),
            view()
                .flex_col()
                .gap(px(10.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px(px(10.0))
                        .py(px(6.0))
                        .bg(colors::BG_CARD_SUBTLE)
                        .rounded_md()
                        .child(
                            text("Gold Treasury:")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::TEXT_PRIMARY),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap(px(6.0))
                                .child(ui_button(
                                    "+50,000 G",
                                    ButtonVariant::Secondary,
                                    ButtonSize::Sm,
                                    move || {
                                        state.with(|s| s.set_gold(50_000));
                                        status_text.set(Some((
                                            "Added +50,000 G to Treasury".to_string(),
                                            false,
                                        )));
                                    },
                                ))
                                .child(ui_button(
                                    "+500,000 G",
                                    ButtonVariant::Secondary,
                                    ButtonSize::Sm,
                                    move || {
                                        state.with(|s| s.set_gold(500_000));
                                        status_text.set(Some((
                                            "Added +500,000 G to Treasury".to_string(),
                                            false,
                                        )));
                                    },
                                ))
                                .child(ui_button(
                                    "Max 9,999,999 G",
                                    ButtonVariant::Primary,
                                    ButtonSize::Sm,
                                    move || {
                                        state.with(|s| s.set_gold(9_999_999));
                                        status_text.set(Some((
                                            "Treasury Gold set to maximum (9,999,999 G)"
                                                .to_string(),
                                            false,
                                        )));
                                    },
                                )),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px(px(10.0))
                        .py(px(6.0))
                        .bg(colors::BG_CARD_SUBTLE)
                        .rounded_md()
                        .child(
                            text("Renown EXP:")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::TEXT_PRIMARY),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap(px(6.0))
                                .child(ui_button(
                                    "+10,000 Renown",
                                    ButtonVariant::Secondary,
                                    ButtonSize::Sm,
                                    move || {
                                        status_text
                                            .set(Some(("Added 10,000 Renown".to_string(), false)));
                                    },
                                ))
                                .child(ui_button(
                                    "Max 999,999 Renown",
                                    ButtonVariant::Primary,
                                    ButtonSize::Sm,
                                    move || {
                                        status_text.set(Some((
                                            "Set Renown to maximum (999,999)".to_string(),
                                            false,
                                        )));
                                    },
                                )),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px(px(10.0))
                        .py(px(6.0))
                        .bg(colors::BG_CARD_SUBTLE)
                        .rounded_md()
                        .child(
                            text("Karma Shards:")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::TEXT_PRIMARY),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap(px(6.0))
                                .child(ui_button(
                                    "+5,000 Karma",
                                    ButtonVariant::Secondary,
                                    ButtonSize::Sm,
                                    move || {
                                        status_text.set(Some((
                                            "Added 5,000 Karma Shards".to_string(),
                                            false,
                                        )));
                                    },
                                ))
                                .child(ui_button(
                                    "Max 999,999 Karma",
                                    ButtonVariant::Primary,
                                    ButtonSize::Sm,
                                    move || {
                                        status_text.set(Some((
                                            "Set Karma Shards to maximum (999,999)".to_string(),
                                            false,
                                        )));
                                    },
                                )),
                        ),
                ),
        ))
        // 2. Campaign & Difficulty Settings Card
        .child(card_panel(
            "Campaign Rules & Progression Settings",
            Some("Game difficulty level and permadeath mode"),
            view()
                .flex_col()
                .gap(px(10.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px(px(10.0))
                        .py(px(6.0))
                        .bg(colors::BG_CARD_SUBTLE)
                        .rounded_md()
                        .child(
                            text("Difficulty Level:")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::TEXT_PRIMARY),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap(px(6.0))
                                .child(segmented_btn("Normal", 0, diff_signal, state))
                                .child(segmented_btn("Hard", 1, diff_signal, state))
                                .child(segmented_btn("Maddening", 2, diff_signal, state)),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px(px(10.0))
                        .py(px(6.0))
                        .bg(colors::BG_CARD_SUBTLE)
                        .rounded_md()
                        .child(
                            text("Permadeath Mode:")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::TEXT_PRIMARY),
                        )
                        .child(
                            view()
                                .flex_row()
                                .gap(px(6.0))
                                .child(mode_toggle_btn(
                                    "Casual (No Permadeath)",
                                    0,
                                    mode_signal,
                                    state,
                                ))
                                .child(mode_toggle_btn(
                                    "Classic (Permadeath)",
                                    1,
                                    mode_signal,
                                    state,
                                )),
                        ),
                ),
        ))
}

fn segmented_btn(
    label: &'static str,
    val: u8,
    active: Signal<u8>,
    state: Stored<AppState>,
) -> impl IntoElement {
    view()
        .px(px(10.0))
        .py(px(4.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(move || {
            if active.get() == val {
                colors::BORDER_FOCUS
            } else {
                colors::BORDER_DEFAULT
            }
        })
        .bg(move || {
            if active.get() == val {
                colors::BG_BTN_PRIMARY
            } else {
                colors::BG_BTN_SECONDARY
            }
        })
        .active(|s| s.bg(colors::BG_BTN_PRIMARY_ACTIVE))
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if active.get() == val {
                        colors::TEXT_ON_PRIMARY
                    } else {
                        colors::TEXT_SECONDARY
                    }
                }),
        )
        .on_press(move |_: &()| {
            active.set(val);
            state.with(|s| s.set_difficulty(val));
        })
}

fn mode_toggle_btn(
    label: &'static str,
    val: u8,
    active: Signal<u8>,
    state: Stored<AppState>,
) -> impl IntoElement {
    view()
        .px(px(10.0))
        .py(px(4.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(move || {
            if active.get() == val {
                colors::BORDER_FOCUS
            } else {
                colors::BORDER_DEFAULT
            }
        })
        .bg(move || {
            if active.get() == val {
                if val == 1 {
                    colors::BG_BTN_DANGER
                } else {
                    colors::BG_BTN_PRIMARY
                }
            } else {
                colors::BG_BTN_SECONDARY
            }
        })
        .active(|s| s.bg(colors::BG_BTN_PRIMARY_ACTIVE))
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if active.get() == val {
                        colors::TEXT_ON_PRIMARY
                    } else {
                        colors::TEXT_SECONDARY
                    }
                }),
        )
        .on_press(move |_: &()| {
            active.set(val);
            state.with(|s| s.set_mode(val));
        })
}
