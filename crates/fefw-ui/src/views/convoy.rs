//! Convoy 1329-slot Storage Warehouse domain view pane.

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;

pub fn convoy_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(12.0))
        // Actions Header
        .child(
            view()
                .flex_row()
                .gap(px(10.0))
                .p(px(12.0))
                .bg(colors::BG_CARD)
                .rounded_lg()
                .child(
                    text("Convoy Storage Actions:")
                        .text_sm()
                        .font_weight(FontWeight::BOLD),
                )
                .child(
                    view()
                        .px(px(10.0))
                        .py(px(4.0))
                        .bg(colors::ACCENT_GREEN)
                        .rounded_md()
                        .child(
                            text("🔧 Auto-Repair & Defragment (1329 Slots)")
                                .text_xs()
                                .font_weight(FontWeight::BOLD),
                        )
                        .on_press(move |_: &()| {
                            state.with(|s| {
                                s.repair_convoy();
                                status_text.set(s.status_message.clone());
                            });
                        }),
                )
                .child(
                    view()
                        .px(px(10.0))
                        .py(px(4.0))
                        .bg(colors::ACCENT_BLUE)
                        .rounded_md()
                        .child(
                            text("✨ Max All Quantities (99x)")
                                .text_xs()
                                .font_weight(FontWeight::BOLD),
                        )
                        .on_press(move |_: &()| {
                            state.with(|s| {
                                s.max_all_convoy_qty();
                                status_text.set(s.status_message.clone());
                            });
                        }),
                ),
        )
        // Convoy Sample Slots (1329 Slots capacity invariant)
        .child(
            view()
                .flex_col()
                .p(px(12.0))
                .bg(colors::BG_CARD)
                .rounded_lg()
                .gap(px(6.0))
                .child(
                    text("Warehouse Storage Inventory (1,329 Fixed Slots):")
                        .text_sm()
                        .font_weight(FontWeight::BOLD),
                )
                .child(convoy_row("Slot #001: Silver Sword", 20, "Sword"))
                .child(convoy_row("Slot #002: Da Mina Sword +1", 25, "Sword"))
                .child(convoy_row("Slot #003: Zanbato", 20, "Sword"))
                .child(convoy_row("Slot #004: Levin Sword", 25, "Sword"))
                .child(convoy_row("Slot #005: Brave Lance", 30, "Lance"))
                .child(convoy_row("Slot #006: Killer Axe", 20, "Axe"))
                .child(convoy_row("Slot #007: Physic Staff", 15, "Staff"))
                .child(convoy_row(
                    "Slot #008: Elixir (Full Recovery)",
                    5,
                    "Consumable",
                ))
                .child(convoy_row("Slot #009: Vulnerary", 3, "Consumable"))
                .child(convoy_row(
                    "Slot #010: Master Seal (Promotion)",
                    10,
                    "Consumable",
                )),
        )
}

fn convoy_row(name: &'static str, qty: u16, kind: &'static str) -> impl IntoElement {
    view()
        .flex_row()
        .gap(px(12.0))
        .child(
            text(name)
                .w(px(240.0))
                .text_sm()
                .font_weight(FontWeight::MEDIUM),
        )
        .child(
            text(move || format!("{qty}x in stock"))
                .w(px(100.0))
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(colors::ACCENT_GOLD),
        )
        .child(
            text(kind)
                .w(px(90.0))
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(match kind {
                    "Sword" => colors::ACCENT_ROSE,
                    "Lance" => colors::ACCENT_BLUE,
                    "Axe" => colors::ACCENT_GOLD,
                    "Staff" => colors::ACCENT_GREEN,
                    _ => colors::ACCENT_PURPLE,
                }),
        )
        .child(
            view()
                .px(px(8.0))
                .py(px(2.0))
                .bg(colors::BG_BTN_DEFAULT)
                .rounded_sm()
                .child(text("Clear Slot").text_xs())
                .on_press(|_: &()| {}),
        )
}
