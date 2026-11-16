//! New-record dialog for adding a character that already exists in the game catalog.
//!
//! The flow never invents an identity: the character comes from the active language catalog's
//! real PID hashes and the class comes from the same catalog (defaulting to a native class the
//! file already uses). The record itself starts from a blank, documented baseline; the dialog
//! states that baseline and shows the character/class choices before the user confirms, then
//! publishes a normal workspace edit.

use std::rc::Rc;

use fefw_assets::{JobChoice, UnitChoice};
use nsh_base::{ButtonElement, button, dialog};
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{BadgeVariant, ButtonSize, ButtonVariant, text_input, ui_badge, ui_button};

/// How many filtered rows the picker renders at once; the field says how to narrow the rest.
const CHOICE_RESULT_LIMIT: usize = 120;

fn result_note(template: &str, shown: usize, matched: usize) -> Option<String> {
    (shown < matched).then(|| template.replace("{count}", &shown.to_string()))
}

fn choice_row(selected: bool, title: String, on_press: Rc<dyn Fn()>) -> ButtonElement {
    let accessible = if selected {
        format!("{title} ✓")
    } else {
        title.clone()
    };
    button()
        .w_full()
        .px(px(8.0))
        .py(px(5.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(move || {
            if selected {
                colors::BORDER_DEFAULT
            } else {
                colors::TRANSPARENT
            }
        })
        .bg(move || {
            if selected {
                colors::BG_BTN_SECONDARY
            } else {
                colors::TRANSPARENT
            }
        })
        .hover(|style| style.bg(colors::BG_BTN_GHOST_HOVER))
        .focus_visible(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .accessibility_label(accessible)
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

/// Renders the modal new-record dialog.
pub fn new_unit_dialog(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    is_open: Signal<bool>,
    selected_unit: Signal<usize>,
    roster_rev: Signal<usize>,
) -> impl IntoElement {
    let character_query = signal(String::new());
    let class_query = signal(String::new());
    let character_choices = signal(Vec::<UnitChoice>::new());
    let class_choices = signal(Vec::<JobChoice>::new());
    let selected_character = signal(None::<u32>);
    let selected_class = signal(None::<u32>);
    let message = signal(None::<String>);
    let catalog_available = signal(true);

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
            message.set(None);
            let template_class = state.with(|s| {
                s.save_file
                    .as_ref()
                    .and_then(|save| save.unit_at(selected_unit.get()).ok())
                    .map(|unit| unit.active_class)
            });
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
        message.set(None);
    });
    let select_class = Rc::new(move |hash: u32| {
        selected_class.set(Some(hash));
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

    when(move || is_open.get(), {
        let reset = reset.clone();
        let close = close.clone();
        let create = create.clone();
        move || {
            let search_ref = element_ref();
            let search_ref_open = search_ref;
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
                    let query = character_query.get().to_lowercase();
                    let choices = character_choices.get();
                    let choices_empty = choices.is_empty();
                    let matched: Vec<UnitChoice> = choices
                        .into_iter()
                        .filter(|choice| {
                            query.is_empty()
                                || choice.name.to_lowercase().contains(&query)
                                || choice.pid.to_lowercase().contains(&query)
                        })
                        .collect();
                    let total = matched.len();
                    let filtered: Vec<UnitChoice> =
                        matched.into_iter().take(CHOICE_RESULT_LIMIT).collect();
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
                    for choice in filtered {
                        let hash = choice.hash;
                        let select = select_character.clone();
                        list = list.child(dynamic(move || {
                            let is_selected = selected_character.get() == Some(hash);
                            let select = select.clone();
                            choice_row(
                                is_selected,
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
                        .child(scroll().max_h(px(240.0)).flex_col().child(list))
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
                    let query = class_query.get().to_lowercase();
                    let choices = class_choices.get();
                    let matched: Vec<JobChoice> = choices
                        .into_iter()
                        .filter(|choice| {
                            query.is_empty()
                                || choice.name.to_lowercase().contains(&query)
                                || choice.jid.to_lowercase().contains(&query)
                        })
                        .collect();
                    let total = matched.len();
                    let filtered: Vec<JobChoice> =
                        matched.into_iter().take(CHOICE_RESULT_LIMIT).collect();
                    let shown = filtered.len();
                    let mut list = view().flex_col().w_full().gap(px(2.0));
                    if filtered.is_empty() {
                        list = list.child(
                            text(no_matches.clone())
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        );
                    }
                    for choice in filtered {
                        let hash = choice.hash;
                        let select = select_class.clone();
                        list = list.child(dynamic(move || {
                            let is_selected = selected_class.get() == Some(hash);
                            let select = select.clone();
                            choice_row(
                                is_selected,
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
                        .child(scroll().max_h(px(240.0)).flex_col().child(list))
                        .child(match note {
                            Some(note) => text(note).text_xs().text_color(colors::TEXT_MUTED),
                            None => text("").text_xs(),
                        })
                })
            };

            dialog()
                .label(title.clone())
                .close_on_escape(true)
                .close_on_backdrop_press(false)
                .close_on_swipe(false)
                .on_cancel(move |_: &()| close_open())
                .on_open(move |_: &()| {
                    reset_for_open();
                    search_ref_open.focus();
                })
                .flex_1()
                .bg(colors::BACKDROP.opacity(0.65))
                .flex_col()
                .items_center()
                .justify_center()
                .p(px(16.0))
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
                                .child(
                                    ui_button(
                                        "✕",
                                        ButtonVariant::Ghost,
                                        ButtonSize::Sm,
                                        move || close_header(),
                                    )
                                    .accessibility_label(dismiss_label.clone()),
                                ),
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
                                            text_input(
                                                character_label.clone(),
                                                character_placeholder.clone(),
                                                character_query,
                                            )
                                            .element_ref(&search_ref),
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
                                        .child(text_input(
                                            class_label.clone(),
                                            class_placeholder.clone(),
                                            class_query,
                                        ))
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
