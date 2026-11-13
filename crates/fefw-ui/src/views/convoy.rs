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

use fefw_core::app::commands::{ReplaceConvoySlotCommand, SetConvoySlotQtyCommand};
use fefw_core::app::search::{SearchEngine, SearchResultType};
use fefw_core::domain::ConvoySlot;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, DataTableProps, TableColumnDef, card_panel,
    category_filter_bar, search_input_box, ui_badge, ui_button, ui_data_table, ui_number_input,
};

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
    let convoy_rev = signal(0usize);
    let search_query = signal(state.with(|s| s.convoy_search.clone()));
    let active_cat = signal(0usize);
    let current_page = signal(0usize);
    let page_size = signal(50usize);

    // Category pills bar
    let cat_names = state.with(|s| {
        [
            s.t("convoy.cat_all"),
            s.t("convoy.cat_swords"),
            s.t("convoy.cat_lances"),
            s.t("convoy.cat_axes"),
            s.t("convoy.cat_bows"),
            s.t("convoy.cat_magic"),
            s.t("convoy.cat_consumables"),
            s.t("convoy.cat_seals"),
        ]
    });
    let cat_bar = category_filter_bar(&cat_names, active_cat, Some(current_page));

    let (
        title_text,
        desc_text,
        repair_text,
        max_all_text,
        search_ph,
        col_slot,
        col_name,
        col_category,
        col_qty,
        col_forge,
        col_actions,
        occupied_lbl,
        free_lbl,
        repair_btn_lbl,
        clear_btn_lbl,
    ) = state.with(|s| {
        (
            s.t("convoy.title"),
            s.t("convoy.desc"),
            s.t("convoy.auto_repair"),
            s.t("convoy.max_all_qty"),
            s.t("convoy.search_placeholder"),
            s.t("convoy.col_slot"),
            s.t("convoy.col_name"),
            s.t("convoy.col_category"),
            s.t("convoy.col_qty"),
            s.t("convoy.col_forge"),
            s.t("convoy.col_actions"),
            s.t("convoy.occupied"),
            s.t("convoy.free"),
            s.t("convoy.repair_btn"),
            s.t("convoy.clear_btn"),
        )
    });

    let top_panel = card_panel(
        title_text,
        Some(desc_text),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(search_input_box(search_ph, search_query))
                    .child(
                        view()
                            .flex_row()
                            .gap(px(8.0))
                            .child(ui_button(
                                repair_text,
                                ButtonVariant::Primary,
                                ButtonSize::Sm,
                                move || {
                                    state.with(|s| {
                                        s.repair_convoy();
                                        status_text.set(s.status_message.clone());
                                    });
                                    convoy_rev.set(convoy_rev.get().wrapping_add(1));
                                },
                            ))
                            .child(ui_button(
                                max_all_text,
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                move || {
                                    state.with(|s| {
                                        s.max_all_convoy_qty();
                                        status_text.set(s.status_message.clone());
                                    });
                                    convoy_rev.set(convoy_rev.get().wrapping_add(1));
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
                        text(move || {
                            let _ = convoy_rev.get();
                            state.with(|s| {
                                if let Some(save) = &s.save_file
                                    && let Ok(Some(convoy)) = save.convoy()
                                {
                                    let total = convoy.slots.len();
                                    let occupied =
                                        convoy.slots.iter().filter(|slot| !slot.is_empty()).count();
                                    let free = total.saturating_sub(occupied);
                                    format!("{occupied_lbl}: {occupied} | {free_lbl}: {free}")
                                } else {
                                    String::new()
                                }
                            })
                        })
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_MUTED),
                    ),
            ),
    );

    let data_table_container = dynamic(move || {
        let _ = convoy_rev.get();
        let _ = current_page.get();
        let _ = page_size.get();
        let query_str = search_query.get().trim().to_string();
        let cat_idx = active_cat.get();

        // 1. Read real convoy slots from domain aggregate
        let slots_meta: Vec<ConvoyItemDisplay> = state.with(|s| {
            if let Some(save) = &s.save_file
                && let Ok(Some(convoy)) = save.convoy()
            {
                convoy
                    .slots
                    .into_iter()
                    .enumerate()
                    .map(|(slot_idx, slot)| {
                        let is_empty = slot.is_empty();
                        let (name, kind, is_forged, forge_level) = if let Some(item) = &slot.item {
                            let item_name = s.item_name(item.id);
                            let item_kind = s.item_kind(item.id);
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
                    .collect()
            } else {
                Vec::new()
            }
        });

        let total_slots = slots_meta.len();

        // 2. Fuzzy search index matching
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
        let filtered_slots: Vec<ConvoyItemDisplay> = slots_meta
            .into_iter()
            .filter(|item| {
                if let Some(matches) = &matched_indices
                    && !matches.contains(&item.slot_idx)
                {
                    return false;
                }

                match cat_idx {
                    0 => true,
                    1 => item.kind == "Sword",
                    2 => item.kind == "Lance",
                    3 => item.kind == "Axe",
                    4 => item.kind == "Bow",
                    5 => item.kind == "Tome" || item.kind == "Staff",
                    6 => item.kind == "Consumable",
                    7 => {
                        let n = item.name.to_lowercase();
                        n.contains("seal")
                            || n.contains("令")
                            || n.contains("证")
                            || n.contains("證")
                    }
                    _ => true,
                }
            })
            .collect();

        // Columns specification for DataTable
        let columns = vec![
            TableColumnDef::fixed(col_slot.clone(), 65.0),
            TableColumnDef::fixed(col_name.clone(), 220.0),
            TableColumnDef::fixed(col_category.clone(), 100.0),
            TableColumnDef::fixed(col_qty.clone(), 140.0),
            TableColumnDef::fixed(col_forge.clone(), 120.0),
            TableColumnDef::flex(col_actions.clone()),
        ];

        let repair_btn_lbl_clone = repair_btn_lbl.clone();
        let clear_btn_lbl_clone = clear_btn_lbl.clone();

        ui_data_table(DataTableProps {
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
                            convoy_rev.set(convoy_rev.get().wrapping_add(1));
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
                    let repair_lbl = repair_btn_lbl_clone.clone();
                    let clear_lbl = clear_btn_lbl_clone.clone();
                    view()
                        .flex_row()
                        .gap(px(6.0))
                        .child(ui_button(
                            repair_lbl,
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || {
                                state.with(|s| {
                                    let cmd =
                                        SetConvoySlotQtyCommand::new(slot_idx, 30.max(item_qty));
                                    let _ = s.dispatch_command(Box::new(cmd));
                                    status_text.set(s.status_message.clone());
                                });
                                convoy_rev.set(convoy_rev.get().wrapping_add(1));
                            },
                        ))
                        .child(ui_button(
                            clear_lbl,
                            ButtonVariant::Danger,
                            ButtonSize::Sm,
                            move || {
                                state.with(|s| {
                                    let cmd = ReplaceConvoySlotCommand::new(
                                        slot_idx,
                                        ConvoySlot::empty(),
                                    );
                                    let _ = s.dispatch_command(Box::new(cmd));
                                    status_text.set(s.status_message.clone());
                                });
                                convoy_rev.set(convoy_rev.get().wrapping_add(1));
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
        })
    });

    view()
        .flex_col()
        .gap(px(14.0))
        .child(top_panel)
        .child(data_table_container)
}
