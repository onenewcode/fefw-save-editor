//! Convoy Storage Warehouse domain view pane.
//!
//! Follows NSH Design Guides & Phase 3 specifications:
//! - Full slot access without hardcoded static data
//! - High-speed fuzzy search powered by Nucleo matcher
//! - Dynamic category filter pills (Swords, Lances, Axes, Bows, Magic, Consumables, Seals)
//! - Generic paginated DataTable integration (50 / 100 / 200 per page)
//! - Occupied-slot quantity editing and Max All through one workspace numeric batch
//! - Structural convoy repair and destructive slot clearing through legacy command paths
//! - Real-time storage stats and capacity tracking

use std::collections::HashSet;

use nsh_core::prelude::*;

use fefw_assets::ItemKind;
use fefw_core::app::commands::ReplaceConvoySlotCommand;
use fefw_core::app::search::{SearchEngine, SearchResultType};
use fefw_core::app::workspace::NumericField;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use fefw_core::app::workspace::FieldId;
use fefw_core::domain::{CONVOY_CAPACITY, ConvoySlot};

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, DataTableLabels, DataTableProps, NumberInputProps,
    ProjectionCache, TableColumnDef, card_panel, category_filter_bar, project_cached,
    search_input_box_with_change, ui_badge, ui_button, ui_data_table, ui_number_input,
};
use crate::views::number_input_labels;

/// Presentation model for a single convoy slot.
#[derive(Debug, Clone, PartialEq)]
struct ConvoyItemDisplay {
    slot_idx: usize,
    name: String,
    kind: Option<ItemKind>,
    stackable: bool,
    qty: u16,
    is_empty: bool,
    is_forged: bool,
    forge_level: String,
}

#[allow(clippy::too_many_arguments)]
pub fn convoy_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    compact: bool,
    search_query: Signal<String>,
    active_cat: Signal<usize>,
    current_page: Signal<usize>,
    page_size: Signal<usize>,
    sort_mode: Signal<usize>,
) -> impl IntoElement {
    let convoy_rev = signal(0usize);
    let number_labels = number_input_labels(state);
    // Repeated rows need pane-owned signals for presets and per-row reset tokens. Create the
    // full capacity up front so structural repair/salvage can populate slots without creating
    // signals from a button handler (whose reactive owner may already be disposed).
    let initial_quantities: HashMap<usize, u16> = state.with(|s| {
        s.save_file
            .as_ref()
            .and_then(|save| save.convoy().ok().flatten())
            .map(|convoy| {
                convoy
                    .slots
                    .iter()
                    .enumerate()
                    .map(|(slot_idx, slot)| (slot_idx, slot.qty))
                    .collect()
            })
            .unwrap_or_default()
    });
    let row_qty: Rc<RefCell<HashMap<usize, Signal<u16>>>> = Rc::new(RefCell::new(
        (0..CONVOY_CAPACITY)
            .map(|slot_idx| {
                (
                    slot_idx,
                    signal(initial_quantities.get(&slot_idx).copied().unwrap_or(0)),
                )
            })
            .collect(),
    ));
    let row_resets: Rc<RefCell<HashMap<usize, Signal<u64>>>> = Rc::new(RefCell::new(
        (0..CONVOY_CAPACITY)
            .map(|slot_idx| (slot_idx, signal(0u64)))
            .collect(),
    ));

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
    // The order control shows the current order the way the category bar shows the current
    // filter, so the table never silently reorders without saying how.
    let sort_names = state.with(|s| vec![s.t("convoy.sort_slot"), s.t("convoy.sort_name")]);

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
        clear_btn_lbl,
        empty_item_lbl,
        empty_row_lbl,
        forged_lbl,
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
            s.t("convoy.clear_btn"),
            s.t("convoy.empty_item"),
            s.t("convoy.empty_row"),
            s.t("convoy.forged"),
        )
    });
    let table_labels = state.with(|s| DataTableLabels {
        empty_message: s.t("convoy.empty_filter"),
        summary_template: s.t("table.summary"),
        rows: s.t("table.rows"),
        page_template: s.t("table.page"),
        first: s.t("table.first"),
        previous: s.t("table.previous"),
        next: s.t("table.next"),
        last: s.t("table.last"),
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
                    .child(search_input_box_with_change(
                        search_ph,
                        search_query,
                        move |_| current_page.set(0),
                    ))
                    .child(
                        view()
                            .flex_row()
                            .gap(px(8.0))
                            .child(ui_button(
                                repair_text,
                                ButtonVariant::Primary,
                                ButtonSize::Sm,
                                {
                                    let row_qty = row_qty.clone();
                                    let row_resets = row_resets.clone();
                                    move || {
                                        let (result, status) = state.with(|s| {
                                            let result = s.repair_convoy();
                                            (result, s.status_message.clone())
                                        });
                                        if result.is_ok() {
                                            sync_convoy_maps(state, &row_qty, &row_resets);
                                            clear_all_convoy_drafts(state);
                                            drafts_revision.update(|revision| {
                                                *revision = revision.wrapping_add(1);
                                            });
                                        }
                                        status_text.set(status);
                                        is_dirty.set(state.with(|s| s.is_dirty()));
                                        convoy_rev.set(convoy_rev.get().wrapping_add(1));
                                    }
                                },
                            ))
                            .child(ui_button(
                                max_all_text,
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                {
                                    let row_qty = row_qty.clone();
                                    let row_resets = row_resets.clone();
                                    move || {
                                        let edits = state.with(|s| convoy_quantity_edits(s));
                                        let success_message =
                                            state.with(|s| s.t("convoy.all_quantities_max"));
                                        let result = state.with(|s| {
                                            apply_convoy_quantity_batch(s, &edits, &success_message)
                                        });
                                        let succeeded = result.is_applied();
                                        if succeeded {
                                            let slots: Vec<usize> = state.with(|s| {
                                                s.save_file
                                                    .as_ref()
                                                    .and_then(|save| save.convoy().ok().flatten())
                                                    .map(|convoy| {
                                                        convoy
                                                            .slots
                                                            .iter()
                                                            .enumerate()
                                                            .filter(|(_, slot)| !slot.is_empty())
                                                            .map(|(slot_idx, _)| slot_idx)
                                                            .collect()
                                                    })
                                                    .unwrap_or_default()
                                            });
                                            clear_convoy_drafts(state, &slots);
                                            for slot_idx in &slots {
                                                if let Some(signal) = row_qty.borrow().get(slot_idx)
                                                {
                                                    signal.set(99);
                                                }
                                                if let Some(token) =
                                                    row_resets.borrow().get(slot_idx)
                                                {
                                                    token.update(|revision| {
                                                        *revision = revision.wrapping_add(1);
                                                    });
                                                }
                                            }
                                            drafts_revision.update(|revision| {
                                                *revision = revision.wrapping_add(1);
                                            });
                                        }
                                        is_dirty.set(state.with(|s| s.is_dirty()));
                                        status_text.set(Some(result.status()));
                                        if succeeded {
                                            convoy_rev.set(convoy_rev.get().wrapping_add(1));
                                        }
                                    }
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
                    .child(view().flex_none().child(category_filter_bar(
                        &sort_names,
                        sort_mode,
                        Some(current_page),
                    )))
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

    // Rows are projected from the aggregate, name-resolved, searched and sorted. Cache the
    // result keyed by content revision, query, category and sort (never the page), so turning
    // a page of the 1,329-slot warehouse only slices instead of redoing all of it.
    let projection: Rc<ProjectionCache<(usize, String, usize, usize), ConvoyItemDisplay>> =
        Rc::new(RefCell::new(None));
    let data_table_container = dynamic(move || {
        let row_qty = row_qty.clone();
        let row_resets = row_resets.clone();
        let _ = current_page.get();
        let _ = page_size.get();
        let query_str = search_query.get().trim().to_string();
        let cat_idx = active_cat.get();
        let sort_key = sort_mode.get();
        let key = (convoy_rev.get(), query_str.clone(), cat_idx, sort_key);
        let filtered_slots = project_cached(&projection, key, || {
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
                            let (name, kind, is_forged, forge_level) =
                                if let Some(item) = &slot.item {
                                    let item_name = item_display_name(s, item.id);
                                    let item_kind = item_display_kind(s, item.id);
                                    let is_forged = item.tag == 0x61;
                                    let forge_level = if is_forged && !item.extra.is_empty() {
                                        format!("+{}", item.extra[0])
                                    } else {
                                        "--".to_string()
                                    };
                                    (item_name, Some(item_kind), is_forged, forge_level)
                                } else {
                                    (empty_item_lbl.clone(), None, false, "--".to_string())
                                };

                            ConvoyItemDisplay {
                                slot_idx,
                                name,
                                stackable: kind.is_none_or(item_kind_stacks),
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
                let results = engine.query(&query_str, 4096);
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
                        1 => item.kind == Some(ItemKind::Sword),
                        2 => item.kind == Some(ItemKind::Lance),
                        3 => item.kind == Some(ItemKind::Axe),
                        4 => item.kind == Some(ItemKind::Bow),
                        5 => matches!(
                            item.kind,
                            Some(ItemKind::BlackMagic | ItemKind::WhiteMagic | ItemKind::DarkMagic)
                        ),
                        6 => item.kind == Some(ItemKind::Consumable),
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

            // The table's own order: slot/archive order by default, item name A–Z on request. Name
            // order lists occupied slots first — otherwise the empty slots would fill every
            // page before the first item — then compares the localized label, falling back to the
            // slot so equal names stay stable. It never looks at the quantity being edited.
            let mut filtered_slots = filtered_slots;
            if sort_key == 1 {
                filtered_slots.sort_by(|a, b| {
                    a.is_empty
                        .cmp(&b.is_empty)
                        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                        .then_with(|| a.slot_idx.cmp(&b.slot_idx))
                });
            }

            filtered_slots
        });

        // Columns specification for DataTable
        let (slot_width, name_width, category_width, quantity_width, forge_width) = if compact {
            (50.0, 170.0, 80.0, 120.0, 90.0)
        } else {
            (65.0, 220.0, 100.0, 140.0, 120.0)
        };
        let columns = vec![
            TableColumnDef::fixed(col_slot.clone(), slot_width),
            TableColumnDef::fixed(col_name.clone(), name_width),
            TableColumnDef::fixed(col_category.clone(), category_width),
            TableColumnDef::fixed(col_qty.clone(), quantity_width),
            TableColumnDef::fixed(col_forge.clone(), forge_width),
            TableColumnDef::flex(col_actions.clone()),
        ];

        let clear_btn_lbl_clone = clear_btn_lbl.clone();
        let empty_row_lbl = empty_row_lbl.clone();
        let forged_lbl = forged_lbl.clone();
        let row_number_labels = number_labels.clone();
        let row_quantity_label = col_qty.clone();
        let labels = DataTableLabels {
            empty_message: table_labels.empty_message.clone(),
            summary_template: table_labels.summary_template.clone(),
            rows: table_labels.rows.clone(),
            page_template: table_labels.page_template.clone(),
            first: table_labels.first.clone(),
            previous: table_labels.previous.clone(),
            next: table_labels.next.clone(),
            last: table_labels.last.clone(),
        };

        ui_data_table(DataTableProps {
            columns,
            items: filtered_slots,
            current_page,
            page_size,
            labels,
            row_key: Box::new(|item| format!("convoy-slot:{}", item.slot_idx)),
            render_row: Box::new(move |item: &ConvoyItemDisplay, _row_idx: usize| {
                let slot_idx = item.slot_idx;
                let is_empty = item.is_empty;
                let item_qty = item.qty;

                let badge_variant = match item.kind {
                    Some(ItemKind::Sword) => BadgeVariant::Danger,
                    Some(ItemKind::Lance) => BadgeVariant::Info,
                    Some(ItemKind::Axe) => BadgeVariant::Warning,
                    Some(ItemKind::Bow) => BadgeVariant::Accent,
                    Some(ItemKind::BlackMagic | ItemKind::WhiteMagic | ItemKind::DarkMagic) => {
                        BadgeVariant::Success
                    }
                    Some(ItemKind::Consumable) => BadgeVariant::Default,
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
                    view().w(px(quantity_width)).child(
                        text("--")
                            .text_xs()
                            .text_color(colors::TEXT_MUTED)
                            .font_family("monospace"),
                    )
                } else if !item.stackable {
                    // Equipment keeps its stored count but never stacks, so it has no stepper.
                    view().w(px(quantity_width)).child(
                        text(format!("{}", item_qty))
                            .text_xs()
                            .text_color(colors::TEXT_MUTED)
                            .font_family("monospace"),
                    )
                } else {
                    let qty_sig = row_qty
                        .borrow()
                        .get(&slot_idx)
                        .copied()
                        .unwrap_or_else(|| signal(item_qty));
                    let row_reset = row_resets
                        .borrow()
                        .get(&slot_idx)
                        .copied()
                        .unwrap_or_else(|| signal(0u64));
                    let draft_key = state.with(|s| {
                        s.current_file_id
                            .map(|file_id| format!("convoy:{}:{slot_idx}", file_id.0))
                    });
                    let draft = draft_key.as_ref().and_then(|key| {
                        state.with(|s| {
                            s.drafts
                                .get(key)
                                .map(|draft| SharedString::from(draft.raw_text.clone()))
                        })
                    });
                    view().w(px(quantity_width)).child(ui_number_input(
                        NumberInputProps::new(
                            qty_sig,
                            1u16,
                            99u16,
                            1u16,
                            row_number_labels.clone(),
                            move |new_val: u16| {
                                let success_message = state.with(|s| {
                                    s.t("convoy.quantity_updated")
                                        .replace("{slot}", &(slot_idx + 1).to_string())
                                });
                                let result = state.with(|s| {
                                    apply_convoy_quantity_batch(
                                        s,
                                        &[(
                                            NumericField::ConvoyQuantity(slot_idx),
                                            i64::from(new_val),
                                        )],
                                        &success_message,
                                    )
                                });
                                let succeeded = result.is_applied();
                                is_dirty.set(state.with(|s| s.is_dirty()));
                                status_text.set(Some(result.status()));
                                if succeeded {
                                    convoy_rev.set(convoy_rev.get().wrapping_add(1));
                                } else {
                                    let confirmed =
                                        state.with(|s| current_convoy_quantity(s, slot_idx));
                                    qty_sig.set(confirmed.unwrap_or(item_qty));
                                }
                                succeeded
                            },
                        )
                        .accessibility_label(format!("{} {}", row_quantity_label, slot_idx + 1))
                        .initial_draft(draft)
                        .reset_token(row_reset)
                        .on_draft(convoy_draft_callback(
                            state,
                            is_dirty,
                            drafts_revision,
                            draft_key,
                            slot_idx,
                        ))
                        .compact(),
                    ))
                };

                let status_cell = if is_empty {
                    text(empty_row_lbl.clone())
                        .text_xs()
                        .text_color(colors::TEXT_MUTED)
                } else if item.is_forged {
                    text(forged_lbl.replace("{level}", &item.forge_level))
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::ACCENT_GOLD)
                } else {
                    text("—").text_xs().text_color(colors::TEXT_MUTED)
                };

                let actions_cell = if is_empty {
                    view().flex_row()
                } else {
                    let clear_lbl = clear_btn_lbl_clone.clone();
                    view().flex_row().gap(px(6.0)).child(ui_button(
                        clear_lbl,
                        ButtonVariant::DangerGhost,
                        ButtonSize::Sm,
                        {
                            let row_qty = row_qty.clone();
                            let row_resets = row_resets.clone();
                            move || {
                                let result = state.with(|s| {
                                    let cmd = ReplaceConvoySlotCommand::new(
                                        slot_idx,
                                        ConvoySlot::empty(),
                                    );
                                    s.dispatch_command(Box::new(cmd))
                                });
                                let status = state.with(|s| s.status_message.clone());
                                if result.is_ok() {
                                    clear_convoy_drafts(state, &[slot_idx]);
                                    if let Some(signal) = row_qty.borrow().get(&slot_idx) {
                                        signal.set(0);
                                    }
                                    if let Some(token) = row_resets.borrow().get(&slot_idx) {
                                        token.update(|revision| {
                                            *revision = revision.wrapping_add(1);
                                        });
                                    }
                                    drafts_revision.update(|revision| {
                                        *revision = revision.wrapping_add(1);
                                    });
                                }
                                status_text.set(status);
                                is_dirty.set(state.with(|s| s.is_dirty()));
                                convoy_rev.set(convoy_rev.get().wrapping_add(1));
                            }
                        },
                    ))
                };

                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        view().w(px(slot_width)).child(
                            text(format!("#{:03}", slot_idx + 1))
                                .text_xs()
                                .font_family("monospace")
                                .text_color(colors::TEXT_MUTED),
                        ),
                    )
                    .child(
                        view().w(px(name_width)).child(
                            text(item.name.clone())
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(name_color),
                        ),
                    )
                    .child(view().w(px(category_width)).child(if is_empty {
                        view()
                    } else {
                        view().child(ui_badge(
                            item.kind
                                .map(|kind| state.with(|s| s.item_kind_label(kind)))
                                .unwrap_or_default(),
                            badge_variant,
                        ))
                    }))
                    .child(qty_control)
                    .child(view().w(px(forge_width)).child(status_cell))
                    .child(view().flex_1().child(actions_cell))
            }),
        })
    });

    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(14.0))
        .child(top_panel)
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .h_full()
                .child(data_table_container),
        )
}

fn current_convoy_quantities(state: Stored<AppState>) -> HashMap<usize, u16> {
    state.with(|s| {
        s.save_file
            .as_ref()
            .and_then(|save| save.convoy().ok().flatten())
            .map(|convoy| {
                convoy
                    .slots
                    .iter()
                    .enumerate()
                    .map(|(slot_idx, slot)| (slot_idx, slot.qty))
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// Re-synchronizes pane-owned row signals/tokens after a structural convoy change.
fn sync_convoy_maps(
    state: Stored<AppState>,
    row_qty: &Rc<RefCell<HashMap<usize, Signal<u16>>>>,
    row_resets: &Rc<RefCell<HashMap<usize, Signal<u64>>>>,
) {
    let quantities = current_convoy_quantities(state);
    {
        let signals = row_qty.borrow();
        for (slot_idx, qty) in &quantities {
            if let Some(signal) = signals.get(slot_idx) {
                signal.set(*qty);
            }
        }
    }
    let tokens = row_resets.borrow();
    for slot_idx in quantities.keys() {
        if let Some(token) = tokens.get(slot_idx) {
            token.update(|revision| *revision = revision.wrapping_add(1));
        }
    }
}

/// Removes every convoy quantity draft for the active document.
fn clear_all_convoy_drafts(state: Stored<AppState>) {
    state.with(|s| {
        let Some(file_id) = s.current_file_id else {
            return;
        };
        let keys: Vec<String> = s
            .drafts
            .drafts
            .iter()
            .filter(|(_, draft)| {
                draft.file_id == Some(file_id)
                    && draft
                        .field_id
                        .as_str()
                        .strip_prefix("convoy.")
                        .is_some_and(|rest| rest.starts_with("slot."))
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in keys {
            s.drafts.remove(&key);
        }
    });
}

fn convoy_draft_field(slot_idx: usize) -> FieldId {
    FieldId::new(format!("convoy.slot.{slot_idx}.qty"))
}

fn convoy_draft_callback(
    state: Stored<AppState>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    key: Option<String>,
    slot_idx: usize,
) -> crate::ui::DraftCallback {
    Box::new(move |opt_text, is_invalid| {
        let dirty = state.with(|s| {
            let Some(key) = key.as_ref() else {
                return s.is_dirty();
            };
            if let Some(text) = opt_text {
                if let Some(file_id) = s.current_file_id {
                    s.drafts.set_file_text(
                        key,
                        file_id,
                        convoy_draft_field(slot_idx),
                        text.to_string(),
                        false,
                    );
                }
                let validation_error = is_invalid.then(|| s.t("units.invalid_draft"));
                if let (true, Some(draft)) = (is_invalid, s.drafts.drafts.get_mut(key)) {
                    draft.validation_error = validation_error;
                }
            } else {
                s.drafts.remove(key);
            }
            s.is_dirty()
        });
        is_dirty.set(dirty);
        drafts_revision.update(|revision| *revision = revision.wrapping_add(1));
    })
}

fn clear_convoy_drafts(state: Stored<AppState>, slots: &[usize]) {
    state.with(|s| {
        let Some(file_id) = s.current_file_id else {
            return;
        };
        for slot_idx in slots {
            s.drafts
                .remove_field(file_id, &convoy_draft_field(*slot_idx), None);
        }
    });
}

/// Resolves a convoy slot item name for a stored draft row.
pub(crate) fn convoy_slot_title(state: &AppState, slot_idx: usize) -> Option<String> {
    let save = state.save_file.as_ref()?;
    let convoy = save.convoy().ok().flatten()?;
    let slot = convoy.slots.get(slot_idx).filter(|slot| !slot.is_empty())?;
    let item = slot.item.as_ref()?;
    Some(item_display_name(state, item.id))
}

/// Items display the game identifier without its `IID_` namespace prefix.
fn item_display_name(state: &AppState, item_id: u32) -> String {
    let name = state.item_name(item_id);
    name.strip_prefix("IID_").unwrap_or(&name).to_string()
}

/// Catalog kind when it is known, otherwise a name-based classification.
///
/// The shipped catalog carries every item as `Item` because the item table was not extracted,
/// so weapons would otherwise all show the generic category.
fn item_display_kind(state: &AppState, item_id: u32) -> ItemKind {
    let kind = state.item_kind(item_id);
    if kind != ItemKind::Other {
        return kind;
    }
    inferred_item_kind(&state.item_name(item_id))
}

fn inferred_item_kind(name: &str) -> ItemKind {
    let name = name.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|needle| name.contains(needle));
    if has(&["杖", "staff", "白魔法"]) {
        ItemKind::WhiteMagic
    } else if has(&["剣", "剑", "劍", "刀", "sword", "blade", "katana"]) {
        ItemKind::Sword
    } else if has(&["槍", "枪", "矛", "lance", "spear"]) {
        ItemKind::Lance
    } else if has(&["斧", "axe", "hammer"]) {
        ItemKind::Axe
    } else if has(&["弓", "bow"]) {
        ItemKind::Bow
    } else if has(&["拳", "格闘", "knuckle", "gauntlet"]) {
        ItemKind::Fist
    } else if has(&["闇", "暗魔法", "dark magic"]) {
        ItemKind::DarkMagic
    } else if has(&["魔法", "魔道", "術書", "术书", "tome", "reason"]) {
        ItemKind::BlackMagic
    } else if has(&["盾", "shield"]) {
        ItemKind::Shield
    } else if has(&["指輪", "戒指", "腕輪", "护符", "accessory", "ring"]) {
        ItemKind::Accessory
    } else if has(&[
        "薬", "药", "治療", "回复", "恢復", "potion", "herb", "key", "seal",
    ]) {
        ItemKind::Consumable
    } else {
        ItemKind::Other
    }
}

/// Weapons, staves, shields, and accessories never stack; consumables and unknown items do.
fn item_kind_stacks(kind: ItemKind) -> bool {
    !matches!(
        kind,
        ItemKind::Sword
            | ItemKind::Lance
            | ItemKind::Axe
            | ItemKind::Bow
            | ItemKind::Fist
            | ItemKind::BlackMagic
            | ItemKind::WhiteMagic
            | ItemKind::DarkMagic
            | ItemKind::Shield
            | ItemKind::Accessory
    )
}

fn convoy_quantity_edits(state: &AppState) -> Vec<(NumericField, i64)> {
    state
        .save_file
        .as_ref()
        .and_then(|save| save.convoy().ok().flatten())
        .map(|convoy| {
            convoy
                .slots
                .iter()
                .enumerate()
                .filter(|(_, slot)| {
                    !slot.is_empty()
                        && slot
                            .item
                            .as_ref()
                            .is_none_or(|item| item_kind_stacks(item_display_kind(state, item.id)))
                })
                .map(|(slot_idx, _)| (NumericField::ConvoyQuantity(slot_idx), 99))
                .collect()
        })
        .unwrap_or_default()
}

fn current_convoy_quantity(state: &AppState, slot_idx: usize) -> Option<u16> {
    state
        .save_file
        .as_ref()?
        .convoy()
        .ok()
        .flatten()?
        .slots
        .get(slot_idx)
        .filter(|slot| !slot.is_empty())
        .map(|slot| slot.qty)
}

fn apply_convoy_quantity_batch(
    state: &mut AppState,
    edits: &[(NumericField, i64)],
    success_message: &str,
) -> ConvoyQuantityResult {
    if edits.is_empty() {
        return ConvoyQuantityResult::Failed(state.t("convoy.no_occupied_slots"));
    }
    let result = state.apply_numeric_edits(edits);
    match result {
        Ok(_) => ConvoyQuantityResult::Applied(success_message.to_string()),
        Err(error) => {
            tracing::warn!(%error, "convoy quantity edit failed");
            ConvoyQuantityResult::Failed(state.t("convoy.quantity_failed"))
        }
    }
}

enum ConvoyQuantityResult {
    Applied(String),
    Failed(String),
}

impl ConvoyQuantityResult {
    fn is_applied(&self) -> bool {
        matches!(self, Self::Applied(_))
    }

    fn status(&self) -> (String, bool) {
        match self {
            Self::Applied(message) => (message.clone(), false),
            Self::Failed(message) => (message.clone(), true),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inferred_item_kind_classifies_localized_equipment_names() {
        assert_eq!(inferred_item_kind("達・米納剣"), ItemKind::Sword);
        assert_eq!(inferred_item_kind("Iron Sword"), ItemKind::Sword);
        assert_eq!(inferred_item_kind("Bronze Spear"), ItemKind::Lance);
        assert_eq!(inferred_item_kind("Hammer"), ItemKind::Axe);
        assert_eq!(inferred_item_kind("Venin Bow"), ItemKind::Bow);
        assert_eq!(inferred_item_kind("魔道之杖"), ItemKind::WhiteMagic);
        assert_eq!(inferred_item_kind("IID_戦術書"), ItemKind::BlackMagic);
        assert_eq!(inferred_item_kind("伤药"), ItemKind::Consumable);
        assert_eq!(inferred_item_kind("Mystery Trinket"), ItemKind::Other);
    }

    #[test]
    fn only_consumables_and_unknown_items_stack() {
        assert!(item_kind_stacks(ItemKind::Consumable));
        assert!(item_kind_stacks(ItemKind::Other));
        for kind in [
            ItemKind::Sword,
            ItemKind::Lance,
            ItemKind::Axe,
            ItemKind::Bow,
            ItemKind::Fist,
            ItemKind::BlackMagic,
            ItemKind::WhiteMagic,
            ItemKind::DarkMagic,
            ItemKind::Shield,
            ItemKind::Accessory,
        ] {
            assert!(!item_kind_stacks(kind), "{kind:?} must not stack");
        }
    }
}
