//! Economy, Treasury (Gold/Renown/Karma), and Game Progression Settings view pane.

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;

pub fn economy_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(12.0))
        // Treasury Card
        .child(
            view()
                .flex_col()
                .p(px(12.0))
                .bg(colors::BG_CARD)
                .rounded_lg()
                .gap(px(8.0))
                .child(
                    text("💰 Treasury & Currencies:")
                        .text_sm()
                        .font_weight(FontWeight::BOLD),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .child(text("Gold Treasury:").w(px(140.0)).text_sm())
                        .child(
                            view()
                                .px(px(8.0))
                                .py(px(4.0))
                                .bg(colors::ACCENT_GOLD)
                                .rounded_sm()
                                .child(text("+50,000 G").text_xs())
                                .on_press(move |_: &()| state.with(|s| s.set_gold(50_000))),
                        )
                        .child(
                            view()
                                .px(px(8.0))
                                .py(px(4.0))
                                .bg(colors::ACCENT_GOLD)
                                .rounded_sm()
                                .child(text("+500,000 G").text_xs())
                                .on_press(move |_: &()| state.with(|s| s.set_gold(500_000))),
                        )
                        .child(
                            view()
                                .px(px(8.0))
                                .py(px(4.0))
                                .bg(colors::ACCENT_GREEN)
                                .rounded_sm()
                                .child(
                                    text("Max 9,999,999 G")
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD),
                                )
                                .on_press(move |_: &()| state.with(|s| s.set_gold(9_999_999))),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .child(text("Renown EXP:").w(px(140.0)).text_sm())
                        .child(
                            view()
                                .px(px(8.0))
                                .py(px(4.0))
                                .bg(colors::ACCENT_BLUE)
                                .rounded_sm()
                                .child(text("Max 999,999 Renown").text_xs())
                                .on_press(move |_: &()| {
                                    status_text
                                        .set(Some(("Set Renown to 999,999".to_string(), false)))
                                }),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .child(text("Karma Shards:").w(px(140.0)).text_sm())
                        .child(
                            view()
                                .px(px(8.0))
                                .py(px(4.0))
                                .bg(colors::ACCENT_PURPLE)
                                .rounded_sm()
                                .child(text("Max 999,999 Karma").text_xs())
                                .on_press(move |_: &()| {
                                    status_text.set(Some((
                                        "Set Karma Shards to 999,999".to_string(),
                                        false,
                                    )))
                                }),
                        ),
                ),
        )
        // Campaign Settings Card
        .child(
            view()
                .flex_col()
                .p(px(12.0))
                .bg(colors::BG_CARD)
                .rounded_lg()
                .gap(px(8.0))
                .child(
                    text("⚙ Campaign & Difficulty Settings:")
                        .text_sm()
                        .font_weight(FontWeight::BOLD),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .child(text("Difficulty:").w(px(100.0)).text_sm())
                        .child(settings_btn("Normal", 0, state))
                        .child(settings_btn("Hard", 1, state))
                        .child(settings_btn("Maddening", 2, state)),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .child(text("Game Mode:").w(px(100.0)).text_sm())
                        .child(
                            view()
                                .px(px(8.0))
                                .py(px(4.0))
                                .bg(colors::ACCENT_BLUE)
                                .rounded_sm()
                                .child(text("Casual Mode (No Permadeath)").text_xs())
                                .on_press(move |_: &()| state.with(|s| s.set_settings(1, 0, 1))),
                        )
                        .child(
                            view()
                                .px(px(8.0))
                                .py(px(4.0))
                                .bg(colors::ACCENT_ROSE)
                                .rounded_sm()
                                .child(text("Classic Mode (Permadeath)").text_xs())
                                .on_press(move |_: &()| state.with(|s| s.set_settings(1, 1, 1))),
                        ),
                ),
        )
}

fn settings_btn(label: &'static str, diff: u8, state: Stored<AppState>) -> impl IntoElement {
    view()
        .px(px(8.0))
        .py(px(4.0))
        .bg(colors::BG_BTN_DEFAULT)
        .rounded_sm()
        .child(text(label).text_xs())
        .on_press(move |_: &()| state.with(|s| s.set_settings(diff, 0, 1)))
}
