//! Virtualized unit roster with stable-record selection, creation and batch editing.

use std::collections::BTreeSet;

use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::application::workspace::{FileId, NumericField, OpaqueRecordId};
use crate::state::{AppState, DocumentViewState, FeedbackStore, PreferencesStore, WorkspaceStore};
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, NumberInputProps, confirm_dialog,
    icon_check, icon_history, search_input_box_fluid, ui_button, ui_number_input,
    ui_selectable_row, ui_sheet, ui_virtual_list,
};
use crate::views::number_input_labels;

use super::new_unit::new_unit_dialog;

#[derive(Debug, Clone, PartialEq, Eq)]
struct RosterRow {
    index: usize,
    record: OpaqueRecordId,
    name: String,
    class_name: String,
    level: u8,
    person_id: u32,
}

fn rows(state: Stored<AppState>) -> Vec<RosterRow> {
    state.with(|app| {
        app.active_save()
            .and_then(|save| save.units().ok())
            .map(|units| {
                units
                    .into_iter()
                    .enumerate()
                    .filter_map(|(index, unit)| {
                        Some(RosterRow {
                            index,
                            record: app.unit_record_id(index)?,
                            name: app.unit_name(unit.person_id, Some(index)),
                            class_name: app.job_name(unit.active_class),
                            level: unit.level,
                            person_id: unit.person_id,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    })
}

/// Renders the roster inside a resizable panel or the compact expandable roster region.
pub fn render_roster_list(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    document: DocumentViewState,
    dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    revision: Signal<usize>,
    modal_open: Signal<bool>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let file_id = state.with(|app| app.current_file_id);
    let toolbar_snapshot = WorkspaceStore::get().snapshot;
    let dirty_records: Memo<BTreeSet<OpaqueRecordId>> = computed(move || {
        toolbar_snapshot.with(|snapshot| {
            snapshot
                .dirty_unit_records
                .iter()
                .filter_map(|(file, record)| (Some(*file) == file_id).then_some(*record))
                .collect()
        })
    });
    let selected = document.selected_unit;
    let query = document.roster_query;
    let sort = document.roster_sort;
    let scroll_offset = document.roster_scroll;
    let add_open = signal(false);
    let delete_open = signal(false);
    let batch_open = signal(false);
    let batch_level = signal(1u8);
    let multi = signal(false);
    let selection = signal(Vec::<OpaqueRecordId>::new());
    let delete_target = signal(None::<(FileId, OpaqueRecordId)>);
    let reveal = signal(None::<usize>);
    let add_ref = element_ref();
    let delete_ref = element_ref();
    let batch_ref = element_ref();
    let list_ref = element_ref();
    let search_ref = element_ref();
    let search_focused = signal(false);
    let navigation_active = signal(false);
    let viewport_height = signal(300.0f32);
    search_ref.on_focus_in(move || search_focused.set(true));
    search_ref.on_focus_out(move || search_focused.set(false));
    for (open, trigger) in [
        (add_open, add_ref),
        (delete_open, delete_ref),
        (batch_open, batch_ref),
    ] {
        let was_open = stored(false);
        effect(move || {
            let opened = open.get();
            if was_open.replace(opened) && !opened {
                trigger.focus();
            }
        });
    }
    effect(move || modal_open.set(add_open.get() || delete_open.get() || batch_open.get()));
    effect(move || {
        query.get();
        selection.set(Vec::new());
        navigation_active.set(false);
    });
    let all_rows = computed(move || {
        revision.get();
        drafts_revision.get();
        preferences.language.get();
        rows(state)
    });
    let previous_count = stored(None::<usize>);
    effect(move || {
        let count = all_rows.get().len();
        if previous_count
            .replace(Some(count))
            .is_some_and(|previous| previous != count)
        {
            selection.set(Vec::new());
        }
    });
    let visible = computed(move || {
        let needle = query.get().trim().to_lowercase();
        let mut rows = all_rows.get();
        rows.retain(|row| {
            needle.is_empty()
                || row.name.to_lowercase().contains(&needle)
                || row.class_name.to_lowercase().contains(&needle)
                || format!("0x{:x}", row.person_id).contains(&needle)
        });
        match sort.get() {
            1 => rows.sort_by(|left, right| {
                left.name
                    .cmp(&right.name)
                    .then_with(|| left.index.cmp(&right.index))
            }),
            2 => rows.sort_by(|left, right| {
                right
                    .level
                    .cmp(&left.level)
                    .then_with(|| left.index.cmp(&right.index))
            }),
            _ => {}
        }
        rows
    });
    effect(move || {
        let index = selected.get();
        if reveal
            .get_untracked()
            .is_some_and(|pending| pending != index)
        {
            reveal.set(None);
        }
    });
    effect(move || {
        if let Some(index) = reveal.get()
            && let Some(position) = visible.get().iter().position(|row| row.index == index)
        {
            list_ref.scroll_to_index(position as u32, Percentage(0.5), Points::ZERO, false);
            reveal.set(None);
        }
    });
    effect(move || {
        if !search_focused.get() || modal_open.get() {
            return;
        }
        for (key, step) in [
            ("down", 1isize),
            ("up", -1),
            ("pagedown", 6),
            ("pageup", -6),
        ] {
            on_key_with(
                key,
                KeyOptions {
                    when: When::Always,
                    ..KeyOptions::default()
                },
                move |_| {
                    let rows = visible.get_untracked();
                    if rows.is_empty() {
                        return;
                    }
                    navigation_active.set(true);
                    let current = rows
                        .iter()
                        .position(|row| row.index == selected.get_untracked())
                        .unwrap_or(0);
                    let paging = step.abs() > 1;
                    let step = if paging {
                        step.signum()
                            * (viewport_height.get_untracked()
                                / crate::theme::layout::ROSTER_ROW_HEIGHT)
                                .floor()
                                .max(1.0) as isize
                    } else {
                        step
                    };
                    let next = if paging {
                        (current as isize + step).clamp(0, rows.len() as isize - 1) as usize
                    } else {
                        (current as isize + step).rem_euclid(rows.len() as isize) as usize
                    };
                    selected.set(rows[next].index);
                    state.with(|app| app.selected_unit_idx = rows[next].index);
                    reveal.set(Some(rows[next].index));
                },
            );
        }
        for (key, last) in [("home", false), ("end", true)] {
            on_key_with(
                key,
                KeyOptions {
                    when: When::Always,
                    ..KeyOptions::default()
                },
                move |_| {
                    if !navigation_active.get_untracked() {
                        return;
                    }
                    let rows = visible.get_untracked();
                    if let Some(row) = if last { rows.last() } else { rows.first() } {
                        selected.set(row.index);
                        state.with(|app| app.selected_unit_idx = row.index);
                        reveal.set(Some(row.index));
                    }
                },
            );
        }
    });
    let initial_offset = scroll_offset.get_untracked();
    let restore_scroll = stored(true);
    let list = ui_virtual_list(
        move || visible.get().len(),
        move |position| {
            let row = computed(move || visible.with(|rows| rows.get(position.index()).cloned()));
            let identity =
                computed(move || row.with(|row| row.as_ref().map(|row| (row.record, row.index))));
            dynamic(move || {
                let Some((record, index)) = identity.get() else {
                    return view().into_element();
                };
                untracked(|| {
                    view()
                        .test_id(&format!("roster-row-{index}"))
                        .accessibility_state(move || AccessibilityState {
                            selected: if multi.get() {
                                selection.get().contains(&record)
                            } else {
                                selected.get() == index
                            },
                            ..AccessibilityState::default()
                        })
                        .child(ui_selectable_row(
                            move || {
                                if multi.get() {
                                    selection.get().contains(&record)
                                } else {
                                    selected.get() == index
                                }
                            },
                            move || {
                                let accessible_name = row
                                    .with(|row| row.as_ref().map(|row| row.name.clone()))
                                    .unwrap_or_default();
                                if dirty_records.with(|records| records.contains(&record)) {
                                    format!(
                                        "{accessible_name} · {}",
                                        preferences.text("units.unsaved_changes")
                                    )
                                } else {
                                    accessible_name.clone()
                                }
                            },
                            move || {
                                if multi.get_untracked() {
                                    selection.update(|records| {
                                        if records.contains(&record) {
                                            records.retain(|entry| *entry != record);
                                        } else {
                                            records.push(record);
                                        }
                                    });
                                } else {
                                    selected.set(index);
                                    state.with(|app| app.selected_unit_idx = index);
                                }
                            },
                            view()
                                .h(px(crate::theme::layout::CONTROL_HEIGHT))
                                .flex_col()
                                .justify_center()
                                .gap_1()
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            text(move || {
                                                row.with(|row| {
                                                    row.as_ref().map(|row| row.name.clone())
                                                })
                                                .unwrap_or_default()
                                            })
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .truncate()
                                            .flex_1(),
                                        )
                                        .child(
                                            text(move || {
                                                format!(
                                                    "{} {}",
                                                    preferences.text("units.level"),
                                                    row.with(|row| row
                                                        .as_ref()
                                                        .map(|row| row.level))
                                                        .unwrap_or_default()
                                                )
                                            })
                                            .text_xs()
                                            .font_family("monospace"),
                                        )
                                        .child(when(
                                            move || {
                                                dirty_records
                                                    .with(|records| records.contains(&record))
                                            },
                                            move || {
                                                view()
                                                    .test_id(&format!("roster-dirty-{index}"))
                                                    .role(AccessibilityRole::Image)
                                                    .label(move || {
                                                        preferences.text("units.unsaved_changes")
                                                    })
                                                    .text_color(colors::STATUS_WARNING)
                                                    .child(icon_history(14.0))
                                            },
                                        ))
                                        .child(when(
                                            move || {
                                                multi.get() && selection.get().contains(&record)
                                            },
                                            || icon_check(14.0),
                                        )),
                                )
                                .child(
                                    text(move || {
                                        row.with(|row| {
                                            row.as_ref().map(|row| row.class_name.clone())
                                        })
                                        .unwrap_or_default()
                                    })
                                    .text_xs()
                                    .truncate()
                                    .text_color(colors::TEXT_MUTED),
                                ),
                        ))
                        .into_element()
                })
            })
        },
    )
    .keys(move || {
        visible
            .get()
            .into_iter()
            .map(|row| row.record)
            .collect::<Vec<_>>()
    })
    .estimated_item_size(px(crate::theme::layout::ROSTER_ROW_HEIGHT))
    .initial_scroll_index(
        (initial_offset / crate::theme::layout::ROSTER_ROW_HEIGHT).max(0.0) as usize,
    )
    .element_ref(&list_ref)
    .test_id("unit-roster-scroll")
    .on_layout(move |bounds: &Bounds<Points>| {
        viewport_height.set(bounds.size.height.0);
        if restore_scroll.replace(false) {
            list_ref.scroll_to_offset(px(initial_offset), false);
        }
    })
    .on_scroll(move |event: &ScrollEvent| scroll_offset.set(event.offset.y.0))
    .empty(
        view()
            .p_3()
            .child(text(move || preferences.text("units.filter_no_matches")).text_xs()),
    );

    view()
        .flex_col()
        .h_full()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .p_2()
        .gap_2()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    text(move || preferences.text("units.roster_title"))
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .flex_1()
                        .truncate(),
                )
                .child(
                    text(move || {
                        preferences
                            .text("units.units_count")
                            .replace("{count}", &all_rows.get().len().to_string())
                    })
                    .text_xs()
                    .text_color(colors::TEXT_MUTED),
                ),
        )
        .child(
            view()
                .flex_row()
                .gap_1()
                .child(
                    view().test_id("roster-add").flex_1().child(
                        ui_button(
                            move || preferences.text("units.new_unit"),
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || add_open.set(true),
                        )
                        .element_ref(&add_ref)
                        .disabled(move || all_rows.get().is_empty()),
                    ),
                )
                .child(
                    view().test_id("roster-delete").flex_1().child(
                        ui_button(
                            move || {
                                if multi.get() {
                                    preferences
                                        .text("units.delete_inspected")
                                        .replace("{index}", &format!("{:02}", selected.get() + 1))
                                } else {
                                    preferences.text("units.delete_unit")
                                }
                            },
                            ButtonVariant::DangerGhost,
                            ButtonSize::Sm,
                            move || {
                                delete_target.set(state.with(|app| {
                                    app.current_file_id
                                        .zip(app.unit_record_id(selected.get_untracked()))
                                }));
                                delete_open.set(delete_target.get_untracked().is_some());
                            },
                        )
                        .element_ref(&delete_ref)
                        .disabled(move || all_rows.get().is_empty()),
                    ),
                ),
        )
        .child(when(
            move || !all_rows.get().is_empty(),
            move || {
                view()
                    .element_ref(&search_ref)
                    .child(search_input_box_fluid(
                        move || preferences.text("units.filter_placeholder"),
                        move || preferences.text("units.filter_label"),
                        query,
                        true,
                    ))
            },
        ))
        .child(
            view()
                .flex_row()
                .gap_1()
                .child(ui_button(
                    move || {
                        preferences.text(if multi.get() {
                            "units.done_selecting"
                        } else {
                            "units.select_multiple"
                        })
                    },
                    ButtonVariant::Ghost,
                    ButtonSize::Sm,
                    move || {
                        multi.set(!multi.get());
                        selection.set(Vec::new());
                    },
                ))
                .child(ui_button(
                    move || {
                        preferences.text(match sort.get() {
                            1 => "units.sort_name",
                            2 => "units.sort_level",
                            _ => "units.sort_record",
                        })
                    },
                    ButtonVariant::Ghost,
                    ButtonSize::Sm,
                    move || sort.set((sort.get() + 1) % 3),
                )),
        )
        .child(when(
            move || !query.get().is_empty(),
            move || {
                view()
                    .flex_col()
                    .gap_1()
                    .child(when(
                        move || !visible.get().iter().any(|row| row.index == selected.get()),
                        move || {
                            text(move || preferences.text("units.filtered_out"))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED)
                        },
                    ))
                    .child(ui_button(
                        move || preferences.text("units.clear_filter"),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || {
                            query.set(String::new());
                            reveal.set(Some(selected.get_untracked()));
                        },
                    ))
            },
        ))
        .child(when(
            move || multi.get(),
            move || {
                view()
                    .flex_col()
                    .gap_1()
                    .child(
                        text(move || {
                            preferences
                                .text("units.selected_count")
                                .replace("{count}", &selection.get().len().to_string())
                        })
                        .text_xs(),
                    )
                    .child(
                        ui_button(
                            move || preferences.text("units.batch_edit"),
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || batch_open.set(true),
                        )
                        .element_ref(&batch_ref)
                        .disabled(move || selection.get().is_empty()),
                    )
                    .child(ui_button(
                        move || preferences.text("units.clear_selection"),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || selection.set(Vec::new()),
                    ))
            },
        ))
        .child(list)
        .child(new_unit_dialog(
            state, feedback, dirty, add_open, selected, revision, reveal,
        ))
        .child(confirm_dialog(
            delete_open,
            move || {
                ConfirmDialogProps::localized(
                    preferences.text("units.delete_dialog_title"),
                    state.with(|app| {
                        let name = all_rows
                            .get_untracked()
                            .iter()
                            .find(|row| row.index == selected.get_untracked())
                            .map(|row| row.name.clone())
                            .unwrap_or_default();
                        preferences
                            .text("units.delete_dialog_desc")
                            .replace("{unit}", &name)
                            .replace("{file}", &app.active_slot_name())
                    }),
                    DialogVariant::Danger,
                    preferences.text("units.delete_unit"),
                    |key| preferences.text(key),
                )
            },
            move || {
                let result = state.with(|app| {
                    let Some((file, record)) = delete_target.get_untracked() else {
                        return Err(preferences.text("units.units_mutation_failed"));
                    };
                    if app.current_file_id != Some(file) {
                        return Err(preferences.text("editor.action_error.stale.binding_changed"));
                    }
                    app.delete_unit(record)
                });
                match result {
                    Ok(index) => {
                        selected.set(index);
                        selection.set(Vec::new());
                        revision.update(|value| *value = value.wrapping_add(1));
                        dirty.set(state.with(|app| app.is_dirty()));
                        feedback.success(preferences.text("units.units_deleted"));
                    }
                    Err(message) => feedback.error(message),
                }
            },
            || {},
        ))
        .child(when(
            move || batch_open.get(),
            move || {
                let file = state.with(|app| app.current_file_id);
                let error = signal(None::<String>);
                let draft_level = signal(None::<u8>);
                let draft_valid = signal(true);
                let level_ref = element_ref();
                let focused_once = stored(false);
                batch_level.set(1);
                ui_sheet(
                    batch_open,
                    move || preferences.text("units.batch_title"),
                    move || preferences.text("action.dismiss"),
                    view()
                        .flex_col()
                        .gap_3()
                        .on_layout(move |_: &Bounds<Points>| {
                            if !focused_once.replace(true) {
                                level_ref.focus();
                            }
                        })
                        .child(
                            text(move || {
                                preferences
                                    .text("units.batch_preview")
                                    .replace(
                                        "{level}",
                                        &draft_level
                                            .get()
                                            .unwrap_or_else(|| batch_level.get())
                                            .to_string(),
                                    )
                                    .replace("{count}", &selection.get().len().to_string())
                            })
                            .text_xs(),
                        )
                        .child(ui_number_input(
                            NumberInputProps::new(
                                batch_level,
                                1u8,
                                99u8,
                                1u8,
                                number_input_labels(state),
                                |_| true,
                            )
                            .accessibility_label(move || preferences.text("units.level"))
                            .element_ref(&level_ref)
                            .replace_on_focus()
                            .steppers_focusable(false)
                            .on_draft(Box::new(move |raw, invalid| {
                                draft_valid.set(!invalid);
                                draft_level.set(raw.and_then(|raw| raw.trim().parse().ok()));
                            })),
                        ))
                        .child(when(
                            move || error.get().is_some(),
                            move || {
                                text(move || error.get().unwrap_or_default())
                                    .text_xs()
                                    .text_color(colors::STATUS_ERROR)
                            },
                        ))
                        .child(ui_button(
                            move || preferences.text("action.cancel"),
                            ButtonVariant::Secondary,
                            ButtonSize::Md,
                            move || batch_open.set(false),
                        ))
                        .child(
                            ui_button(
                                move || preferences.text("units.batch_apply"),
                                ButtonVariant::Primary,
                                ButtonSize::Md,
                                move || {
                                    if !draft_valid.get_untracked() {
                                        return;
                                    }
                                    let level = draft_level
                                        .get_untracked()
                                        .unwrap_or_else(|| batch_level.get_untracked());
                                    let targets = selection.get_untracked();
                                    let mut failures = Vec::new();
                                    for record in &targets {
                                        let result = state.with(|app| {
                                            if app.current_file_id != file {
                                                return Err(preferences.text(
                                                    "editor.action_error.stale.binding_changed",
                                                ));
                                            }
                                            app.apply_record_numeric_edits(
                                                *record,
                                                &[(NumericField::UnitLevel, i64::from(level))],
                                            )
                                        });
                                        if let Err(message) = result {
                                            failures.push(*record);
                                            tracing::warn!(%message, "batch character level edit failed");
                                            error.set(Some(preferences.text("status.command_failed")));
                                        } else {
                                            state.with(|app| {
                                                if let Some(file) = file {
                                                    app.drafts.remove_field(
                                                    file,
                                                    &crate::application::workspace::FieldId::new(
                                                        "unit.level",
                                                    ),
                                                    Some(*record),
                                                );
                                                }
                                            });
                                        }
                                    }
                                    selection.set(failures.clone());
                                    dirty.set(state.with(|app| app.is_dirty()));
                                    revision.update(|value| *value = value.wrapping_add(1));
                                    drafts_revision.update(|value| *value = value.wrapping_add(1));
                                    if failures.is_empty() {
                                        batch_open.set(false);
                                        feedback.success(
                                            preferences
                                                .text("units.batch_applied")
                                                .replace("{count}", &targets.len().to_string()),
                                        );
                                    }
                                },
                            )
                            .disabled(move || !draft_valid.get() || selection.get().is_empty()),
                        ),
                    || {},
                )
            },
        ))
}
