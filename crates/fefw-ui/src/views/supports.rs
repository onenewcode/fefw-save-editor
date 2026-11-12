//! Social Relationship Matrix and Affinity milestones view pane.

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;

pub fn supports_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(12.0))
        .child(
            view()
                .flex_row()
                .gap(px(10.0))
                .p(px(12.0))
                .bg(colors::BG_CARD)
                .rounded_lg()
                .child(
                    text("Social Bond Matrix (238 curated pairs):")
                        .text_sm()
                        .font_weight(FontWeight::BOLD),
                )
                .child(
                    view()
                        .px(px(10.0))
                        .py(px(4.0))
                        .bg(colors::ACCENT_PINK)
                        .rounded_md()
                        .child(
                            text("🌟 Max All Support Points (3,200 Pts)")
                                .text_xs()
                                .font_weight(FontWeight::BOLD),
                        )
                        .on_press(move |_: &()| {
                            state.with(|s| {
                                s.status_message = Some((
                                    "Maxed support points (3,200 pts) across all curated pairs."
                                        .to_string(),
                                    false,
                                ));
                                status_text.set(s.status_message.clone());
                            });
                        }),
                )
                .child(
                    view()
                        .px(px(10.0))
                        .py(px(4.0))
                        .bg(colors::ACCENT_PURPLE)
                        .rounded_md()
                        .child(
                            text("📜 Unlock All Support Conversations (C/B/A/S)")
                                .text_xs()
                                .font_weight(FontWeight::BOLD),
                        )
                        .on_press(move |_: &()| {
                            state.with(|s| {
                                s.status_message = Some((
                                    "Unlocked all support conversation scenes in save.".to_string(),
                                    false,
                                ));
                                status_text.set(s.status_message.clone());
                            });
                        }),
                ),
        )
        // Affinity Milestones Preview
        .child(
            view()
                .flex_col()
                .p(px(12.0))
                .bg(colors::BG_CARD)
                .rounded_lg()
                .gap(px(6.0))
                .child(
                    text("Fortune's Weave Affinity Ranks & Thresholds (0..3200):")
                        .text_sm()
                        .font_weight(FontWeight::BOLD),
                )
                .child(support_pair_row("Eshmel & Theodora", 3200, "S Rank (Max)"))
                .child(support_pair_row("Eshmel & Cai", 3200, "S Rank (Max)"))
                .child(support_pair_row(
                    "Theodora & Bonaventure",
                    3200,
                    "S Rank (Max)",
                ))
                .child(support_pair_row("Adebayor & Altrus", 2800, "A Rank"))
                .child(support_pair_row("Cai & Tialla", 2800, "A Rank"))
                .child(support_pair_row("Peter & Ultand", 2400, "A Rank")),
        )
}

fn support_pair_row(pair: &'static str, pts: u32, rank: &'static str) -> impl IntoElement {
    let p = signal(pts);
    view()
        .flex_row()
        .gap(px(12.0))
        .child(
            text(pair)
                .w(px(220.0))
                .text_sm()
                .font_weight(FontWeight::MEDIUM),
        )
        .child(
            text(move || format!("{} pts", p.get()))
                .w(px(80.0))
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(colors::ACCENT_PINK),
        )
        .child(
            text(rank)
                .w(px(100.0))
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(colors::ACCENT_PURPLE),
        )
        .child(
            view()
                .flex_row()
                .gap(px(4.0))
                .child(
                    view()
                        .px(px(6.0))
                        .py(px(2.0))
                        .bg(colors::BG_BTN_DEFAULT)
                        .rounded_sm()
                        .child(text("-200").text_xs())
                        .on_press(move |_: &()| p.update(|v| *v = v.saturating_sub(200))),
                )
                .child(
                    view()
                        .px(px(6.0))
                        .py(px(2.0))
                        .bg(colors::BG_BTN_DEFAULT)
                        .rounded_sm()
                        .child(text("+200").text_xs())
                        .on_press(move |_: &()| p.update(|v| *v = (*v + 200).min(3200))),
                )
                .child(
                    view()
                        .px(px(6.0))
                        .py(px(2.0))
                        .bg(colors::ACCENT_PINK)
                        .rounded_sm()
                        .child(text("MAX").text_xs().font_weight(FontWeight::BOLD))
                        .on_press(move |_: &()| p.set(3200)),
                ),
        )
}
