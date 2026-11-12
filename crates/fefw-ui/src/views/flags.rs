//! 4.17MB Dynamic Flag Explorer & Category Filtering view pane.

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;

pub fn flags_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(12.0))
        // Category Filter Bar
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .p(px(8.0))
                .bg(colors::BG_CARD)
                .rounded_lg()
                .child(text("Category:").text_sm().font_weight(FontWeight::BOLD))
                .child(flag_pill("All (~50,098)"))
                .child(flag_pill("Recruited (加入_)"))
                .child(flag_pill("Met (面識_)"))
                .child(flag_pill("Supports (支援会話_)"))
                .child(flag_pill("Unlocks (機能開放_)"))
                .child(flag_pill("Achievements (実績_)")),
        )
        // Flag Registry Table
        .child(
            view()
                .flex_col()
                .p(px(12.0))
                .bg(colors::BG_CARD)
                .rounded_lg()
                .gap(px(6.0))
                .child(
                    text("Fortune's Weave Flag Registry Preview:")
                        .text_sm()
                        .font_weight(FontWeight::BOLD),
                )
                .child(flag_row(
                    "0x740DB2B8",
                    "面識_イシュマール (Met: Eshmel)",
                    "True",
                    state,
                    status_text,
                ))
                .child(flag_row(
                    "0x00BAEAAC",
                    "加入_セオドラ (Recruited: Theodora)",
                    "True",
                    state,
                    status_text,
                ))
                .child(flag_row(
                    "0xBF5D945E",
                    "面識_アデバヨール (Met: Adebayor)",
                    "True",
                    state,
                    status_text,
                ))
                .child(flag_row(
                    "0x6153AB88",
                    "機能開放_鍛冶屋 (Unlock Smithy)",
                    "True",
                    state,
                    status_text,
                ))
                .child(flag_row(
                    "0xE5F6A7B8",
                    "支援会話_イシュマール_セオドラ_A",
                    "True",
                    state,
                    status_text,
                ))
                .child(flag_row(
                    "0x8CC77116",
                    "加入_竜化_イシエト (Recruited: Eishet)",
                    "True",
                    state,
                    status_text,
                )),
        )
}

fn flag_pill(name: &'static str) -> impl IntoElement {
    view()
        .px(px(8.0))
        .py(px(4.0))
        .bg(colors::BG_BTN_HOVER)
        .rounded_sm()
        .child(text(name).text_xs())
}

fn flag_row(
    hash: &'static str,
    name: &'static str,
    val: &'static str,
    _state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
    let flag_val = signal(val);
    view()
        .flex_row()
        .gap(px(12.0))
        .child(
            text(hash)
                .w(px(100.0))
                .text_xs()
                .font_family("monospace")
                .text_color(colors::TEXT_MUTED),
        )
        .child(
            text(name)
                .w(px(280.0))
                .text_sm()
                .font_weight(FontWeight::MEDIUM),
        )
        .child(
            text(move || flag_val.get().to_string())
                .w(px(60.0))
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(colors::ACCENT_GREEN),
        )
        .child(
            view()
                .px(px(8.0))
                .py(px(2.0))
                .bg(colors::BG_BTN_DEFAULT)
                .rounded_sm()
                .child(text("Toggle").text_xs())
                .on_press(move |_: &()| {
                    flag_val.update(|v| {
                        if *v == "True" {
                            *v = "False";
                        } else {
                            *v = "True";
                        }
                    });
                    status_text.set(Some((format!("Toggled flag {hash}"), false)));
                }),
        )
}
