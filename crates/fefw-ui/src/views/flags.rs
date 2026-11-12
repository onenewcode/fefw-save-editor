//! Dynamic Flag Explorer & Category Filtering view pane.
//!
//! Follows NSH Design Guides:
//! - Search input bound to AppState flag_search
//! - Interactive category filter pills with active state
//! - High-contrast monospace hash alignment and status toggles

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, card_panel, search_input_box, ui_button};

pub fn flags_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
    let search_query = signal(state.with(|s| s.flag_search.clone()));
    let active_cat = signal(0usize);

    view()
        .flex_col()
        .gap(px(14.0))
        // 1. Search and Category Filter Bar
        .child(card_panel(
            "Flag Explorer & Filters",
            Some("Total 50,098 boolean event and progression flags"),
            view().flex_col().gap(px(10.0)).child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(search_input_box(
                        "Search flags by name or 0x hash...",
                        search_query,
                    ))
                    .child(
                        view()
                            .flex_row()
                            .gap(px(6.0))
                            .child(filter_pill("All", 0, active_cat))
                            .child(filter_pill("Recruited", 1, active_cat))
                            .child(filter_pill("Met", 2, active_cat))
                            .child(filter_pill("Supports", 3, active_cat))
                            .child(filter_pill("Unlocks", 4, active_cat)),
                    ),
            ),
        ))
        // 2. Flag Registry Table Preview
        .child(card_panel(
            "Flag Registry Entries",
            Some("Deterministic FNV-1 64 entity hash + state mapping"),
            view()
                .flex_col()
                .gap(px(6.0))
                .child(flag_row(
                    "0x740DB2B8",
                    "面識_イシュマール (Met: Eshmel)",
                    true,
                    state,
                    status_text,
                ))
                .child(flag_row(
                    "0x00BAEAAC",
                    "加入_セオドラ (Recruited: Theodora)",
                    true,
                    state,
                    status_text,
                ))
                .child(flag_row(
                    "0xBF5D945E",
                    "面識_アデバヨール (Met: Adebayor)",
                    true,
                    state,
                    status_text,
                ))
                .child(flag_row(
                    "0x6153AB88",
                    "機能開放_鍛冶屋 (Unlock Smithy)",
                    true,
                    state,
                    status_text,
                ))
                .child(flag_row(
                    "0xE5F6A7B8",
                    "支援会話_イシュマール_セオドラ_A",
                    true,
                    state,
                    status_text,
                ))
                .child(flag_row(
                    "0x8CC77116",
                    "加入_竜化_イシエト (Recruited: Eishet)",
                    true,
                    state,
                    status_text,
                )),
        ))
}

fn filter_pill(name: &'static str, id: usize, active_cat: Signal<usize>) -> impl IntoElement {
    view()
        .px(px(8.0))
        .py(px(4.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(move || {
            if active_cat.get() == id {
                colors::BORDER_FOCUS
            } else {
                colors::BORDER_DEFAULT
            }
        })
        .bg(move || {
            if active_cat.get() == id {
                colors::BG_BTN_PRIMARY
            } else {
                colors::BG_CARD_SUBTLE
            }
        })
        .active(|s| s.bg(colors::BG_BTN_PRIMARY_ACTIVE))
        .child(
            text(name)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if active_cat.get() == id {
                        colors::TEXT_ON_PRIMARY
                    } else {
                        colors::TEXT_SECONDARY
                    }
                }),
        )
        .on_press(move |_: &()| active_cat.set(id))
}

fn flag_row(
    hash: &'static str,
    name: &'static str,
    val: bool,
    _state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
    let flag_val = signal(val);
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
                    text(hash)
                        .w(px(90.0))
                        .text_xs()
                        .font_family("monospace")
                        .text_color(colors::TEXT_MUTED),
                )
                .child(
                    text(name)
                        .w(px(260.0))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_PRIMARY),
                )
                .child(
                    text(move || if flag_val.get() { "True" } else { "False" })
                        .w(px(50.0))
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(move || {
                            if flag_val.get() {
                                colors::STATUS_SUCCESS
                            } else {
                                colors::TEXT_MUTED
                            }
                        }),
                ),
        )
        .child(ui_button(
            "Toggle",
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || {
                let next = !flag_val.get();
                flag_val.set(next);
                status_text.set(Some((format!("Toggled flag {hash} to {next}"), false)));
            },
        ))
}
