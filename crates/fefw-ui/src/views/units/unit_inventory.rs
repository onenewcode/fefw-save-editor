//! 6-Slot Carried Items Inventory Panel for character units.
//!
//! Follows NSH Design Guides:
//! - Catalog resolution for localized weapon/item names
//! - Clear visual tagging for Standard vs Forged items (0x41 vs 0x61)
//! - Compact grid layout displaying all 6 carried inventory slots
//! - Empty slots add an item through an inline search picker; occupied slots remove one

use std::time::Duration;

use nsh_core::keymap::When;
use nsh_core::prelude::*;

use fefw_core::app::workspace::{FileId, OpaqueRecordId};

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

/// A closed picker's request to return focus to the slot that opened it.
///
/// Carries file, unit and record identity plus the slot, so a same-shaped row in another
/// record can never take the focus request instead.
pub type ItemFocusTarget = (Option<FileId>, usize, Option<OpaqueRecordId>, usize);

fn item_focus_matches(
    requested: Option<ItemFocusTarget>,
    file_id: Option<FileId>,
    unit_idx: usize,
    record_id: Option<OpaqueRecordId>,
    slot: usize,
) -> bool {
    requested == Some((file_id, unit_idx, record_id, slot))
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
    restore_focus: Signal<Option<ItemFocusTarget>>,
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
            // The slot owns a ref so a closed picker can hand focus back to the control that
            // opened it, instead of leaving focus on a dialog that no longer exists.
            let slot_ref = element_ref();
            let focus_file = state.with(|s| s.current_file_id);
            let focus_record = record_id;
            effect(move || {
                if item_focus_matches(
                    restore_focus.get(),
                    focus_file,
                    unit_idx,
                    focus_record,
                    slot_num,
                ) {
                    restore_focus.set(None);
                    let slot_ref = slot_ref;
                    // Deferred a frame: the dialog restores its own focus during teardown.
                    spawn(async move {
                        timer(Duration::from_millis(0)).await;
                        slot_ref.focus();
                    });
                }
            });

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
                                        })
                                        .element_ref(&slot_ref),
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
                                })
                                .element_ref(&slot_ref),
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
            unit_idx,
            record_id,
            target,
            query,
            catalog_items,
            search_label,
            units_rev,
            is_dirty,
            restore_focus,
        ))
}

/// Applies the chosen item (or replaces the slot's item) and publishes the result.
///
/// On success the picker closes and focus returns to the originating slot; on failure the
/// query and target stay, so the user can correct the search instead of retyping it.
#[allow(clippy::too_many_arguments)]
fn apply_item_choice(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    units_rev: Signal<usize>,
    restore_focus: Signal<Option<ItemFocusTarget>>,
    unit_idx: usize,
    record_id: Option<OpaqueRecordId>,
    target: Signal<Option<ItemTarget>>,
    query: Signal<String>,
    item_id: u32,
) {
    let Some(record_id) = record_id else { return };
    let picked = target.get();
    let outcome = state.with(|s| match picked {
        Some(picked) if picked.replace => s.replace_unit_item(record_id, picked.slot, item_id),
        _ => s.add_unit_item(record_id, item_id),
    });
    is_dirty.set(state.with(|s| s.is_dirty()));
    units_rev.update(|revision| *revision = revision.wrapping_add(1));
    match outcome {
        Ok(()) => {
            status_text.set(Some((
                state.with(|s| s.t("units.inventory_updated")),
                false,
            )));
            if let Some(picked) = picked {
                let file_id = state.with(|s| s.current_file_id);
                // `record_id` was unwrapped above; keep the request keyed to it.
                restore_focus.set(Some((file_id, unit_idx, Some(record_id), picked.slot)));
            }
            target.set(None);
            query.set(String::new());
        }
        Err(error) => {
            // Keep the query and the open target so the edit can be retried in place.
            tracing::warn!(%error, "failed to update carried item");
            status_text.set(Some((
                state.with(|s| s.t("units.inventory_edit_failed")),
                true,
            )));
        }
    }
}

/// Centered item search dialog used by both `Add` and `Swap`.
#[allow(clippy::too_many_arguments)]
fn render_item_picker_dialog(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    unit_idx: usize,
    record_id: Option<OpaqueRecordId>,
    target: Signal<Option<ItemTarget>>,
    query: Signal<String>,
    catalog_items: Vec<(u32, String)>,
    search_label: String,
    units_rev: Signal<usize>,
    is_dirty: Signal<bool>,
    restore_focus: Signal<Option<ItemFocusTarget>>,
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
            let close_record_id = record_id;
            form_dialog(title.clone(), move || {
                // Escape/close returns focus to the slot that opened the picker.
                let file_id = state.with(|s| s.current_file_id);
                if let Some(picked) = close_target.get()
                    && let Some(record_id) = close_record_id
                {
                    restore_focus.set(Some((file_id, unit_idx, Some(record_id), picked.slot)));
                }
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
                        unit_idx,
                        record_id,
                        target,
                        query,
                        items_for_picker,
                        label_for_picker,
                        units_rev,
                        is_dirty,
                        restore_focus,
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
    unit_idx: usize,
    record_id: Option<OpaqueRecordId>,
    target: Signal<Option<ItemTarget>>,
    query: Signal<String>,
    catalog_items: Vec<(u32, String)>,
    search_label: String,
    units_rev: Signal<usize>,
    is_dirty: Signal<bool>,
    restore_focus: Signal<Option<ItemFocusTarget>>,
) -> impl IntoElement {
    // Keyboard path, mirroring the skill picker: Up/Down move a result highlight, Return
    // applies it, Escape closes. It runs only while focus is inside this picker, and Return
    // does nothing until the user has actually moved the highlight.
    let picker_ref = element_ref();
    let picker_focused = signal(false);
    picker_ref.on_focus_in(move || picker_focused.set(true));
    picker_ref.on_focus_out(move || picker_focused.set(false));
    let highlight = signal(None::<usize>);
    let visible: Signal<Vec<(u32, String)>> = signal(Vec::new());
    effect(move || {
        query.get();
        // A new query invalidates the previous highlight; Return must not apply a stale row.
        highlight.set(None);
    });
    {
        on_key_with(
            "down",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                if !picker_focused.get() {
                    return;
                }
                let len = visible.get().len();
                if len > 0 {
                    highlight.update(|index| *index = Some(index.map_or(0, |i| (i + 1) % len)));
                }
            },
        );
        on_key_with(
            "up",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                if !picker_focused.get() {
                    return;
                }
                let len = visible.get().len();
                if len > 0 {
                    highlight.update(|index| {
                        *index = Some(index.map_or(len - 1, |i| (i + len - 1) % len))
                    });
                }
            },
        );
    }
    {
        let close_target = target;
        let close_query = query;
        let close_restore = restore_focus;
        on_key_with(
            "escape",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                if !picker_focused.get() {
                    return;
                }
                let file_id = state.with(|s| s.current_file_id);
                if let Some(picked) = close_target.get() {
                    close_restore.set(Some((file_id, unit_idx, record_id, picked.slot)));
                }
                close_target.set(None);
                close_query.set(String::new());
            },
        );
    }
    {
        let apply_highlight = move || {
            let Some(index) = highlight.get() else {
                return;
            };
            let Some((id, _)) = visible.get().get(index).cloned() else {
                return;
            };
            apply_item_choice(
                state,
                status_text,
                is_dirty,
                units_rev,
                restore_focus,
                unit_idx,
                record_id,
                target,
                query,
                id,
            );
        };
        on_key_with(
            "return",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                if !picker_focused.get() {
                    return;
                }
                apply_highlight();
            },
        );
    }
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
            visible.set(matches.clone());
            let highlighted = highlight.get().filter(|index| *index < matches.len());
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
                    let is_highlighted = highlighted == Some(index);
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
                        // The highlight is what Return applies; expose it to assistive tech.
                        .accessibility_state(move || AccessibilityState {
                            selected: is_highlighted,
                            ..AccessibilityState::default()
                        })
                        .px(px(8.0))
                        .py(px(3.0))
                        .rounded_md()
                        .border(px(1.0))
                        .border_color(if is_highlighted {
                            colors::BORDER_DEFAULT
                        } else {
                            colors::TRANSPARENT
                        })
                        .bg(if is_highlighted {
                            colors::BG_BTN_SECONDARY
                        } else {
                            colors::BG_HEADER
                        })
                        .hover(|style| style.bg(colors::BG_BTN_GHOST_HOVER))
                        .active(|style| style.bg(colors::BG_BTN_SECONDARY_ACTIVE))
                        .on_press(move |_: &()| {
                            apply_item_choice(
                                state,
                                status_text,
                                is_dirty,
                                units_rev,
                                restore_focus,
                                unit_idx,
                                record_id,
                                target,
                                query,
                                id,
                            );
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
        .element_ref(&picker_ref)
        .child(search_input_box_auto_focus_fluid(
            state.with(|s| s.t("units.inventory_search")),
            query,
        ))
        .child(results)
        .into_element()
}
