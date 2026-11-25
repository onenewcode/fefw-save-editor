//! New-record dialog for adding a character that already exists in the game catalog.
//!
//! The flow never invents an identity: the character comes from the active language catalog's
//! real PID hashes and the class comes from the same catalog (defaulting to a native class the
//! file already uses). The record itself starts from a blank, documented baseline; the dialog
//! states that baseline and shows the character/class choices before the user confirms, then
//! publishes a normal workspace edit.

use std::rc::Rc;

use crate::application::workspace::{FileId, OpaqueRecordId};
use fefw_assets::{JobChoice, UnitChoice};
use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, form_dialog, text_input_with_edit, ui_badge,
    ui_button, ui_unfocusable_icon_button,
};

/// How many filtered rows the picker renders at once; the field says how to narrow the rest.
const CHOICE_RESULT_LIMIT: usize = 120;

fn result_note(template: &str, shown: usize, matched: usize) -> Option<String> {
    (shown < matched).then(|| template.replace("{count}", &shown.to_string()))
}

fn choice_row(
    selected: bool,
    highlighted: bool,
    title: String,
    on_press: Rc<dyn Fn()>,
) -> impl IntoElement {
    let accessible = if selected {
        format!("{title} ✓")
    } else {
        title.clone()
    };
    view()
        // Rows are pointer targets plus the arrow-key highlight, not individual Tab stops: the
        // dialog's predictable focus order is search -> search -> Cancel -> Add.
        .focusable(false)
        .role(AccessibilityRole::Button)
        .w_full()
        .px(px(8.0))
        .py(px(5.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(move || {
            if selected || highlighted {
                colors::BORDER_DEFAULT
            } else {
                colors::TRANSPARENT
            }
        })
        .bg(move || {
            if selected {
                colors::BG_BTN_SECONDARY
            } else if highlighted {
                colors::BG_BTN_GHOST_HOVER
            } else {
                colors::TRANSPARENT
            }
        })
        .hover(|style| style.bg(colors::BG_BTN_GHOST_HOVER))
        .focus_visible(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .label(accessible)
        .on_press(move |_: &()| on_press())
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    text(title)
                        .flex_1()
                        .min_w(px(0.0))
                        .text_sm()
                        .text_color(colors::TEXT_PRIMARY)
                        .truncate(),
                )
                .child(
                    text(if selected { "✓" } else { "" })
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_ACCENT),
                ),
        )
}

/// Rendered row height: 20pt line + 5pt vertical padding on each side + 1pt borders.
const CHOICE_ROW_HEIGHT: f32 = 32.0;
/// Gap between rows in both choice lists.
const CHOICE_ROW_GAP: f32 = 2.0;
/// Height of each choice list viewport.
const CHOICE_VIEWPORT_HEIGHT: f32 = 240.0;
/// Distance between two row tops, including the list gap.
const CHOICE_ROW_PITCH: f32 = CHOICE_ROW_HEIGHT + CHOICE_ROW_GAP;

fn filtered_characters(query: &str, choices: &[UnitChoice]) -> Vec<UnitChoice> {
    let query = query.to_lowercase();
    choices
        .iter()
        .filter(|choice| {
            query.is_empty()
                || choice.name.to_lowercase().contains(&query)
                || choice.pid.to_lowercase().contains(&query)
        })
        .take(CHOICE_RESULT_LIMIT)
        .cloned()
        .collect()
}

fn filtered_classes(query: &str, choices: &[JobChoice]) -> Vec<JobChoice> {
    let query = query.to_lowercase();
    choices
        .iter()
        .filter(|choice| {
            query.is_empty()
                || choice.name.to_lowercase().contains(&query)
                || choice.jid.to_lowercase().contains(&query)
        })
        .take(CHOICE_RESULT_LIMIT)
        .cloned()
        .collect()
}

/// Moves a highlighted index with wrap-around; the first Down picks index 0 and the first Up
/// picks the last match.
fn step_highlight(current: Option<usize>, len: usize, delta: i32) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match current {
        Some(index) if delta > 0 => (index + 1) % len,
        Some(index) => (index + len - 1) % len,
        None if delta > 0 => 0,
        None => len - 1,
    })
}

fn scroll_offset(index: usize) -> f32 {
    (index as f32 * CHOICE_ROW_PITCH - (CHOICE_VIEWPORT_HEIGHT - CHOICE_ROW_PITCH) / 2.0).max(0.0)
}

fn scroll_highlight(scroll_ref: &ElementRef, index: usize) {
    scroll_ref.scroll_to_offset(px(scroll_offset(index)), true);
}

/// Renders the modal new-record dialog.
pub fn new_unit_dialog(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    is_open: Signal<bool>,
    selected_unit: Signal<usize>,
    roster_rev: Signal<usize>,
    reveal_selected: Signal<Option<usize>>,
) -> impl IntoElement {
    let character_query = signal(String::new());
    let class_query = signal(String::new());
    let character_choices = signal(Vec::<UnitChoice>::new());
    let class_choices = signal(Vec::<JobChoice>::new());
    let selected_character = signal(None::<u32>);
    let selected_class = signal(None::<u32>);
    let template_file = signal(None::<FileId>);
    let template_record = signal(None::<OpaqueRecordId>);
    let message = signal(None::<String>);
    let catalog_available = signal(true);
    let character_highlight = signal(None::<usize>);
    let class_highlight = signal(None::<usize>);
    let character_scroll_ref = element_ref();
    let class_scroll_ref = element_ref();
    let character_search_ref = element_ref();
    let class_search_ref = element_ref();
    // Which control owns the keyboard: 0 = character search, 1 = class search, 2 = class just
    // chosen, 3 = Cancel, 4 = Add. Search `on_focus` sets 0/1; Tab tracking moves
    // 0 -> 1 -> 3 -> 4 and wraps 4 -> 0. The header close is not a Tab stop. Arrows only act
    // on the searches, and Return at 3/4 is left to the focused button.
    let active_choice_list = signal(0usize);
    // True only between choosing a class and the next navigation/editing key: Return then
    // confirms; any arrow, Tab, caret movement or edit disarms it.
    let confirm_armed = signal(false);
    effect(move || {
        character_query.get();
        character_highlight.set(None);
    });
    effect(move || {
        class_query.get();
        class_highlight.set(None);
    });

    let (
        title,
        desc,
        character_label,
        class_label,
        character_placeholder,
        class_placeholder,
        no_matches,
        all_present,
        limit_note,
        template_reset_note,
        cancel_label,
        dismiss_label,
        confirm_label,
        missing_character,
        unavailable,
    ) = state.with(|s| {
        (
            s.t("units.new_unit_dialog_title"),
            s.t("units.new_unit_dialog_desc"),
            s.t("units.new_unit_character"),
            s.t("units.new_unit_class"),
            s.t("units.new_unit_character_search"),
            s.t("units.new_unit_class_search"),
            s.t("units.new_unit_no_matches"),
            s.t("units.new_unit_all_present"),
            s.t("units.new_unit_result_limit"),
            s.t("units.new_unit_template_reset"),
            s.t("action.cancel"),
            s.t("action.dismiss"),
            s.t("units.new_unit_confirm"),
            s.t("units.new_unit_missing_character"),
            s.t("units.new_unit_catalog_unavailable"),
        )
    });

    let reset = {
        Rc::new(move || {
            character_query.set(String::new());
            class_query.set(String::new());
            character_highlight.set(None);
            class_highlight.set(None);
            active_choice_list.set(0);
            confirm_armed.set(false);
            message.set(None);
            let template_class = state.with(|s| {
                s.save_file
                    .as_ref()
                    .and_then(|save| save.unit_at(selected_unit.get()).ok())
                    .map(|unit| unit.active_class)
            });
            template_file.set(state.with(|s| s.current_file_id));
            template_record.set(state.with(|s| s.unit_record_id(selected_unit.get())));
            selected_class.set(template_class);
            selected_character.set(None);
            let (characters, classes, existing) = state.with(|s| {
                (
                    s.character_choices(),
                    s.class_choices(),
                    s.existing_unit_person_ids(),
                )
            });
            let catalog_present = !characters.is_empty();
            let characters: Vec<UnitChoice> = characters
                .into_iter()
                .filter(|choice| !existing.contains(&choice.hash))
                .collect();
            catalog_available.set(catalog_present);
            // Classes the loaded save already uses come first: they are proven playable with
            // these records, and the full catalog still follows for search.
            let used_classes: std::collections::HashSet<u32> = state.with(|s| {
                s.save_file
                    .as_ref()
                    .and_then(|save| save.units().ok())
                    .map(|units| units.iter().map(|unit| unit.active_class).collect())
                    .unwrap_or_default()
            });
            let (used, rest): (Vec<JobChoice>, Vec<JobChoice>) = classes
                .into_iter()
                .partition(|choice| used_classes.contains(&choice.hash));
            let classes: Vec<JobChoice> = used.into_iter().chain(rest).collect();
            character_choices.set(characters);
            class_choices.set(classes);
        }) as Rc<dyn Fn()>
    };

    let close = {
        let reset = reset.clone();
        Rc::new(move || {
            is_open.set(false);
            reset();
        }) as Rc<dyn Fn()>
    };

    let select_character = Rc::new(move |hash: u32| {
        selected_character.set(Some(hash));
        character_highlight.set(None);
        active_choice_list.set(0);
        confirm_armed.set(false);
        message.set(None);
    });
    let select_class = Rc::new(move |hash: u32| {
        selected_class.set(Some(hash));
        class_highlight.set(None);
        active_choice_list.set(1);
        confirm_armed.set(false);
        message.set(None);
    });

    let create = {
        let reset = reset.clone();
        let missing_character = missing_character.clone();
        let all_present_message = all_present.clone();
        let unavailable_message = unavailable.clone();
        Rc::new(move || {
            // There is nothing selectable when the catalog is missing or every character is
            // already present; report that reason instead of "select a character".
            if !catalog_available.get() {
                message.set(Some(unavailable_message.clone()));
                return;
            }
            if character_choices.get().is_empty() {
                message.set(Some(all_present_message.clone()));
                return;
            }
            let Some(character_hash) = selected_character.get() else {
                message.set(Some(missing_character.clone()));
                return;
            };
            let template_idx = selected_unit.get();
            let template_still_current = state.with(|s| {
                s.current_file_id == template_file.get()
                    && s.unit_record_id(template_idx) == template_record.get()
            });
            if !template_still_current {
                message.set(Some(state.with(|s| s.t("units.units_mutation_failed"))));
                return;
            }
            let class_hash = selected_class.get().or_else(|| {
                state.with(|s| {
                    s.save_file
                        .as_ref()
                        .and_then(|save| save.unit_at(template_idx).ok())
                        .map(|unit| unit.active_class)
                })
            });
            let Some(class_hash) = class_hash else {
                message.set(Some(
                    state.with(|s| s.t("units.new_unit_class_unavailable")),
                ));
                return;
            };
            let character_name = state.with(|s| s.unit_name(character_hash, None));
            match state.with(|s| s.create_unit(template_idx, character_hash, class_hash)) {
                Ok(selected_index) => {
                    let dirty = state.with(|s| s.is_dirty());
                    let success_message = state
                        .with(|s| s.t("units.new_unit_created_named"))
                        .replace("{name}", &character_name);
                    selected_unit.set(selected_index);
                    reveal_selected.set(Some(selected_index));
                    is_dirty.set(dirty);
                    roster_rev.update(|revision| *revision = revision.wrapping_add(1));
                    status_text.set(Some((success_message, false)));
                    is_open.set(false);
                    reset();
                }
                Err(error) => {
                    tracing::warn!(%error, "failed to create a unit from the catalog picker");
                    // A concurrent edit can remove the identity from the working save after the
                    // list was built; surface the duplicate rule instead of a generic failure.
                    let duplicate =
                        state.with(|s| s.existing_unit_person_ids().contains(&character_hash));
                    let key = if duplicate {
                        "units.new_unit_duplicate"
                    } else {
                        "units.units_mutation_failed"
                    };
                    message.set(Some(state.with(|s| s.t(key))));
                }
            }
        }) as Rc<dyn Fn()>
    };

    // Keyboard path for both lists: 0 = character search, 1 = class search, 2 = class just
    // chosen and Return may confirm, 3 = Cancel focused, 4 = Add focused. Down/Up wrap the
    // highlight only while a search owns focus; Return chooses a highlighted row in the
    // searches and passes through to the focused button at 3/4.
    {
        let select_character = select_character.clone();
        let select_class = select_class.clone();
        let create = create.clone();
        let step_list = move |delta: i32| {
            if !is_open.get() {
                return;
            }
            confirm_armed.set(false);
            if active_choice_list.get() == 2 {
                // Keep the chosen class visible; arrows resume browsing the class list.
                active_choice_list.set(1);
            }
            if active_choice_list.get() == 0 {
                let len =
                    filtered_characters(&character_query.get(), &character_choices.get()).len();
                let next = step_highlight(character_highlight.get(), len, delta);
                character_highlight.set(next);
                if let Some(index) = next {
                    scroll_highlight(&character_scroll_ref, index);
                }
            } else if active_choice_list.get() == 1 {
                let len = filtered_classes(&class_query.get(), &class_choices.get()).len();
                let next = step_highlight(class_highlight.get(), len, delta);
                class_highlight.set(next);
                if let Some(index) = next {
                    scroll_highlight(&class_scroll_ref, index);
                }
            }
        };
        let step_down = step_list;
        let step_up = step_list;
        on_key_with(
            "down",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| step_down(1),
        );
        on_key_with(
            "up",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| step_up(-1),
        );
        // Rows are not Tab stops, so Tab from the class search lands on Cancel and the next
        // Tab lands on Add. Track those stops to keep arrows off buttons and to disarm the
        // one-key confirm; Return itself is handled by whichever button has focus.
        for (keys, forward) in [("tab", true), ("shift+tab", false)] {
            on_key_with(
                keys,
                KeyOptions {
                    when: When::Always,
                    pass_through: true,
                    ..KeyOptions::default()
                },
                move |_| {
                    if !is_open.get() {
                        return;
                    }
                    confirm_armed.set(false);
                    let next = match (forward, active_choice_list.get()) {
                        (true, 0) => 1,
                        (true, 1 | 2) => 3,
                        (true, 3) => 4,
                        (true, 4) => 0,
                        (false, 0) => 4,
                        (false, 1 | 2) => 0,
                        (false, 3) => 1,
                        (false, 4) => 3,
                        _ => 0,
                    };
                    active_choice_list.set(next);
                },
            );
        }
        for keys in ["left", "right", "home", "end", "pageup", "pagedown"] {
            on_key_with(
                keys,
                KeyOptions {
                    when: When::Always,
                    pass_through: true,
                    ..KeyOptions::default()
                },
                move |_| {
                    if is_open.get() {
                        confirm_armed.set(false);
                    }
                },
            );
        }
        on_key_with(
            "return",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                if !is_open.get() {
                    return;
                }
                if active_choice_list.get() == 2 {
                    if confirm_armed.get() {
                        confirm_armed.set(false);
                        create();
                    }
                    return;
                }
                if active_choice_list.get() >= 3 {
                    return;
                }
                if active_choice_list.get() == 0 {
                    let Some(index) = character_highlight.get() else {
                        return;
                    };
                    let choices =
                        filtered_characters(&character_query.get(), &character_choices.get());
                    if let Some(choice) = choices.get(index) {
                        select_character(choice.hash);
                        active_choice_list.set(1);
                        class_search_ref.focus();
                    }
                } else if active_choice_list.get() == 1 {
                    let Some(index) = class_highlight.get() else {
                        return;
                    };
                    let choices = filtered_classes(&class_query.get(), &class_choices.get());
                    if let Some(choice) = choices.get(index) {
                        select_class(choice.hash);
                        active_choice_list.set(2);
                        confirm_armed.set(true);
                    }
                }
            },
        );
    }

    when(move || is_open.get(), {
        let reset = reset.clone();
        let close = close.clone();
        let create = create.clone();
        move || {
            let search_ref_open = character_search_ref;
            let close_open = close.clone();
            let close_header = close.clone();
            let close_footer = close.clone();
            let reset_for_open = reset.clone();
            let create_button = create.clone();

            let character_list = {
                let select_character = select_character.clone();
                let no_matches = no_matches.clone();
                let all_present = all_present.clone();
                let unavailable = unavailable.clone();
                let limit_note = limit_note.clone();
                dynamic(move || {
                    let query = character_query.get();
                    let choices = character_choices.get();
                    let choices_empty = choices.is_empty();
                    let total = choices
                        .iter()
                        .filter(|choice| {
                            let query = query.to_lowercase();
                            query.is_empty()
                                || choice.name.to_lowercase().contains(&query)
                                || choice.pid.to_lowercase().contains(&query)
                        })
                        .count();
                    let filtered = filtered_characters(&query, &choices);
                    let shown = filtered.len();
                    let mut list = view().flex_col().w_full().gap(px(2.0));
                    if filtered.is_empty() {
                        let note = if !catalog_available.get() {
                            unavailable.clone()
                        } else if choices_empty {
                            all_present.clone()
                        } else {
                            no_matches.clone()
                        };
                        list = list.child(text(note).text_xs().text_color(colors::TEXT_MUTED));
                    }
                    for (index, choice) in filtered.into_iter().enumerate() {
                        let hash = choice.hash;
                        let select = select_character.clone();
                        list = list.child(dynamic(move || {
                            let is_selected = selected_character.get() == Some(hash);
                            let is_highlighted = character_highlight.get() == Some(index);
                            let select = select.clone();
                            choice_row(
                                is_selected,
                                is_highlighted,
                                choice.name.clone(),
                                Rc::new(move || select(hash)),
                            )
                        }));
                    }
                    let note = result_note(&limit_note, shown, total);
                    view()
                        .flex_col()
                        .w_full()
                        .gap(px(4.0))
                        .child(
                            scroll()
                                .element_ref(&character_scroll_ref)
                                .max_h(px(CHOICE_VIEWPORT_HEIGHT))
                                .flex_col()
                                .child(list),
                        )
                        .child(match note {
                            Some(note) => text(note).text_xs().text_color(colors::TEXT_MUTED),
                            None => text("").text_xs(),
                        })
                })
            };

            let class_list = {
                let select_class = select_class.clone();
                let no_matches = no_matches.clone();
                let limit_note = limit_note.clone();
                dynamic(move || {
                    let query = class_query.get();
                    let choices = class_choices.get();
                    let total = choices
                        .iter()
                        .filter(|choice| {
                            let query = query.to_lowercase();
                            query.is_empty()
                                || choice.name.to_lowercase().contains(&query)
                                || choice.jid.to_lowercase().contains(&query)
                        })
                        .count();
                    let filtered = filtered_classes(&query, &choices);
                    let shown = filtered.len();
                    let mut list = view().flex_col().w_full().gap(px(2.0));
                    if filtered.is_empty() {
                        list = list.child(
                            text(no_matches.clone())
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        );
                    }
                    for (index, choice) in filtered.into_iter().enumerate() {
                        let hash = choice.hash;
                        let select = select_class.clone();
                        list = list.child(dynamic(move || {
                            let is_selected = selected_class.get() == Some(hash);
                            let is_highlighted = class_highlight.get() == Some(index);
                            let select = select.clone();
                            choice_row(
                                is_selected,
                                is_highlighted,
                                choice.name.clone(),
                                Rc::new(move || select(hash)),
                            )
                        }));
                    }
                    let note = result_note(&limit_note, shown, total);
                    view()
                        .flex_col()
                        .w_full()
                        .gap(px(4.0))
                        .child(
                            scroll()
                                .element_ref(&class_scroll_ref)
                                .max_h(px(CHOICE_VIEWPORT_HEIGHT))
                                .flex_col()
                                .child(list),
                        )
                        .child(match note {
                            Some(note) => text(note).text_xs().text_color(colors::TEXT_MUTED),
                            None => text("").text_xs(),
                        })
                })
            };

            // The app-level Escape hook handles numeric drafts and consumes the key, so the
            // dialog binds its own newer Escape to close itself.
            let escape_close = close_open.clone();
            on_key_with(
                "escape",
                KeyOptions {
                    when: When::Always,
                    pass_through: false,
                    ..KeyOptions::default()
                },
                move |_| escape_close(),
            );
            // Escape is handled by the binding above so exactly one path dismisses the
            // dialog; the native default would run a second close.
            form_dialog(title.clone(), move || close_open())
                .on_open(move |_: &()| {
                    reset_for_open();
                    active_choice_list.set(0);
                    confirm_armed.set(false);
                    search_ref_open.focus();
                })
                .child(
                    view()
                        .flex_col()
                        .w(relative(0.94))
                        .max_w(px(780.0))
                        .max_h(relative(0.9))
                        .p(px(20.0))
                        .bg(colors::BG_CARD)
                        .rounded_lg()
                        .border(px(1.0))
                        .border_color(colors::BORDER_DEFAULT)
                        .gap(px(14.0))
                        .child(
                            view()
                                .flex_row()
                                .items_start()
                                .justify_between()
                                .gap(px(12.0))
                                .child(
                                    view()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .flex_col()
                                        .gap(px(3.0))
                                        .child(
                                            text(title.clone())
                                                .w_full()
                                                .text_base()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(colors::TEXT_HEADING)
                                                .truncate(),
                                        )
                                        .child(
                                            text(desc.clone())
                                                .w_full()
                                                .text_xs()
                                                .text_color(colors::TEXT_MUTED)
                                                .truncate(),
                                        ),
                                )
                                .child(ui_unfocusable_icon_button(
                                    dismiss_label.clone(),
                                    move || close_header(),
                                )),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_start()
                                .gap(px(16.0))
                                .child(
                                    view()
                                        .flex_col()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .gap(px(6.0))
                                        .child(
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(6.0))
                                                .child(dynamic({
                                                    let label = character_label.clone();
                                                    move || {
                                                        let heading =
                                                            selected_character.get().map_or_else(
                                                                || label.clone(),
                                                                |hash| {
                                                                    format!(
                                                                        "{label} · {}",
                                                                        state.with(|s| {
                                                                            s.unit_name(hash, None)
                                                                        })
                                                                    )
                                                                },
                                                            );
                                                        text(heading)
                                                            .text_sm()
                                                            .font_weight(FontWeight::BOLD)
                                                            .text_color(colors::TEXT_HEADING)
                                                    }
                                                }))
                                                .child(ui_badge(
                                                    move || {
                                                        let choices = character_choices.get();
                                                        let total = choices.len();
                                                        let query =
                                                            character_query.get().to_lowercase();
                                                        if query.is_empty() {
                                                            return total.to_string();
                                                        }
                                                        let matched = choices
                                                            .iter()
                                                            .filter(|choice| {
                                                                choice
                                                                    .name
                                                                    .to_lowercase()
                                                                    .contains(&query)
                                                                    || choice
                                                                        .pid
                                                                        .to_lowercase()
                                                                        .contains(&query)
                                                            })
                                                            .count();
                                                        format!("{matched}/{total}")
                                                    },
                                                    BadgeVariant::Default,
                                                )),
                                        )
                                        .child(
                                            text_input_with_edit(
                                                character_label.clone(),
                                                character_placeholder.clone(),
                                                character_query,
                                                move |_| {
                                                    active_choice_list.set(0);
                                                    confirm_armed.set(false);
                                                },
                                            )
                                            .on_focus(move |_: &()| {
                                                active_choice_list.set(0);
                                                confirm_armed.set(false);
                                            })
                                            .element_ref(&character_search_ref),
                                        )
                                        .child(character_list),
                                )
                                .child(
                                    view()
                                        .flex_col()
                                        .w(px(280.0))
                                        .gap(px(6.0))
                                        .child(
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(6.0))
                                                .child(dynamic({
                                                    let label = class_label.clone();
                                                    move || {
                                                        let heading =
                                                            selected_class.get().map_or_else(
                                                                || label.clone(),
                                                                |hash| {
                                                                    format!(
                                                                        "{label} · {}",
                                                                        state
                                                                            .with(|s| s
                                                                                .job_name(hash))
                                                                    )
                                                                },
                                                            );
                                                        text(heading)
                                                            .text_sm()
                                                            .font_weight(FontWeight::BOLD)
                                                            .text_color(colors::TEXT_HEADING)
                                                    }
                                                }))
                                                .child(ui_badge(
                                                    move || {
                                                        let choices = class_choices.get();
                                                        let total = choices.len();
                                                        let query =
                                                            class_query.get().to_lowercase();
                                                        if query.is_empty() {
                                                            return total.to_string();
                                                        }
                                                        let matched = choices
                                                            .iter()
                                                            .filter(|choice| {
                                                                choice
                                                                    .name
                                                                    .to_lowercase()
                                                                    .contains(&query)
                                                                    || choice
                                                                        .jid
                                                                        .to_lowercase()
                                                                        .contains(&query)
                                                            })
                                                            .count();
                                                        format!("{matched}/{total}")
                                                    },
                                                    BadgeVariant::Default,
                                                )),
                                        )
                                        .child(
                                            text_input_with_edit(
                                                class_label.clone(),
                                                class_placeholder.clone(),
                                                class_query,
                                                move |_| {
                                                    active_choice_list.set(1);
                                                    confirm_armed.set(false);
                                                },
                                            )
                                            .on_focus(move |_: &()| {
                                                active_choice_list.set(1);
                                                confirm_armed.set(false);
                                            })
                                            .element_ref(&class_search_ref),
                                        )
                                        .child(class_list),
                                ),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap(px(4.0))
                                .p(px(10.0))
                                .rounded_md()
                                .bg(colors::BG_CARD_SUBTLE)
                                .border(px(1.0))
                                .border_color(colors::BORDER_SUBTLE)
                                .child(
                                    text(template_reset_note.clone())
                                        .text_xs()
                                        .text_color(colors::TEXT_MUTED),
                                ),
                        )
                        .child(when(
                            move || message.get().is_some(),
                            move || {
                                text(message.get().unwrap_or_default())
                                    .text_xs()
                                    .text_color(colors::STATUS_WARNING)
                            },
                        ))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_end()
                                .gap(px(8.0))
                                .child(ui_button(
                                    cancel_label.clone(),
                                    ButtonVariant::Secondary,
                                    ButtonSize::Md,
                                    move || close_footer(),
                                ))
                                .child(ui_button(
                                    confirm_label.clone(),
                                    ButtonVariant::Primary,
                                    ButtonSize::Md,
                                    move || create_button(),
                                )),
                        ),
                )
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_offset_keeps_every_highlighted_row_inside_the_viewport() {
        for index in 0..=CHOICE_RESULT_LIMIT {
            let top = index as f32 * CHOICE_ROW_PITCH;
            let bottom = top + CHOICE_ROW_HEIGHT;
            let offset = scroll_offset(index);
            assert!(
                offset <= top && bottom <= offset + CHOICE_VIEWPORT_HEIGHT,
                "row {index} [{top}..{bottom}] is outside offset {offset}..{}",
                offset + CHOICE_VIEWPORT_HEIGHT
            );
        }
    }

    #[test]
    fn step_highlight_wraps_both_ways() {
        assert_eq!(step_highlight(None, 3, 1), Some(0));
        assert_eq!(step_highlight(None, 3, -1), Some(2));
        assert_eq!(step_highlight(Some(2), 3, 1), Some(0));
        assert_eq!(step_highlight(Some(0), 3, -1), Some(2));
        assert_eq!(step_highlight(Some(0), 0, 1), None);
    }
}
