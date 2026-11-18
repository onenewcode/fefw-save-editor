//! 6-Slot Carried Items Inventory Panel for character units.
//!
//! Follows NSH Design Guides:
//! - Catalog resolution for localized weapon/item names
//! - Clear visual tagging for Standard vs Forged items (0x41 vs 0x61)
//! - Compact grid layout displaying all 6 carried inventory slots
//! - Empty slots add an item through an inline search picker; occupied slots remove one

use nsh_core::prelude::*;

use fefw_core::app::workspace::OpaqueRecordId;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, card_panel, form_dialog,
    search_input_box_auto_focus_fluid, ui_badge, ui_button,
};

/// Which empty/occupied slot opened the item picker, and whether it replaces its item.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ItemTarget {
    pub slot: usize,
    pub replace: bool,
}

/// How many inline item results to render at once.
const ITEM_RESULT_LIMIT: usize = 40;
/// The result list scrolls instead of growing the whole inventory card.
const ITEM_RESULT_HEIGHT: f32 = 160.0;

/// Items display the game identifier without its `IID_` namespace prefix.
fn display_item_name(name: &str) -> String {
    let name = name.strip_prefix("IID_").unwrap_or(name);
    let flat = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > 48 {
        let mut shortened: String = flat.chars().take(48).collect();
        shortened.push('…');
        shortened
    } else {
        flat
    }
}

#[allow(clippy::too_many_arguments)]
/// Renders the 6-slot carried items panel for `unit_idx`.
///
/// `target` is the empty slot whose picker is open, and `query` is that picker's search text.
/// Both are pane-owned so typing and opening survive the re-render they trigger.
pub fn render_unit_inventory(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    unit_idx: usize,
    _compact: bool,
    target: Signal<Option<ItemTarget>>,
    query: Signal<String>,
    units_rev: Signal<usize>,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let empty_slot_lbl = state.with(|s| s.t("units.empty_slot"));
    let empty_lbl_clone = empty_slot_lbl.clone();
    let record_id = state.with(|s| s.unit_record_id(unit_idx));

    // The catalog is read once per render; the picker filters this list on each keystroke.
    let catalog_items: Vec<(u32, String)> = state.with(|s| {
        s.known_item_ids()
            .into_iter()
            .map(|id| (id, display_item_name(&s.item_name(id))))
            .collect()
    });

    let (
        title_text,
        slot_template,
        forged_label,
        item_label,
        add_label,
        delete_label,
        replace_label,
        search_label,
    ) = state.with(|s| {
        (
            s.t("units.inventory_title"),
            s.t("units.slot_number"),
            s.t("units.forged_badge"),
            s.t("catalog.item_id"),
            s.t("units.inventory_add"),
            s.t("units.inventory_delete"),
            s.t("units.inventory_replace"),
            s.t("units.inventory_search"),
        )
    });
    let columns = 3;

    let cells: Vec<_> = (0..6)
        .map(|slot_num| {
            let slot_template = slot_template.clone();
            let forged_label = forged_label.clone();
            let item_label = item_label.clone();
            let add_label = add_label.clone();
            let delete_label = delete_label.clone();
            let replace_label = replace_label.clone();
            let empty_lbl = empty_lbl_clone.clone();
            let cell_state = state;
            let cell_status = status_text;

            view()
                .min_w(px(0.0))
                .p(px(6.0))
                .rounded_md()
                .bg(colors::BG_CARD_SUBTLE)
                .border(px(1.0))
                .border_color(colors::BORDER_SUBTLE)
                .flex_col()
                .gap(px(3.0))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(ui_badge(
                            slot_template.replace("{number}", &(slot_num + 1).to_string()),
                            BadgeVariant::Default,
                        ))
                        .child(dynamic(move || {
                            let _ = units_rev.get();
                            let forged = cell_state
                                .with(|s| {
                                    s.save_file
                                        .as_ref()
                                        .and_then(|f| f.unit_at(unit_idx).ok())
                                        .and_then(|u| {
                                            u.items.get(slot_num).map(|item| item.tag == 0x61)
                                        })
                                })
                                .unwrap_or(false);
                            if forged {
                                ui_badge(forged_label.clone(), BadgeVariant::Accent).into_element()
                            } else {
                                view().into_element()
                            }
                        })),
                )
                .child(dynamic(move || {
                    let _ = units_rev.get();
                    let item_opt = cell_state.with(|s| {
                        s.save_file
                            .as_ref()
                            .and_then(|f| f.unit_at(unit_idx).ok())
                            .and_then(|u| u.items.get(slot_num).cloned())
                            .map(|item| {
                                let name = display_item_name(&s.item_name(item.id));
                                (slot_num, item.id, name, item.tag == 0x61)
                            })
                    });
                    if let Some((_, item_id, name, _)) = item_opt.clone() {
                        let name_is_unresolved = name.starts_with("Item 0x")
                            || name.starts_with("道具 0x")
                            || name.starts_with("アイテム 0x");
                        return view()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                text(name)
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors::TEXT_PRIMARY),
                            )
                            .child(when(move || name_is_unresolved, {
                                let item_label = item_label.clone();
                                move || {
                                    text(item_label.replace("{id}", &format!("{item_id:#010x}")))
                                        .text_xs()
                                        .text_color(colors::TEXT_MUTED)
                                }
                            }))
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .w_full()
                                    .min_w(px(0.0))
                                    .justify_start()
                                    .gap(px(4.0))
                                    .child(
                                        ui_button(replace_label.clone(), ButtonVariant::Ghost, ButtonSize::Sm, {
                                            let open_query = query;
                                            let open_target = target;
                                            move || {
                                                open_query.set(String::new());
                                                open_target.set(Some(ItemTarget {
                                                    slot: slot_num,
                                                    replace: true,
                                                }));
                                            }
                                        })
                                        .accessibility_label({
                                            let label = replace_label.clone();
                                            move || Some(label.clone().into())
                                        }),
                                    )
                                    .child(
                                        ui_button(
                                            delete_label.clone(),
                                            ButtonVariant::Ghost,
                                            ButtonSize::Sm,
                                            {
                                                let cell_state = cell_state;
                                                let cell_status = cell_status;
                                                move || {
                                                    let Some(record_id) = record_id else { return };
                                                    let outcome = cell_state.with(|s| {
                                                        s.remove_unit_item(record_id, slot_num)
                                                    });
                                                    cell_status.set(Some(match outcome {
                                                        Ok(()) => (
                                                            cell_state.with(|s| {
                                                                s.t("units.inventory_updated")
                                                            }),
                                                            false,
                                                        ),
                                                        Err(error) => {
                                                            tracing::warn!(%error, "failed to remove carried item");
                                                            (
                                                                cell_state.with(|s| {
                                                                    s.t("units.inventory_edit_failed")
                                                                }),
                                                                true,
                                                            )
                                                        }
                                                    }));
                                                    is_dirty.set(cell_state.with(|s| s.is_dirty()));
                                                    units_rev.update(|revision| {
                                                        *revision = revision.wrapping_add(1)
                                                    });
                                                    target.set(None);
                                                    query.set(String::new());
                                                }
                                            },
                                        )
                                        .accessibility_label({
                                            let label = delete_label.clone();
                                            move || Some(label.clone().into())
                                        }),
                                    ),
                            )
                            .into_element();
                    }
                    view()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            text(empty_lbl.clone())
                                .text_sm()
                                .text_color(colors::TEXT_MUTED),
                        )
                        .child(text("--").text_xs().text_color(colors::TEXT_MUTED))
                        .child(
                            view().flex_row().justify_end().child(
                                ui_button(
                                    add_label.clone(),
                                    ButtonVariant::Secondary,
                                    ButtonSize::Sm,
                                    move || {
                                        query.set(String::new());
                                        target.set(Some(ItemTarget {
                                            slot: slot_num,
                                            replace: false,
                                        }));
                                    },
                                )
                                .accessibility_label({
                                    let label = add_label.clone();
                                    move || Some(label.clone().into())
                                }),
                            ),
                        )
                        .into_element()
                }))
                .into_element()
        })
        .collect();

    let card = card_panel(
        title_text,
        None::<String>,
        view()
            .grid()
            .grid_cols(columns)
            .w_full()
            .gap(px(6.0))
            .children(cells),
    );
    view()
        .flex_col()
        .w_full()
        .child(card)
        .child(render_item_picker_dialog(
            state,
            status_text,
            record_id,
            target,
            query,
            catalog_items,
            search_label,
            units_rev,
            is_dirty,
        ))
}

/// Centered item search dialog used by both `Add` and `Swap`.
#[allow(clippy::too_many_arguments)]
fn render_item_picker_dialog(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    record_id: Option<OpaqueRecordId>,
    target: Signal<Option<ItemTarget>>,
    query: Signal<String>,
    catalog_items: Vec<(u32, String)>,
    search_label: String,
    units_rev: Signal<usize>,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let title = state.with(|s| s.t("units.inventory_picker_title"));
    let cancel = state.with(|s| s.t("action.cancel"));
    when(
        move || target.get().is_some(),
        move || {
            let title = title.clone();
            let cancel = cancel.clone();
            let items_for_picker = catalog_items.clone();
            let label_for_picker = search_label.clone();
            let close_target = target;
            let close_query = query;
            form_dialog(title.clone(), move || {
                close_target.set(None);
                close_query.set(String::new());
            })
            .child(
                view()
                    .flex_col()
                    .w(relative(0.9))
                    .max_w(px(560.0))
                    .max_h(relative(0.85))
                    .p(px(16.0))
                    .gap(px(10.0))
                    .bg(colors::BG_CARD)
                    .rounded_lg()
                    .border(px(1.0))
                    .border_color(colors::BORDER_DEFAULT)
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                text(title.clone())
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(colors::TEXT_HEADING),
                            )
                            .child(ui_button(
                                cancel.clone(),
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                move || {
                                    close_target.set(None);
                                    close_query.set(String::new());
                                },
                            )),
                    )
                    .child(render_item_picker(
                        state,
                        status_text,
                        record_id,
                        target,
                        query,
                        items_for_picker,
                        label_for_picker,
                        units_rev,
                        is_dirty,
                    )),
            )
        },
    )
}

/// Inline item search: a stable search field plus a filtered, bounded result list.
#[allow(clippy::too_many_arguments)]
fn render_item_picker(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    record_id: Option<OpaqueRecordId>,
    target: Signal<Option<ItemTarget>>,
    query: Signal<String>,
    catalog_items: Vec<(u32, String)>,
    search_label: String,
    units_rev: Signal<usize>,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let results =
        dynamic(move || {
            let raw = query.get().trim().to_lowercase();
            let mut matches: Vec<(u32, String)> = catalog_items
                .iter()
                .filter(|(id, name)| {
                    if raw.is_empty() {
                        false
                    } else if raw
                        .strip_prefix("0x")
                        .is_some_and(|hex| format!("{id:08x}").contains(hex))
                    {
                        true
                    } else {
                        name.to_lowercase().contains(&raw)
                    }
                })
                .cloned()
                .collect();
            matches.sort_by_key(|(_, name)| name.to_lowercase());
            let total = matches.len();
            matches.truncate(ITEM_RESULT_LIMIT);
            if raw.is_empty() {
                return text(search_label.clone())
                    .text_xs()
                    .text_color(colors::TEXT_MUTED)
                    .into_element();
            }
            if matches.is_empty() {
                return text(state.with(|s| s.t("units.inventory_no_match")))
                    .text_xs()
                    .text_color(colors::TEXT_MUTED)
                    .into_element();
            }
            let list = view().flex_col().w_full().gap(px(1.0)).children(
                matches.into_iter().enumerate().map(|(index, (id, name))| {
                    let label = format!("{name} 0x{id:08X}");
                    view()
                        .w_full()
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .focusable(false)
                        .role(AccessibilityRole::Button)
                        .label(label)
                        .test_id(&format!("item-option-{index}"))
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded_md()
                        .bg(colors::BG_HEADER)
                        .hover(|style| style.bg(colors::BG_BTN_GHOST_HOVER))
                        .active(|style| style.bg(colors::BG_BTN_SECONDARY_ACTIVE))
                        .on_press(move |_: &()| {
                            let Some(record_id) = record_id else { return };
                            let outcome = state.with(|s| match target.get() {
                                Some(picked) if picked.replace => {
                                    s.replace_unit_item(record_id, picked.slot, id)
                                }
                                _ => s.add_unit_item(record_id, id),
                            });
                            status_text.set(Some(match outcome {
                                Ok(()) => (state.with(|s| s.t("units.inventory_updated")), false),
                                Err(error) => {
                                    tracing::warn!(%error, "failed to add carried item");
                                    (state.with(|s| s.t("units.inventory_edit_failed")), true)
                                }
                            }));
                            is_dirty.set(state.with(|s| s.is_dirty()));
                            units_rev.update(|revision| *revision = revision.wrapping_add(1));
                            target.set(None);
                            query.set(String::new());
                        })
                        .child(
                            text(name)
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::TEXT_SECONDARY),
                        )
                        .child(
                            text(format!("0x{id:08X}"))
                                .flex_none()
                                .text_xs()
                                .font_family("monospace")
                                .text_color(colors::TEXT_MUTED),
                        )
                }),
            );
            view()
                .flex_col()
                .w_full()
                .gap(px(2.0))
                .child(when(
                    move || total > ITEM_RESULT_LIMIT,
                    move || {
                        text(
                            state
                                .with(|s| s.t("units.inventory_limit"))
                                .replace("{count}", &total.to_string()),
                        )
                        .text_xs()
                        .text_color(colors::TEXT_MUTED)
                    },
                ))
                .child(
                    scroll()
                        .max_h(px(ITEM_RESULT_HEIGHT))
                        .flex_col()
                        .child(list),
                )
                .into_element()
        });

    view()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .gap(px(4.0))
        .child(search_input_box_auto_focus_fluid(
            state.with(|s| s.t("units.inventory_search")),
            query,
        ))
        .child(results)
        .into_element()
}
