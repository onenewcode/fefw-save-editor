//! Left Master Column: Dynamic Character Roster List with real-time filtering and unit lifecycle actions.
//!
//! Follows NSH Design Guides:
//! - High-density unit item cards with level, localized class, and active selection state
//! - Real-time client-side filter by character name or class
//! - Lifecycle actions sit above the list: add a real catalog character or delete the selection
//!   behind a confirmation
//! - The add flow chooses a character that exists in the game catalog instead of inventing one

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::application::workspace::{FileId, NumericField, OpaqueRecordId};

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, NumberInputProps,
    confirm_dialog, form_dialog, search_input_box_fluid, ui_badge, ui_button, ui_number_input,
    ui_selectable_row,
};
use crate::views::number_input_labels;
use crate::views::units::new_unit::new_unit_dialog;
use crate::views::units::unit_draft_key;

#[derive(Debug)]
enum RosterMutationResult {
    Applied {
        message: String,
        selected_index: usize,
    },
    Failed {
        message: String,
    },
}

/// The roster rows: `(index, name, class, level, hp, person_id)`.
/// The stable record id remains resolved separately for the row action.
type RosterRow = (usize, String, String, u8, u8, u32);

fn roster_rows(state: Stored<AppState>) -> Vec<RosterRow> {
    state.with(|s| {
        s.save_file
            .as_ref()
            .and_then(|f| f.units().ok())
            .map(|units| {
                units
                    .into_iter()
                    .enumerate()
                    .map(|(idx, u)| {
                        let name = s.unit_name(u.person_id, Some(idx));
                        let class_name = s.job_name(u.active_class);
                        (idx, name, class_name, u.level, u.hp, u.person_id)
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

fn roster_row_matches(row: &RosterRow, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    row.1.to_lowercase().contains(query)
        || row.2.to_lowercase().contains(query)
        || format!("0x{:x}", row.5).contains(query)
}

fn filtered_roster_rows(rows: Vec<RosterRow>, query: &str) -> Vec<RosterRow> {
    rows.into_iter()
        .filter(|row| roster_row_matches(row, query))
        .collect()
}

/// Filtered rows in display order: record order (0), localized name (1), or level desc (2).
fn ordered_roster_rows(rows: Vec<RosterRow>, query: &str, sort: usize) -> Vec<RosterRow> {
    let mut rows = filtered_roster_rows(rows, query);
    match sort {
        1 => rows.sort_by(|a, b| {
            a.1.to_lowercase()
                .cmp(&b.1.to_lowercase())
                .then_with(|| a.0.cmp(&b.0))
        }),
        2 => rows.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.0.cmp(&b.0))),
        _ => {}
    }
    rows
}

/// Visible row indexes in display order, used by the search field's arrow navigation.
fn visible_roster_indices(state: Stored<AppState>, query: &str, sort: usize) -> Vec<usize> {
    ordered_roster_rows(roster_rows(state), query, sort)
        .into_iter()
        .map(|(idx, _, _, _, _, _)| idx)
        .collect()
}

/// Binds the roster search's arrow, Home and End navigation. Mounted only while the search
/// has focus, so moving focus to a dialog, picker, or numeric field unmounts it and leaves
/// those keys to that target.
#[allow(clippy::too_many_arguments)]
pub(crate) fn bind_roster_search_keys(
    state: Stored<AppState>,
    selected_unit: Signal<usize>,
    search_text: Signal<String>,
    search_focused: Signal<bool>,
    nav_active: Signal<bool>,
    reveal_selected: Signal<Option<usize>>,
    viewport_height: Signal<f32>,
    row_height: Signal<f32>,
    sort_mode: Signal<usize>,
) {
    for (key, forward) in [("down", true), ("up", false)] {
        on_key_with(
            key,
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                // A key event can arrive after the pane owner is disposed; stale handlers
                // must not write signals they no longer own.
                if search_focused.try_get() != Some(true) {
                    return;
                }
                let visible = visible_roster_indices(
                    state,
                    &search_text.get().to_lowercase(),
                    sort_mode.get(),
                );
                if visible.is_empty() {
                    return;
                }
                nav_active.try_set(true);
                let current = selected_unit.get();
                let position = visible.iter().position(|&idx| idx == current);
                let next = if forward {
                    position.map_or(0, |pos| (pos + 1) % visible.len())
                } else {
                    position.map_or(visible.len() - 1, |pos| {
                        (pos + visible.len() - 1) % visible.len()
                    })
                };
                selected_unit.set(visible[next]);
                state.with(|s| s.selected_unit_idx = visible[next]);
                reveal_selected.try_set(Some(visible[next]));
            },
        );
    }
    for (key, forward) in [("pagedown", true), ("pageup", false)] {
        on_key_with(
            key,
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                // A key event can arrive after the pane owner is disposed; stale handlers
                // must not write signals they no longer own.
                if search_focused.try_get() != Some(true) {
                    return;
                }
                let visible = visible_roster_indices(
                    state,
                    &search_text.get().to_lowercase(),
                    sort_mode.get(),
                );
                if visible.is_empty() {
                    return;
                }
                nav_active.try_set(true);
                let current = selected_unit.get();
                // Read the live measurements here rather than a derived step signal, so a
                // key pressed right after a layout change never uses a one-frame-old step.
                let (viewport, row) = (viewport_height.get(), row_height.get());
                let page = if viewport > 0.0 && row > 0.0 {
                    (((viewport + 6.0) / (row + 6.0)).floor().max(1.0) as usize).clamp(1, 20)
                } else {
                    1
                };
                let position = visible.iter().position(|&idx| idx == current);
                let next = match position {
                    Some(pos) if forward => (pos + page).min(visible.len() - 1),
                    Some(pos) => pos.saturating_sub(page),
                    None if forward => (page - 1).min(visible.len() - 1),
                    None => visible.len().saturating_sub(page),
                };
                selected_unit.set(visible[next]);
                state.with(|s| s.selected_unit_idx = visible[next]);
                reveal_selected.try_set(Some(visible[next]));
            },
        );
    }
    for (key, last) in [("home", false), ("end", true)] {
        on_key_with(
            key,
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                if search_focused.try_get() != Some(true) || nav_active.try_get() != Some(true) {
                    return;
                }
                let visible = visible_roster_indices(
                    state,
                    &search_text.get().to_lowercase(),
                    sort_mode.get(),
                );
                let target = if last {
                    visible.last()
                } else {
                    visible.first()
                };
                let Some(target) = target.copied() else {
                    return;
                };
                selected_unit.set(target);
                state.with(|s| s.selected_unit_idx = target);
                reveal_selected.try_set(Some(target));
            },
        );
    }
}

/// Renders the left Master roster list column (fixed width 280px).
#[allow(clippy::too_many_arguments)]
pub fn render_roster_list(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    selected_unit: Signal<usize>,
    search_text: Signal<String>,
    sort_mode: Signal<usize>,
    scroll_offsets: Signal<Rc<RefCell<HashMap<u64, f32>>>>,
    is_dirty: Signal<bool>,
    compact: bool,
    roster_rev: Signal<usize>,
    drafts_revision: Signal<u64>,
    reveal_selected: Signal<Option<usize>>,
    search_focused: Signal<bool>,
    nav_active: Signal<bool>,
    new_unit_open: Signal<bool>,
    confirm_delete_open: Signal<bool>,
    multi_select: Signal<bool>,
    multi_selection: Signal<Vec<OpaqueRecordId>>,
    modal_open: Signal<bool>,
    restore_anchor: Signal<bool>,
) -> impl IntoElement {
    // A dialog closes back to the button that opened it, so the same key can reopen it.
    let add_ref = element_ref();
    let delete_ref = element_ref();
    let add_was_open = signal(false);
    let delete_was_open = signal(false);
    let batch_open = signal(false);
    let batch_level = signal(1u8);
    let batch_ref = element_ref();
    let batch_level_ref = element_ref();
    let batch_cancel_ref = element_ref();
    let batch_apply_ref = element_ref();
    // A confirmation carries the complete file/record identity captured when it opened.  The
    // toolbar can switch files while the dialog is visible, so resolving by the current index at
    // confirmation time would be an unsafe fallback.
    let delete_target = signal(None::<(FileId, OpaqueRecordId)>);
    let batch_focus_slot = signal(0u8);
    let batch_was_open = signal(false);
    effect(move || {
        let open = batch_open.get();
        if batch_was_open.get() && !open {
            batch_ref.focus();
        }
        batch_was_open.set(open);
    });
    effect(move || {
        let open = new_unit_open.get();
        if add_was_open.get() && !open {
            add_ref.focus();
        }
        add_was_open.set(open);
    });
    effect(move || {
        let open = confirm_delete_open.get();
        if delete_was_open.get() && !open {
            delete_ref.focus();
        }
        delete_was_open.set(open);
    });
    let search_ref = element_ref();
    // Page navigation follows the measured roster viewport and row height.
    let scroll_ref = element_ref();
    // Restore the stored offset once, after the remounted list has been laid out; applying it at
    // construction time would be clamped to a zero-height viewport.
    // Read the stored offset for the file being shown right now: a remounted pane lands where the
    // user left off, and a different file starts at the top. The id is captured so a late scroll
    // callback cannot file this pane's offset under a different document.
    let mounted_file = state.with(|s| s.current_file_id.map(|id| id.0));
    // `None` means this file has no stored position yet; `Some(0.0)` means the user left it at
    // the top, which must not be mistaken for "no anchor" and re-revealed. Presence is kept in an
    // immutable flag as well, so the reveal decision cannot depend on whether the scroll child has
    // already consumed the pending value.
    let stored_offset =
        mounted_file.and_then(|file| scroll_offsets.get_untracked().borrow().get(&file).copied());
    let has_stored_offset = stored_offset.is_some();
    let restore_scroll: Signal<Option<f32>> = signal(stored_offset);
    // Bumped by every real scroll: a pending restore that is overtaken by the user's own scrolling
    // must not drag the viewport back to the stored offset.
    let scroll_generation = signal(0u64);
    let roster_viewport_height = signal(0.0f32);
    let roster_row_height = signal(0.0f32);
    search_ref.on_focus_in(move || search_focused.set(true));
    search_ref.on_focus_out(move || search_focused.set(false));
    let (
        roster_title,
        filter_ph,
        filter_label,
        new_unit_lbl,
        new_unit_accessible,
        del_unit_lbl,
        delete_accessible,
        del_dlg_title,
        del_dlg_desc,
        cancel_lbl,
        units_template,
        select_multiple_lbl,
        done_selecting_lbl,
        selected_count_lbl,
        batch_edit_lbl,
        clear_selection_lbl,
        batch_title,
        batch_preview,
        batch_apply,
        batch_empty,
        level_label,
        delete_inspected,
        filtered_out_lbl,
        clear_filter_lbl,
    ) = state.with(|s| {
        (
            s.t("units.roster_title"),
            s.t("units.filter_placeholder"),
            s.t("units.filter_label"),
            s.t("units.new_unit"),
            s.t("units.new_unit_dialog_title"),
            s.t("units.delete_unit"),
            s.t("units.delete_dialog_title"),
            s.t("units.delete_dialog_title"),
            s.t("units.delete_dialog_desc"),
            s.t("action.cancel"),
            s.t("units.units_count"),
            s.t("units.select_multiple"),
            s.t("units.done_selecting"),
            s.t("units.selected_count"),
            s.t("units.batch_edit"),
            s.t("units.clear_selection"),
            s.t("units.batch_title"),
            s.t("units.batch_preview"),
            s.t("units.batch_apply"),
            s.t("units.batch_empty"),
            s.t("units.level"),
            s.t("units.delete_inspected"),
            s.t("units.filtered_out"),
            s.t("units.clear_filter"),
        )
    });

    let new_unit_action: Rc<dyn Fn()> = Rc::new(move || {
        let blocked = state.with(|s| match s.save_file.as_ref() {
            None => Some(s.t("units.new_unit_no_save")),
            Some(file) if file.unit_count() == 0 => Some(s.t("units.new_unit_empty_roster")),
            Some(_) => None,
        });
        if let Some(message) = blocked {
            status_text.set(Some((message, true)));
        } else {
            new_unit_open.set(true);
        }
    });
    let delete_unit_action: Rc<dyn Fn()> = Rc::new(move || {
        let blocked = state.with(|s| match s.save_file.as_ref() {
            None => Some(s.t("units.delete_no_save")),
            Some(file) if file.unit_count() == 0 => Some(s.t("units.delete_empty_roster")),
            Some(_) => None,
        });
        if let Some(message) = blocked {
            status_text.set(Some((message, true)));
        } else {
            let target =
                state.with(|s| s.current_file_id.zip(s.unit_record_id(s.selected_unit_idx)));
            delete_target.set(target);
            confirm_delete_open.set(true);
        }
    });
    let batch_empty_bar = batch_empty.clone();
    let mut panel = view()
        .flex_col()
        .bg(colors::BG_CARD)
        .rounded_lg()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .p(px(12.0))
        .gap(px(10.0));
    panel = if compact {
        panel.w_full().h(px(230.0))
    } else {
        panel.w(px(280.0)).h_full()
    };
    // Returning to the tab remounts the pane; once this roster has its first layout, ask the
    // inspected row to reveal itself so the list resumes at the same object.
    panel = panel.on_layout(move |_: &Bounds<Points>| {
        if restore_anchor.try_get() == Some(true) {
            restore_anchor.try_set(false);
            // A stored offset already says where the user was: revealing the inspected row would
            // move the viewport and (through `on_scroll`) cancel the pending restore, so the
            // stored position wins by construction instead of by racing the reveal.
            if !has_stored_offset {
                reveal_selected.try_set(Some(selected_unit.get()));
            }
        }
    });
    panel
        // 1. Header & Unit Count
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(roster_title)
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_HEADING),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .flex_none()
                        .gap(px(6.0))
                        .child(dynamic({
                            let count_label = selected_count_lbl.clone();
                            move || {
                                if multi_select.get() {
                                    let count_label = count_label.clone();
                                    text(move || {
                                        count_label.replace(
                                            "{count}",
                                            &multi_selection.get().len().to_string(),
                                        )
                                    })
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors::TEXT_SECONDARY)
                                    .into_element()
                                } else {
                                    let units_template = units_template.clone();
                                    ui_badge(
                                        move || {
                                            let _ = roster_rev.get();
                                            state.with(|s| {
                                                let count = s
                                                    .save_file
                                                    .as_ref()
                                                    .map_or(0, |f| f.unit_count());
                                                units_template
                                                    .replace("{count}", &count.to_string())
                                            })
                                        },
                                        BadgeVariant::Default,
                                    )
                                    .into_element()
                                }
                            }
                        }))
                        .child(when(
                            move || {
                                let _ = roster_rev.get();
                                state.with(|s| {
                                    s.save_file.as_ref().is_some_and(|f| f.unit_count() > 0)
                                })
                            },
                            move || {
                                let select_lbl = select_multiple_lbl.clone();
                                let done_lbl = done_selecting_lbl.clone();
                                ui_button(
                                    move || {
                                        if multi_select.get() {
                                            done_lbl.clone()
                                        } else {
                                            select_lbl.clone()
                                        }
                                    },
                                    ButtonVariant::Ghost,
                                    ButtonSize::Sm,
                                    move || {
                                        if multi_select.get() {
                                            multi_select.set(false);
                                            multi_selection.set(Vec::new());
                                        } else {
                                            multi_select.set(true);
                                            multi_selection.set(Vec::new());
                                        }
                                    },
                                )
                                .disabled(modal_open)
                            },
                        )),
                ),
        )
        // 2. Search Input Box; a zero-unit roster has nothing to filter. The dynamic region
        // re-checks the shared roster revision, so deleting the last unit removes it.
        .child(dynamic(move || {
            let _ = roster_rev.get();
            let has_units =
                state.with(|s| s.save_file.as_ref().is_some_and(|f| f.unit_count() > 0));
            if has_units {
                view()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .gap(px(6.0))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .element_ref(&search_ref)
                            .child(search_input_box_fluid(
                                filter_ph.clone(),
                                filter_label.clone(),
                                search_text,
                                true,
                            )),
                    )
                    .child(ui_button(
                        move || {
                            let mode = sort_mode.get();
                            state.with(|s| match mode {
                                1 => s.t("units.sort_name"),
                                2 => s.t("units.sort_level"),
                                _ => s.t("units.sort_record"),
                            })
                        },
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || sort_mode.update(|mode| *mode = (*mode + 1) % 3),
                    ))
                    .into_element()
            } else {
                view().into_element()
            }
        }))
        // The selected record can be hidden by the current filter; say so and offer a one-click
        // way back instead of silently showing a detail pane for a row that is not in the list.
        .child(when(
            move || {
                let _ = roster_rev.get();
                let query = search_text.get().to_lowercase();
                if query.is_empty() {
                    return false;
                }
                let selected = selected_unit.get();
                !visible_roster_indices(state, &query, sort_mode.get()).contains(&selected)
            },
            move || {
                let message = filtered_out_lbl.clone();
                let clear_label = clear_filter_lbl.clone();
                view()
                    .flex_col()
                    .items_start()
                    .w_full()
                    .gap(px(4.0))
                    .child(text(message).text_xs().text_color(colors::TEXT_SECONDARY))
                    .child(ui_button(
                        clear_label,
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || {
                            let selected = selected_unit.get();
                            search_text.set(String::new());
                            // Clearing restores the full list, but a long roster may still leave
                            // the inspected row off-screen; the row's layout reveals it.
                            reveal_selected.set(Some(selected));
                        },
                    ))
            },
        ))
        // 3. One action row serves both modes: lifecycle actions normally, batch actions once
        // select mode is on. Swapping in place keeps the roster from jumping down on entry.
        .child(
            when(move || multi_select.get(), {
                let edit_label = batch_edit_lbl.clone();
                let clear_label = clear_selection_lbl.clone();
                let empty_label = batch_empty_bar.clone();
                let delete_inspected = delete_inspected.clone();
                let delete_action = delete_unit_action.clone();
                move || {
                    let delete_action = delete_action.clone();
                    let delete_inspected = delete_inspected.clone();
                    view()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .gap(px(6.0))
                        .child(
                            ui_button(
                                edit_label.clone(),
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                {
                                    let empty_label = empty_label.clone();
                                    move || {
                                        if multi_selection.get().is_empty() {
                                            status_text.set(Some((empty_label.clone(), true)));
                                        } else {
                                            batch_level.set(1);
                                            batch_open.set(true);
                                        }
                                    }
                                },
                            )
                            .element_ref(&batch_ref)
                            .disabled(modal_open)
                            .flex_1(),
                        )
                        .child(
                            ui_button(
                                clear_label.clone(),
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                move || multi_selection.set(Vec::new()),
                            )
                            .disabled(modal_open),
                        )
                        .child(
                            ui_button(
                                move || {
                                    delete_inspected.replace(
                                        "{index}",
                                        &format!("{:02}", selected_unit.get() + 1),
                                    )
                                },
                                ButtonVariant::DangerGhost,
                                ButtonSize::Sm,
                                move || delete_action(),
                            )
                            .element_ref(&delete_ref)
                            .disabled(modal_open),
                        )
                }
            })
            .otherwise({
                let delete_label = del_unit_lbl.clone();
                move || {
                    let new_unit_action = new_unit_action.clone();
                    let delete_unit_action = delete_unit_action.clone();
                    view()
                        .flex_row()
                        .items_center()
                        .w_full()
                        .gap(px(8.0))
                        .child(
                            view().flex_none().test_id("roster-add").child(
                                ui_button(
                                    new_unit_lbl.clone(),
                                    ButtonVariant::Secondary,
                                    ButtonSize::Sm,
                                    move || new_unit_action(),
                                )
                                .element_ref(&add_ref)
                                .accessibility_label(new_unit_accessible.clone()),
                            ),
                        )
                        .child(
                            view().flex_none().test_id("roster-delete").child(
                                ui_button(
                                    delete_label.clone(),
                                    ButtonVariant::DangerGhost,
                                    ButtonSize::Sm,
                                    move || delete_unit_action(),
                                )
                                .element_ref(&delete_ref)
                                .accessibility_label(delete_accessible.clone()),
                            ),
                        )
                }
            }),
        )
        // 4. Dynamic Scrollable Roster Items List
        .child(
            scroll()
                .flex_1()
                .gap(px(6.0))
                .element_ref(&scroll_ref)
                .on_scroll(move |event: &ScrollEvent| {
                    // Record where the user is so a return to this file can land here again. The
                    // file is the one this pane was mounted for, so a callback that arrives after
                    // a switch cannot overwrite the new document's entry.
                    scroll_generation.update(|value| *value = value.wrapping_add(1));
                    if let Some(file) = mounted_file {
                        scroll_offsets
                            .get_untracked()
                            .borrow_mut()
                            .insert(file, event.offset.y.0);
                    }
                })
                .on_layout(move |bounds: &Bounds<Points>| {
                    // A viewport change can reshape rows; measure them again instead of keeping
                    // the previous (possibly larger) maximum.
                    if (roster_viewport_height.get() - bounds.size.height.0).abs() > 0.5 {
                        roster_row_height.set(0.0);
                    }
                    roster_viewport_height.set(bounds.size.height.0);
                    // Apply the stored offset only once the viewport has a real height; at
                    // construction time the scroll view has no content to scroll yet and the
                    // request clamps to the top.
                    let pending = restore_scroll.try_get().flatten();
                    if let Some(offset) = pending
                        && offset > 0.0
                        && bounds.size.height.0 > 0.0
                        && restore_scroll.try_set(None)
                    {
                        // Deferred by a frame: an offset set during the layout pass is overwritten
                        // by that pass, so the scroll view would snap back to the top. If the user
                        // scrolls in the meantime the request is dropped rather than fighting them.
                        let scroll_ref = scroll_ref;
                        let generation = scroll_generation.get_untracked();
                        spawn(async move {
                            timer(Duration::from_millis(0)).await;
                            if scroll_generation.try_get() == Some(generation) {
                                scroll_ref.scroll_to_offset(px(offset), false);
                            }
                        });
                    }
                })
                .child(dynamic(move || {
                    let _ = roster_rev.get();
                    let query = search_text.get().to_lowercase();

                    let filtered = ordered_roster_rows(roster_rows(state), &query, sort_mode.get());
                    let duplicate_pids = filtered.iter().fold(HashMap::new(), |mut counts, row| {
                        *counts.entry(row.5).or_insert(0usize) += 1;
                        counts
                    });

                    let mut list = view().flex_col().gap(px(6.0));
                    for (idx, name, class_name, level, hp, person_id) in filtered {
                        let is_fallen = hp == 0;
                        let duplicate_pid =
                            duplicate_pids.get(&person_id).copied().unwrap_or(0) > 1;
                        let record_id = state.with(|s| s.unit_record_id(idx));
                        let row_label = format!("#{idx:02} {name} · Lv.{level} {class_name}");
                        let row_ref = element_ref();
                        list = list.child(
                            view()
                                .w_full()
                                .test_id(&format!("roster-row-{idx}"))
                                .accessibility_state(move || AccessibilityState {
                                    selected: selected_unit.get() == idx
                                        || record_id
                                            .is_some_and(|id| multi_selection.get().contains(&id)),
                                    ..AccessibilityState::default()
                                })
                                .element_ref(&row_ref)
                                .on_layout(move |bounds: &Bounds<Points>| {
                                    // Transient frames can report a slightly shorter row while the list
                                    // settles; keep the tallest measurement so a first PageDown does not
                                    // overshoot. A viewport change resets the maximum.
                                    roster_row_height
                                        .set(roster_row_height.get().max(bounds.size.height.0));
                                    if selected_unit.get() == idx
                                        && reveal_selected.get() == Some(idx)
                                    {
                                        reveal_selected.set(None);
                                        row_ref.reveal(
                                            RevealOptions::default()
                                                .vertical(ScrollAlignment::Nearest)
                                                .animated(false),
                                        );
                                    }
                                })
                                .child(ui_selectable_row(
                                    move || {
                                        selected_unit.get() == idx
                                            || record_id.is_some_and(|id| {
                                                multi_selection.get().contains(&id)
                                            })
                                    },
                                    row_label.into(),
                                    move || {
                                        if multi_select.get() {
                                            let Some(record_id) = record_id else {
                                                return;
                                            };
                                            multi_selection.update(|selection| {
                                                if let Some(position) = selection
                                                    .iter()
                                                    .position(|value| *value == record_id)
                                                {
                                                    selection.remove(position);
                                                } else {
                                                    selection.push(record_id);
                                                }
                                            });
                                        } else {
                                            selected_unit.set(idx);
                                            state.with(|s| s.selected_unit_idx = idx);
                                        }
                                    },
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .w_full()
                                        .child(when(
                                            move || multi_select.get(),
                                            move || {
                                                view()
                                                    .w(px(14.0))
                                                    .h(px(14.0))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .rounded_sm()
                                                    .border(px(1.0))
                                                    .border_color(move || {
                                                        if record_id.is_some_and(|id| {
                                                            multi_selection.get().contains(&id)
                                                        }) {
                                                            colors::BORDER_DEFAULT
                                                        } else {
                                                            colors::BORDER_SUBTLE
                                                        }
                                                    })
                                                    .mr(px(6.0))
                                                    .child(
                                                        text(move || {
                                                            if record_id.is_some_and(|id| {
                                                                multi_selection.get().contains(&id)
                                                            }) {
                                                                "✓".to_owned()
                                                            } else {
                                                                String::new()
                                                            }
                                                        })
                                                        .text_xs()
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_color(colors::TEXT_HEADING),
                                                    )
                                            },
                                        ))
                                        .child(
                                            // The identity column owns the leftover width and
                                            // truncates, so the trailing HP lane never overlaps it.
                                            view()
                                                .flex_col()
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .gap(px(2.0))
                                                .child(
                                                    view()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(6.0))
                                                        .child(
                                                            text(format!("#{:02}", idx + 1))
                                                                .text_xs()
                                                                .font_weight(FontWeight::BOLD)
                                                                .text_color(move || {
                                                                    if selected_unit.get() == idx {
                                                                        colors::TEXT_ACCENT
                                                                    } else {
                                                                        colors::TEXT_MUTED
                                                                    }
                                                                }),
                                                        )
                                                        .child(
                                                            text(name)
                                                                .flex_1()
                                                                .min_w(px(0.0))
                                                                .truncate()
                                                                .text_sm()
                                                                .font_weight(FontWeight::MEDIUM)
                                                                .text_color(move || {
                                                                    if selected_unit.get() == idx {
                                                                        colors::TEXT_HEADING
                                                                    } else {
                                                                        colors::TEXT_PRIMARY
                                                                    }
                                                                }),
                                                        )
                                                        .child(when(
                                                            move || duplicate_pid,
                                                            move || {
                                                                ui_badge(
                                                                    format!(
                                                                        "PID 0x{person_id:08X}"
                                                                    ),
                                                                    BadgeVariant::Info,
                                                                )
                                                            },
                                                        ))
                                                        .child(when(
                                                            move || selected_unit.get() == idx,
                                                            move || {
                                                                ui_badge(
                                                                    move || {
                                                                        state.with(|s| {
                                                                            s.t("units.current")
                                                                        })
                                                                    },
                                                                    BadgeVariant::Accent,
                                                                )
                                                            },
                                                        )),
                                                )
                                                .child(
                                                    view()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(6.0))
                                                        .child(
                                                            text(
                                                                state
                                                                    .with(|s| {
                                                                        s.t("units.level_class")
                                                                    })
                                                                    .replace(
                                                                        "{level}",
                                                                        &level.to_string(),
                                                                    )
                                                                    .replace(
                                                                        "{class}",
                                                                        &class_name,
                                                                    ),
                                                            )
                                                            .text_xs()
                                                            .text_color(colors::TEXT_MUTED),
                                                        )
                                                        .child(when(
                                                            move || is_fallen,
                                                            move || {
                                                                ui_badge(
                                                                    move || {
                                                                        state.with(|s| {
                                                                            s.t("units.fallen")
                                                                        })
                                                                    },
                                                                    BadgeVariant::Danger,
                                                                )
                                                            },
                                                        )),
                                                ),
                                        )
                                        .child(
                                            text(state.with(|s| {
                                                s.t("units.hp_only")
                                                    .replace("{hp}", &hp.to_string())
                                            }))
                                            .flex_none()
                                            .pl(px(6.0))
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(if is_fallen {
                                                colors::STATUS_ERROR
                                            } else {
                                                colors::TEXT_SECONDARY
                                            }),
                                        ),
                                )),
                        );
                    }
                    list
                })),
        )
        // Bind navigation only while the search has focus; leaving it unmounts these bindings
        // so dialogs, pickers, and numeric fields keep their own keys.
        .child(dynamic(move || {
            if search_focused.get() {
                bind_roster_search_keys(
                    state,
                    selected_unit,
                    search_text,
                    search_focused,
                    nav_active,
                    reveal_selected,
                    roster_viewport_height,
                    roster_row_height,
                    sort_mode,
                );
            }
            view().into_element()
        }))
        // Guarded Confirmation Dialog for Deletion, naming the source file and record.
        .child(confirm_dialog(
            confirm_delete_open,
            {
                let title = del_dlg_title.clone();
                let desc = del_dlg_desc.clone();
                let confirm_text = del_unit_lbl.clone();
                let cancel_text = cancel_lbl.clone();
                move || {
                    let (file, unit) = state.with(|s| {
                        let file = s
                            .current_file_name()
                            .unwrap_or_else(|| s.t("units.roster_title"));
                        let unit = delete_target
                            .get()
                            .and_then(|(_, record_id)| {
                                s.session
                                    .as_ref()?
                                    .get_document(s.current_file_id?)?
                                    .record_index
                                    .get_idx(record_id)
                            })
                            .and_then(|idx| {
                                s.save_file
                                    .as_ref()?
                                    .unit_at(idx)
                                    .ok()
                                    .map(|record| s.unit_name(record.person_id, Some(idx)))
                            })
                            .unwrap_or_default();
                        (file, unit)
                    });
                    ConfirmDialogProps {
                        title: title.clone(),
                        message: desc.replace("{file}", &file).replace("{unit}", &unit),
                        variant: DialogVariant::Danger,
                        badge_text: state.with(|s| s.t("dialog.danger")),
                        confirm_text: confirm_text.clone(),
                        cancel_text: cancel_text.clone(),
                    }
                }
            },
            move || {
                let (result, dirty) = state.with(|s| {
                    let success_message = s.t("units.units_deleted");
                    let result = delete_target
                        .get()
                        .filter(|(file_id, _)| Some(*file_id) == s.current_file_id)
                        .map(|(_, record_id)| record_id)
                        .ok_or_else(|| s.t("units.units_mutation_failed"))
                        .and_then(|record_id| s.delete_unit(record_id));
                    let result = match result {
                        Ok(selected_index) => RosterMutationResult::Applied {
                            message: success_message,
                            selected_index,
                        },
                        Err(error) => {
                            tracing::warn!(%error, "failed to delete unit");
                            RosterMutationResult::Failed {
                                message: s.t("units.units_mutation_failed"),
                            }
                        }
                    };
                    (result, s.is_dirty())
                });
                delete_target.set(None);
                publish_roster_mutation(
                    result,
                    dirty,
                    selected_unit,
                    status_text,
                    is_dirty,
                    roster_rev,
                    drafts_revision,
                );
            },
            move || delete_target.set(None),
        ))
        // New-record dialog: character and class are chosen from the real game catalog.
        .child(new_unit_dialog(
            state,
            status_text,
            is_dirty,
            new_unit_open,
            selected_unit,
            roster_rev,
            reveal_selected,
        ))
        .child(batch_level_dialog(
            state,
            status_text,
            is_dirty,
            roster_rev,
            drafts_revision,
            multi_selection,
            batch_open,
            batch_level,
            batch_title,
            batch_preview,
            batch_apply,
            cancel_lbl,
            level_label,
            batch_empty.clone(),
            batch_level_ref,
            batch_cancel_ref,
            batch_apply_ref,
            batch_focus_slot,
        ))
}

#[allow(clippy::too_many_arguments)]
fn batch_level_dialog(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    roster_rev: Signal<usize>,
    drafts_revision: Signal<u64>,
    selection: Signal<Vec<OpaqueRecordId>>,
    batch_open: Signal<bool>,
    batch_level: Signal<u8>,
    title: String,
    preview: String,
    apply_label: String,
    cancel_label: String,
    level_label: String,
    empty_label: String,
    level_ref: ElementRef,
    cancel_ref: ElementRef,
    apply_ref: ElementRef,
    focus_slot: Signal<u8>,
) -> impl IntoElement {
    let close = batch_open;
    when(
        move || batch_open.get(),
        move || {
            let title = title.clone();
            let preview = preview.clone();
            let apply_label = apply_label.clone();
            let cancel_label = cancel_label.clone();
            let level_label = level_label.clone();
            let empty_label = empty_label.clone();
            let close_cancel = close;
            let state = state;
            let status_text = status_text;
            let is_dirty = is_dirty;
            let roster_rev = roster_rev;
            let drafts_revision = drafts_revision;
            let selection = selection;
            let batch_open = batch_open;
            let batch_level = batch_level;
            let escape_close = batch_open;
            on_key_with(
                "escape",
                KeyOptions {
                    when: When::Always,
                    pass_through: false,
                    ..KeyOptions::default()
                },
                move |_| escape_close.set(false),
            );
            // Keep Tab inside the three explicit dialog stops. The field's two steppers stay
            // pointer targets; keyboard users edit the value directly.
            level_ref.on_focus_in(move || focus_slot.set(0));
            cancel_ref.on_focus_in(move || focus_slot.set(1));
            apply_ref.on_focus_in(move || focus_slot.set(2));
            for (keys, forward) in [("tab", true), ("shift+tab", false)] {
                on_key_with(
                    keys,
                    KeyOptions {
                        when: When::Always,
                        pass_through: false,
                        ..KeyOptions::default()
                    },
                    move |_| {
                        let slot = focus_slot.get();
                        let next = if forward {
                            (slot + 1) % 3
                        } else {
                            (slot + 2) % 3
                        };
                        focus_slot.set(next);
                        match next {
                            0 => level_ref.focus(),
                            1 => cancel_ref.focus(),
                            _ => apply_ref.focus(),
                        }
                    },
                );
            }
            form_dialog(title.clone(), move || close_cancel.set(false))
                .on_open(move |_: &()| {
                    focus_slot.set(0);
                    level_ref.focus();
                })
                .child(
                    view()
                        .flex_col()
                        .w(relative(0.9))
                        .max_w(px(420.0))
                        .p(px(20.0))
                        .bg(colors::BG_CARD)
                        .rounded_lg()
                        .border(px(1.0))
                        .border_color(colors::BORDER_DEFAULT)
                        .gap(px(12.0))
                        .child(
                            text(title.clone())
                                .text_lg()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(move || {
                                preview
                                    .replace("{count}", &selection.get().len().to_string())
                                    .replace("{level}", &batch_level.get().to_string())
                            })
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                        )
                        .child(
                            text(move || selected_target_preview(state, &selection.get()))
                                .text_xs()
                                .text_color(colors::TEXT_SECONDARY)
                                .truncate(),
                        )
                        .child(ui_number_input(
                            NumberInputProps::new(
                                batch_level,
                                1u8,
                                99u8,
                                1u8,
                                number_input_labels(state),
                                move |value| {
                                    batch_level.set(value);
                                    true
                                },
                            )
                            .display_label(level_label.clone())
                            .element_ref(&level_ref)
                            .replace_on_focus()
                            .steppers_focusable(false),
                        ))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_end()
                                .gap(px(8.0))
                                .child(
                                    ui_button(
                                        cancel_label.clone(),
                                        ButtonVariant::Secondary,
                                        ButtonSize::Sm,
                                        move || close_cancel.set(false),
                                    )
                                    .element_ref(&cancel_ref),
                                )
                                .child(
                                    ui_button(
                                        apply_label.clone(),
                                        ButtonVariant::Primary,
                                        ButtonSize::Sm,
                                        move || {
                                            if selection.get().is_empty() {
                                                status_text.set(Some((empty_label.clone(), true)));
                                                return;
                                            }
                                            let level = batch_level.get();
                                            let selected = selection.get();
                                            let (applied, failed_ids) =
                                                apply_level_to_selection(state, &selected, level);
                                            let failed = failed_ids.len();
                                            let dirty = state.with(|s| s.is_dirty());
                                            is_dirty.set(dirty);
                                            if applied > 0 {
                                                roster_rev.update(|revision| {
                                                    *revision = revision.wrapping_add(1)
                                                });
                                                drafts_revision.update(|revision| {
                                                    *revision = revision.wrapping_add(1)
                                                });
                                            }
                                            let message = if failed == 0 {
                                                state.with(|s| {
                                                    s.t("units.batch_applied")
                                                        .replace("{count}", &applied.to_string())
                                                })
                                            } else {
                                                state.with(|s| {
                                                    s.t("units.batch_partial")
                                                        .replace("{applied}", &applied.to_string())
                                                        .replace("{failed}", &failed.to_string())
                                                })
                                            };
                                            status_text.set(Some((message, failed > 0)));
                                            // A partial failure keeps exactly the records that were
                                            // not edited selected, so the user can retry without
                                            // re-selecting everything.
                                            if failed == 0 {
                                                selection.set(Vec::new());
                                            } else {
                                                selection.set(failed_ids);
                                            }
                                            batch_open.set(false);
                                        },
                                    )
                                    .element_ref(&apply_ref),
                                ),
                        ),
                )
        },
    )
}

fn selected_target_preview(state: Stored<AppState>, selection: &[OpaqueRecordId]) -> String {
    let names = state.with(|s| {
        let Some(file_id) = s.current_file_id else {
            return Vec::new();
        };
        let Some(document) = s
            .session
            .as_ref()
            .and_then(|session| session.get_document(file_id))
        else {
            return Vec::new();
        };
        selection
            .iter()
            .filter_map(|record_id| {
                let index = document.record_index.get_idx(*record_id)?;
                let unit = s.save_file.as_ref()?.unit_at(index).ok()?;
                Some(format!(
                    "#{:02} {} [record 0x{:016X}]",
                    index + 1,
                    s.unit_name(unit.person_id, Some(index)),
                    record_id.0
                ))
            })
            .collect::<Vec<_>>()
    });
    if names.is_empty() {
        return String::new();
    }
    format!("Targets: {}", names.join(", "))
}

fn apply_level_to_selection(
    state: Stored<AppState>,
    selection: &[OpaqueRecordId],
    level: u8,
) -> (usize, Vec<OpaqueRecordId>) {
    let mut applied = 0;
    let mut failed_ids = Vec::new();
    for &record_id in selection {
        let result = state.with(|s| {
            s.apply_record_numeric_edits(record_id, &[(NumericField::UnitLevel, i64::from(level))])
        });
        if result.is_ok() {
            // The domain edit supersedes any draft text for this field; leaving it would
            // restore the old text in the inspector and keep the field dirty.
            if let Some(key) = unit_draft_key(state, Some(record_id), "level") {
                state.with(|s| {
                    s.drafts.remove(&key);
                });
            }
            applied += 1;
        } else {
            failed_ids.push(record_id);
        }
    }
    (applied, failed_ids)
}

fn publish_roster_mutation(
    result: RosterMutationResult,
    dirty: bool,
    selected_unit: Signal<usize>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    roster_rev: Signal<usize>,
    drafts_revision: Signal<u64>,
) {
    match result {
        RosterMutationResult::Applied {
            message,
            selected_index,
        } => {
            selected_unit.set(selected_index);
            status_text.set(Some((message, false)));
        }
        RosterMutationResult::Failed { message } => {
            status_text.set(Some((message, true)));
        }
    }
    is_dirty.set(dirty);
    roster_rev.update(|revision| *revision = revision.wrapping_add(1));
    drafts_revision.update(|revision| *revision = revision.wrapping_add(1));
}
