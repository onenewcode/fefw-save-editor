//! New-unit creation from the shared virtualized catalog picker.

use std::collections::HashSet;
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::state::{AppState, FeedbackStore, PreferencesStore};
use crate::theme::colors;
use crate::ui::catalog_picker::{CatalogChoice, CatalogChoicesProps, catalog_choices};
use crate::ui::{ButtonSize, ButtonVariant, CandidateAvailability, ui_button, ui_sheet};

/// Opens one right-edge sheet whose two steps choose the character and starting class.
pub fn new_unit_dialog(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    is_open: Signal<bool>,
    selected_unit: Signal<usize>,
    roster_rev: Signal<usize>,
    reveal_selected: Signal<Option<usize>>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    when(
        move || is_open.get(),
        move || {
            let query = signal(String::new());
            let character = signal(None::<u32>);
            let class = signal(None::<u32>);
            let choosing_class = signal(false);
            let message = signal(None::<String>);
            let template_idx = selected_unit.get_untracked();
            let (file_id, record_id, existing, used) = state.with(|app| {
                let existing = app.existing_unit_person_ids();
                let used: HashSet<_> = app
                    .active_save()
                    .and_then(|save| save.units().ok())
                    .map(|units| units.into_iter().map(|unit| unit.active_class).collect())
                    .unwrap_or_default();
                (
                    app.current_file_id,
                    app.unit_record_id(template_idx),
                    existing,
                    used,
                )
            });
            let catalog_characters = computed(move || {
                let _ = preferences.language.get();
                state.with(|app| app.character_choices())
            });
            let characters = computed(move || {
                catalog_characters
                    .get()
                    .into_iter()
                    .filter(|choice| !existing.contains(&choice.hash))
                    .collect::<Vec<_>>()
            });
            let classes = computed(move || {
                let _ = preferences.language.get();
                let mut classes = state.with(|app| app.class_choices());
                classes.sort_by_key(|choice| !used.contains(&choice.hash));
                classes
            });
            let choices = computed(move || {
                let needle = query.get().trim().to_lowercase();
                if choosing_class.get() {
                    classes.with(|choices| {
                        choices
                            .iter()
                            .filter(|choice| {
                                choice.name.to_lowercase().contains(&needle)
                                    || choice.jid.to_lowercase().contains(&needle)
                            })
                            .map(|choice| CatalogChoice {
                                id: choice.hash,
                                label: choice.name.clone(),
                                detail: String::new(),
                                availability: CandidateAvailability::Available,
                            })
                            .collect::<Vec<_>>()
                    })
                } else {
                    characters.with(|choices| {
                        choices
                            .iter()
                            .filter(|choice| {
                                choice.name.to_lowercase().contains(&needle)
                                    || choice.pid.to_lowercase().contains(&needle)
                            })
                            .map(|choice| CatalogChoice {
                                id: choice.hash,
                                label: choice.name.clone(),
                                detail: String::new(),
                                availability: CandidateAvailability::Available,
                            })
                            .collect::<Vec<_>>()
                    })
                }
            });
            let selected = signal(None::<u32>);
            let body = view()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .gap_3()
                .child(text(move || preferences.text("units.new_unit_dialog_desc")).text_xs())
                .child(when(
                    move || character.get().is_some(),
                    move || {
                        view().test_id("new-unit-change-character").child(ui_button(
                            move || {
                                let label = preferences.text("units.new_unit_character");
                                character.get().and_then(|id| {
                                    characters.with(|choices| {
                                        choices.iter().find(|choice| choice.hash == id)
                                            .map(|choice| format!("{label} · {}", choice.name))
                                    })
                                }).unwrap_or(label)
                            },
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || {
                                choosing_class.set(false);
                                class.set(None);
                                selected.set(None);
                                query.set(String::new());
                                message.set(None);
                            },
                        ))
                    },
                ))
                .child(when(
                    move || class.get().is_some(),
                    move || {
                        text(move || {
                            let label = preferences.text("units.new_unit_class");
                            class.get().and_then(|id| {
                                classes.with(|choices| {
                                    choices.iter().find(|choice| choice.hash == id)
                                        .map(|choice| format!("{label} · {}", choice.name))
                                })
                            }).unwrap_or(label)
                        })
                        .text_xs()
                    },
                ))
                .child(catalog_choices(CatalogChoicesProps {
                    query,
                    choices,
                    selected,
                    search_label: (move || SharedString::from(preferences.text(if choosing_class.get() {
                        "units.new_unit_class_search"
                    } else {
                        "units.new_unit_character_search"
                    }))).into_reactive().into(),
                    empty_label: (move || SharedString::from(preferences.text(if catalog_characters.with(|choices| choices.is_empty()) {
                        "units.new_unit_catalog_unavailable"
                    } else if characters.with(|choices| choices.is_empty()) && !choosing_class.get() {
                        "units.new_unit_all_present"
                    } else {
                        "units.new_unit_no_matches"
                    }))).into_reactive().into(),
                    test_prefix: "catalog-option",
                    on_preview: Some(Rc::new(move |id| {
                        message.set(None);
                        if choosing_class.get_untracked() {
                            class.set(Some(id));
                        } else {
                            character.set(Some(id));
                            choosing_class.set(true);
                            selected.set(None);
                            query.set(String::new());
                        }
                    })),
                }))
                .child(when(move || message.get().is_some(), move || {
                    text(move || message.get().unwrap_or_default())
                        .text_xs()
                        .text_color(colors::STATUS_ERROR)
                }))
                .child(
                    view().flex_row().justify_end().gap_2()
                        .child(ui_button(
                            move || preferences.text("action.cancel"),
                            ButtonVariant::Secondary,
                            ButtonSize::Md,
                            move || is_open.set(false),
                        ))
                        .child(ui_button(
                            move || preferences.text("units.new_unit_confirm"),
                            ButtonVariant::Primary,
                            ButtonSize::Md,
                            move || {
                                let (Some(character_hash), Some(class_hash)) = (character.get(), class.get()) else {
                                    return;
                                };
                                let current = state.with(|app| app.current_file_id == file_id
                                    && app.unit_record_id(template_idx) == record_id);
                                if !current {
                                    message.set(Some(preferences.text("editor.action_error.stale.binding_changed")));
                                    return;
                                }
                                let result = state.with(|app| app.create_unit(template_idx, character_hash, class_hash));
                                match result {
                                    Ok(index) => {
                                        selected_unit.set(index);
                                        reveal_selected.set(Some(index));
                                        roster_rev.update(|revision| *revision = revision.wrapping_add(1));
                                        is_dirty.set(state.with(|app| app.is_dirty()));
                                        let name = state.with(|app| app.unit_name(character_hash, None));
                                        feedback.success(preferences.text("units.new_unit_created_named").replace("{name}", &name));
                                        is_open.set(false);
                                    }
                                    Err(error) => {
                                        tracing::warn!(%error, "creating a catalog unit failed");
                                        let duplicate = state.with(|app| app.existing_unit_person_ids().contains(&character_hash));
                                        message.set(Some(preferences.text(if duplicate {"units.new_unit_duplicate"} else {"units.units_mutation_failed"})));
                                    }
                                }
                            },
                        ).disabled(move || character.get().is_none() || class.get().is_none())),
                );
            ui_sheet(
                is_open,
                move || preferences.text("units.new_unit_dialog_title"),
                move || preferences.text("action.dismiss"),
                body,
                || {},
            )
        },
    )
}
