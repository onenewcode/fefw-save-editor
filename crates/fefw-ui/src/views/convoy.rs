//! Convoy 1,329-slot Storage Warehouse domain view pane.
//!
//! Follows NSH Design Guides & Phase 3 specifications:
//! - Full 1,329 slot access without hardcoded static data
//! - High-speed fuzzy search powered by Nucleo matcher
//! - Dynamic category filter pills (Swords, Lances, Axes, Bows, Magic, Consumables, Seals)
//! - Generic paginated DataTable integration (50 / 100 / 200 per page)
//! - Inline quantity editing, repair, and clear commands routed via CQRS undo stack
//! - Batch operations: Auto-Repair & Defragment and Max All Quantities (99x)
//! - Real-time storage stats and capacity tracking

use std::collections::HashSet;

use nsh_core::prelude::*;

use fefw_assets::catalog::classify_item_kind;
use fefw_core::app::commands::{ReplaceConvoySlotCommand, SetConvoySlotQtyCommand};
use fefw_core::app::search::{SearchEngine, SearchResultType};
use fefw_core::domain::ConvoySlot;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, DataTableProps, TableColumnDef, card_panel,
    search_input_box, ui_badge, ui_button, ui_data_table, ui_number_input,
};

const CATEGORIES: [&str; 8] = [
    "All",
    "Swords",
    "Lances",
    "Axes",
    "Bows",
    "Magic",
    "Consumables",
    "Seals",
];

/// Presentation model for a single convoy slot.
#[derive(Debug, Clone)]
struct ConvoyItemDisplay {
    slot_idx: usize,
    name: String,
    kind: &'static str,
    qty: u16,
    is_empty: bool,
    is_forged: bool,
    forge_level: String,
}

pub fn convoy_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
    let search_query = signal(state.with(|s| s.convoy_search.clone()));
    let active_cat = signal(0usize);
    let current_page = signal(0usize);
    let page_size = signal(50usize);

    // 1. Read real convoy slots from domain aggregate
    let (slots_meta, occupied_count) = state.with(|s| {
        let cat = s.catalog.read().ok();
        if let Some(save) = &s.save_file
            && let Ok(Some(convoy)) = save.convoy()
        {
            let mut occupied = 0;
            let meta: Vec<ConvoyItemDisplay> = convoy
                .slots
                .into_iter()
                .enumerate()
                .map(|(slot_idx, slot)| {
                    let is_empty = slot.is_empty();
                    if !is_empty {
                        occupied += 1;
                    }
                    let (name, kind, is_forged, forge_level) = if let Some(item) = &slot.item {
                        let item_name = cat
                            .as_ref()
                            .map(|c| c.item_name(item.id).to_string())
                            .unwrap_or_else(|| format!("Item 0x{:08X}", item.id));
                        let item_kind = classify_item_kind(&item_name);
                        let is_forged = item.tag == 0x61;
                        let forge_level = if is_forged && !item.extra.is_empty() {
                            format!("+{}", item.extra[0])
                        } else {
                            "--".to_string()
                        };
                        (item_name, item_kind, is_forged, forge_level)
                    } else {
                        ("(Empty Slot)".to_string(), "Empty", false, "--".to_string())
                    };

                    ConvoyItemDisplay {
                        slot_idx,
                        name,
                        kind,
                        qty: slot.qty,
                        is_empty,
                        is_forged,
                        forge_level,
                    }
                })
                .collect();
            return (meta, occupied);
        }
        (Vec::new(), 0)
    });

    let total_slots = slots_meta.len();
    let free_slots = total_slots.saturating_sub(occupied_count);

    // 2. Fuzzy search index matching
    let query_str = search_query.get().trim().to_string();
    let matched_indices: Option<HashSet<usize>> = if query_str.is_empty() {
        None
    } else {
        let mut engine = SearchEngine::new();
        for item in &slots_meta {
            if !item.is_empty {
                engine.add_item(
                    SearchResultType::Item,
                    &item.name,
                    &format!("#{}", item.slot_idx + 1),
                    item.slot_idx as u32,
                );
            }
        }
        let results = engine.query(&query_str, 1329);
        let mut set = HashSet::with_capacity(results.len());
        for r in results {
            set.insert(r.id as usize);
        }

        // Also check if user typed slot number like "#12" or "12"
        let stripped = query_str.trim_start_matches('#');
        if let Ok(num) = stripped.parse::<usize>()
            && num >= 1
            && num <= total_slots
        {
            set.insert(num - 1);
        }

        Some(set)
    };

    // 3. Category & Search filtering
    let cat_idx = active_cat.get();
    let filtered_slots: Vec<ConvoyItemDisplay> = slots_meta
        .into_iter()
        .filter(|item| {
            // Apply search match if active
            if let Some(matches) = &matched_indices
                && !matches.contains(&item.slot_idx)
            {
                return false;
            }

            // Apply category filter
            match cat_idx {
                0 => {
                    // All: If search is active, show matches; if no search, show all
                    true
                }
                1 => item.kind == "Sword",
                2 => item.kind == "Lance",
                3 => item.kind == "Axe",
                4 => item.kind == "Bow",
                5 => item.kind == "Tome" || item.kind == "Staff",
                6 => item.kind == "Consumable",
                7 => {
                    let n = item.name.to_lowercase();
                    n.contains("seal") || n.contains("令") || n.contains("证") || n.contains("證")
                }
                _ => true,
            }
        })
        .collect();

    // Category pills bar
    let mut cat_bar = view().flex_row().gap(px(6.0));
    for (idx, &cat) in CATEGORIES.iter().enumerate() {
        let is_active = cat_idx == idx;
        cat_bar = cat_bar.child(
            view()
                .px(px(8.0))
                .py(px(4.0))
                .rounded_md()
                .border(px(1.0))
                .border_color(if is_active {
                    colors::BORDER_FOCUS
                } else {
                    colors::BORDER_DEFAULT
                })
                .bg(if is_active {
                    colors::BG_BTN_PRIMARY
                } else {
                    colors::BG_CARD_SUBTLE
                })
                .active(|s| s.bg(colors::BG_BTN_PRIMARY_ACTIVE))
                .child(
                    text(cat)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if is_active {
                            colors::TEXT_ON_PRIMARY
                        } else {
                            colors::TEXT_SECONDARY
                        }),
                )
                .on_press(move |_: &()| {
                    active_cat.set(idx);
                    current_page.set(0);
                }),
        );
    }

    // Top action bar & operations
    let top_panel = card_panel(
        "Warehouse Operations & Filtering",
        Some(format!(
            "Total Capacity: {total_slots} Fixed Slots (4-byte aligned AST node)"
        )),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(search_input_box(
                        "Search 1,329 items by name, category, or #slot...",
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
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(cat_bar)
                    .child(
                        text(format!(
                            "Occupied: {occupied_count} | Free: {free_slots} | Filtered: {}",
                            filtered_slots.len()
                        ))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_MUTED),
                    ),
            ),
    );

    // Columns specification for DataTable
    let columns = vec![
        TableColumnDef::fixed("Slot", 65.0),
        TableColumnDef::fixed("Item Name", 220.0),
        TableColumnDef::fixed("Category", 100.0),
        TableColumnDef::fixed("Quantity", 140.0),
        TableColumnDef::fixed("Status / Forge", 120.0),
        TableColumnDef::flex("Actions"),
    ];

    let data_table = ui_data_table(DataTableProps {
        columns,
        items: filtered_slots,
        current_page,
        page_size,
        empty_message: "No convoy storage slots match the current filter or search criteria.",
        render_row: Box::new(move |item: &ConvoyItemDisplay, _row_idx: usize| {
            let slot_idx = item.slot_idx;
            let is_empty = item.is_empty;
            let item_qty = item.qty;

            let badge_variant = match item.kind {
                "Sword" => BadgeVariant::Danger,
                "Lance" => BadgeVariant::Info,
                "Axe" => BadgeVariant::Warning,
                "Bow" => BadgeVariant::Accent,
                "Tome" | "Staff" => BadgeVariant::Success,
                "Consumable" => BadgeVariant::Default,
                _ => BadgeVariant::Default,
            };

            let name_color = if is_empty {
                colors::TEXT_MUTED
            } else if item.is_forged {
                colors::ACCENT_GOLD
            } else {
                colors::TEXT_PRIMARY
            };

            let qty_control = if is_empty {
                view().w(px(140.0)).child(
                    text("--")
                        .text_xs()
                        .text_color(colors::TEXT_MUTED)
                        .font_family("monospace"),
                )
            } else {
                let qty_sig = signal(item_qty);
                view().w(px(140.0)).child(ui_number_input(
                    qty_sig,
                    1u16,
                    99u16,
                    1u16,
                    None,
                    Some("x"),
                    move |new_val: u16| {
                        state.with(|s| {
                            let cmd = SetConvoySlotQtyCommand::new(slot_idx, new_val);
                            let _ = s.dispatch_command(Box::new(cmd));
                            status_text.set(s.status_message.clone());
                        });
                    },
                ))
            };

            let status_cell = if is_empty {
                text("Empty").text_xs().text_color(colors::TEXT_MUTED)
            } else if item.is_forged {
                text(format!("Forged {}", item.forge_level))
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(colors::ACCENT_GOLD)
            } else {
                text("Standard (30/30)")
                    .text_xs()
                    .text_color(colors::STATUS_SUCCESS)
            };

            let actions_cell = if is_empty {
                view().flex_row()
            } else {
                view()
                    .flex_row()
                    .gap(px(6.0))
                    .child(ui_button(
                        "Repair",
                        ButtonVariant::Secondary,
                        ButtonSize::Sm,
                        move || {
                            state.with(|s| {
                                let cmd = SetConvoySlotQtyCommand::new(slot_idx, 30.max(item_qty));
                                let _ = s.dispatch_command(Box::new(cmd));
                                status_text.set(s.status_message.clone());
                            });
                        },
                    ))
                    .child(ui_button(
                        "Clear",
                        ButtonVariant::Danger,
                        ButtonSize::Sm,
                        move || {
                            state.with(|s| {
                                let cmd =
                                    ReplaceConvoySlotCommand::new(slot_idx, ConvoySlot::empty());
                                let _ = s.dispatch_command(Box::new(cmd));
                                status_text.set(s.status_message.clone());
                            });
                        },
                    ))
            };

            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    view().w(px(65.0)).child(
                        text(format!("#{:03}", slot_idx + 1))
                            .text_xs()
                            .font_family("monospace")
                            .text_color(colors::TEXT_MUTED),
                    ),
                )
                .child(
                    view().w(px(220.0)).child(
                        text(item.name.clone())
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(name_color),
                    ),
                )
                .child(view().w(px(100.0)).child(if is_empty {
                    view()
                } else {
                    view().child(ui_badge(item.kind, badge_variant))
                }))
                .child(qty_control)
                .child(view().w(px(120.0)).child(status_cell))
                .child(view().flex_1().child(actions_cell))
        }),
    });

    view()
        .flex_col()
        .gap(px(14.0))
        .child(top_panel)
        .child(data_table)
}
