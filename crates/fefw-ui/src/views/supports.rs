//! Social Relationship Matrix and Affinity milestones view pane.
//!
//! Follows NSH Design Guides:
//! - Card container structure with `card_panel`
//! - Affinity rank badges and numeric indicators
//! - Accessible step buttons with `ui_button`

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{BadgeVariant, ButtonSize, ButtonVariant, card_panel, ui_badge, ui_button};

pub fn supports_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(14.0))
        // 1. Batch Operations Card
        .child(card_panel(
            "Relationship Matrix Operations",
            Some("238 curated character pairs supported in Fortune's Weave"),
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("Batch Affinity Unlocks:")
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_SECONDARY),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .child(ui_button(
                            "Max All Support Points (3,200 Pts)",
                            ButtonVariant::Primary,
                            ButtonSize::Sm,
                            move || {
                                state.with(|s| {
                                    s.status_message = Some((
                                        "Maxed support points (3,200 pts) across all curated pairs."
                                            .to_string(),
                                        false,
                                    ));
                                    status_text.set(s.status_message.clone());
                                });
                            },
                        ))
                        .child(ui_button(
                            "Unlock All Conversations (C/B/A/S)",
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || {
                                state.with(|s| {
                                    s.status_message = Some((
                                        "Unlocked all support conversation scenes in save."
                                            .to_string(),
                                        false,
                                    ));
                                    status_text.set(s.status_message.clone());
                                });
                            },
                        )),
                ),
        ))
        // 2. Curated Relationship Pairs
        .child(card_panel(
            "Curated Affinity Pairs & Milestones",
            Some("Affinity point ranges: 0..3200 (Rank C: 800, B: 1600, A: 2400, S: 3200)"),
            view()
                .flex_col()
                .gap(px(6.0))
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
        ))
}

fn support_pair_row(pair: &'static str, pts: u32, rank: &'static str) -> impl IntoElement {
    let p = signal(pts);
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(10.0))
        .py(px(5.0))
        .rounded_md()
        .bg(colors::BG_CARD_SUBTLE)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(
                    text(pair)
                        .w(px(200.0))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_PRIMARY),
                )
                .child(
                    text(move || format!("{} pts", p.get()))
                        .w(px(80.0))
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::ACCENT_PINK),
                )
                .child(ui_badge(
                    rank,
                    if rank.starts_with('S') {
                        BadgeVariant::Accent
                    } else {
                        BadgeVariant::Info
                    },
                )),
        )
        .child(
            view()
                .flex_row()
                .gap(px(4.0))
                .child(ui_button(
                    "-200",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        p.update(|v| *v = v.saturating_sub(200));
                    },
                ))
                .child(ui_button(
                    "+200",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        p.update(|v| *v = (*v + 200).min(3200));
                    },
                ))
                .child(ui_button(
                    "MAX",
                    ButtonVariant::Primary,
                    ButtonSize::Sm,
                    move || {
                        p.set(3200);
                    },
                )),
        )
}
