//! Convoy 1329-slot Storage Warehouse domain view pane.
//!
//! Follows NSH Design Guides:
//! - Search input bound to AppState convoy_search
//! - Card container hierarchy
//! - Semantic badges for item kinds and stock status

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, card_panel, search_input_box, ui_badge, ui_button,
};

pub fn convoy_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
    let search_query = signal(state.with(|s| s.convoy_search.clone()));

    view()
        .flex_col()
        .gap(px(14.0))
        // Convoy Storage Management & Search Bar
        .child(card_panel(
            "Warehouse Operations & Filtering",
            Some("Total Capacity: 1,329 Fixed Slots (0-indexed, 4-byte aligned)"),
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(search_input_box(
                    "Search 1,329 inventory items...",
                    search_query,
                ))
                .child(
                    view()
                        .flex_row()
                        .gap(px(8.0))
                        .child(ui_button(
                            "Auto-Repair & Defragment",
                            ButtonVariant::Primary,
                            ButtonSize::Sm,
                            move || {
                                state.with(|s| {
                                    s.repair_convoy();
                                    status_text.set(s.status_message.clone());
                                });
                            },
                        ))
                        .child(ui_button(
                            "Max All Quantities (99x)",
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || {
                                state.with(|s| {
                                    s.max_all_convoy_qty();
                                    status_text.set(s.status_message.clone());
                                });
                            },
                        )),
                ),
        ))
        // Sample Storage Slots Preview
        .child(card_panel(
            "Warehouse Storage Inventory",
            Some("Representative sample of 1,329 slots"),
            view()
                .flex_col()
                .gap(px(6.0))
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
        ))
}

fn convoy_row(name: &'static str, qty: u16, kind: &'static str) -> impl IntoElement {
    let q = signal(qty);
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
                    text(name)
                        .w(px(240.0))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_PRIMARY),
                )
                .child(
                    text(move || format!("{}x in stock", q.get()))
                        .w(px(90.0))
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::ACCENT_GOLD),
                )
                .child(ui_badge(
                    kind,
                    match kind {
                        "Sword" => BadgeVariant::Danger,
                        "Lance" => BadgeVariant::Info,
                        "Axe" => BadgeVariant::Warning,
                        "Staff" => BadgeVariant::Success,
                        _ => BadgeVariant::Default,
                    },
                )),
        )
        .child(
            view()
                .flex_row()
                .gap(px(4.0))
                .child(ui_button(
                    "+1",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        q.update(|v| *v = (*v + 1).min(99));
                    },
                ))
                .child(ui_button(
                    "Clear",
                    ButtonVariant::Danger,
                    ButtonSize::Sm,
                    move || {
                        q.set(0);
                    },
                )),
        )
}
