//! History version catalog list view (with Recycle Bin toggle, batch selection, filtering, and sorting).

use nsh_base::input;
use nsh_core::prelude::*;
use std::time::Duration;

use fefw_core::infra::history::version::{VersionRecord, VersionSourceKind, VersionState};

use crate::state::AppState;
use crate::state::history::HistorySubMode;
use crate::theme::colors;
use crate::ui::{BadgeVariant, ButtonSize, ButtonVariant, card_panel, ui_badge, ui_button};

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[derive(Debug)]
enum HistoryMutation {
    Success(String),
    Failure(String),
}

fn apply_history_mutation(
    state: &mut AppState,
    mutate: impl FnOnce(&mut AppState) -> Result<(), String>,
    success_message: impl FnOnce() -> String,
) -> HistoryMutation {
    match mutate(state) {
        Ok(()) => {
            state.history_view.catalog_revision =
                state.history_view.catalog_revision.wrapping_add(1);
            HistoryMutation::Success(success_message())
        }
        Err(error) => HistoryMutation::Failure(error),
    }
}

pub fn history_list_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    sub_mode: Signal<HistorySubMode>,
) -> impl IntoElement {
    let (initial_revision, initial_trash, return_focus, initial_search, initial_sort) =
        state.with(|s| {
            s.history_view.poll_note_save();
            (
                s.history_view.catalog_revision,
                s.history_view.is_trash_view,
                s.history_view.return_note_focus.take(),
                s.history_view.search_query.clone(),
                s.history_view.sort_descending,
            )
        });
    let revision = signal(initial_revision);
    let trash_view = signal(initial_trash);
    let focus_pending = signal(return_focus);
    let search_text = signal(initial_search);
    let sort_desc = signal(initial_sort);
    let scope_button = element_ref();
    if state.with(|s| {
        s.history_view
            .note_draft
            .as_ref()
            .is_some_and(|draft| draft.is_saving())
    }) {
        spawn(async move {
            while state.with(|s| {
                s.history_view
                    .note_draft
                    .as_ref()
                    .is_some_and(|draft| draft.is_saving())
            }) {
                timer(Duration::from_millis(40)).await;
                if state.with(|s| s.history_view.poll_note_save()) {
                    revision.update(|value| *value = value.wrapping_add(1));
                }
            }
        });
    }
    view()
        .flex_col()
        .gap(px(16.0))
        // Header & View Mode Switcher
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    view()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            text(state.with(|s| s.t("history.title")))
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(state.with(|s| s.t("history.desc")))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(ui_button(
                            move || {
                                if trash_view.get() {
                                    state.with(|s| s.t("history.view_active"))
                                } else {
                                    state.with(|s| s.t("history.view_trash"))
                                }
                            },
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || {
                                let is_trash = state.with(|s| {
                                    s.history_view.is_trash_view =
                                        !s.history_view.is_trash_view;
                                    s.history_view.batch_selected.clear();
                                    s.history_view.is_trash_view
                                });
                                trash_view.set(is_trash);
                            },
                        ).element_ref(&scope_button)),
                ),
        )
        // Filter & Sort Controls
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(
                    input()
                        .flex_1()
                        .text_sm()
                        .placeholder(state.with(|s| s.t("history.filter_placeholder")))
                        .value(move || search_text.get())
                        .on_change(move |new_val: &str| {
                            let s = new_val.to_string();
                            state.with(|st| st.history_view.search_query = s.clone());
                            search_text.set(s);
                            revision.update(|v| *v = v.wrapping_add(1));
                        }),
                )
                .child(ui_button(
                    move || {
                        if sort_desc.get() {
                            state.with(|s| s.t("history.sort_newest"))
                        } else {
                            state.with(|s| s.t("history.sort_oldest"))
                        }
                    },
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        sort_desc.update(|v| *v = !*v);
                        state.with(|st| st.history_view.sort_descending = sort_desc.get());
                        revision.update(|v| *v = v.wrapping_add(1));
                    },
                )),
        )
        // Batch Actions Bar
        .child(dynamic(move || {
            let _ = revision.get();
            let is_trash = trash_view.get();
            let selected_count = state.with(|s| s.history_view.batch_selected.len());
            if selected_count == 0 {
                return view().into_element();
            }
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .p(px(10.0))
                .rounded_md()
                .bg(colors::BG_CARD_SUBTLE)
                .border(px(1.0))
                .border_color(colors::BORDER_DEFAULT)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(ui_badge(
                            state
                                .with(|s| s.t("history.selected_count"))
                                .replace("{count}", &selected_count.to_string()),
                            BadgeVariant::Accent,
                        ))
                        .child(ui_button(
                            state.with(|s| s.t("history.clear_selection")),
                            ButtonVariant::Ghost,
                            ButtonSize::Sm,
                            move || {
                                state.with(|s| s.history_view.batch_selected.clear());
                                revision.update(|v| *v = v.wrapping_add(1));
                            },
                        )),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(if is_trash {
                            ui_button(
                                state.with(|s| s.t("history.restore_selected")),
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                move || {
                                    let result = state.with(|s| {
                                        let ids: Vec<_> = s.history_view.batch_selected.iter().copied().collect();
                                        if ids.is_empty() {
                                            HistoryMutation::Failure(
                                                "No versions are selected.".to_string(),
                                            )
                                        } else {
                                            let success_message = s
                                                .t("history.batch_restored")
                                                .replace("{count}", &ids.len().to_string());
                                            let result = apply_history_mutation(
                                                s,
                                                |s| {
                                                    s.history_repo
                                                        .as_mut()
                                                        .ok_or_else(|| {
                                                            "No history folder is open.".to_string()
                                                        })?
                                                        .restore_from_trash(&ids)
                                                        .map_err(|error| error.to_string())
                                                },
                                                || success_message,
                                            );
                                            if matches!(&result, HistoryMutation::Success(_)) {
                                                s.history_view.batch_selected.clear();
                                            }
                                            result
                                        }
                                    });
                                    match result {
                                        HistoryMutation::Success(message) => {
                                            status_text.set(Some((message, false)));
                                        }
                                        HistoryMutation::Failure(error) => {
                                            tracing::warn!(%error, "batch history restore failed");
                                            status_text.set(Some((
                                                state.with(|state| {
                                                    state.t("history.action_failed")
                                                }),
                                                true,
                                            )));
                                        }
                                    }
                                    revision.update(|v| *v = v.wrapping_add(1));
                                },
                            )
                        } else {
                            ui_button(
                                state.with(|s| s.t("history.trash_selected")),
                                ButtonVariant::Danger,
                                ButtonSize::Sm,
                                move || {
                                    let result = state.with(|s| {
                                        let ids: Vec<_> = s.history_view.batch_selected.iter().copied().collect();
                                        if ids.is_empty() {
                                            HistoryMutation::Failure(
                                                "No versions are selected.".to_string(),
                                            )
                                        } else {
                                            let success_message = s
                                                .t("history.batch_trashed")
                                                .replace("{count}", &ids.len().to_string());
                                            let result = apply_history_mutation(
                                                s,
                                                |s| {
                                                    s.history_repo
                                                        .as_mut()
                                                        .ok_or_else(|| {
                                                            "No history folder is open.".to_string()
                                                        })?
                                                        .move_to_trash(&ids)
                                                        .map_err(|error| error.to_string())
                                                },
                                                || success_message,
                                            );
                                            if matches!(&result, HistoryMutation::Success(_)) {
                                                s.history_view.batch_selected.clear();
                                            }
                                            result
                                        }
                                    });
                                    match result {
                                        HistoryMutation::Success(message) => {
                                            status_text.set(Some((message, false)));
                                        }
                                        HistoryMutation::Failure(error) => {
                                            tracing::warn!(%error, "batch history trash failed");
                                            status_text.set(Some((
                                                state.with(|state| {
                                                    state.t("history.action_failed")
                                                }),
                                                true,
                                            )));
                                        }
                                    }
                                    revision.update(|v| *v = v.wrapping_add(1));
                                },
                            )
                        }),
                )
                .into_element()
        }))
        .child(when(
            move || {
                let _ = revision.get();
                state.with(|s| s.history_view.note_draft.is_some())
            },
            move || {
                ui_button(
                    state.with(|s| s.t("history.resume_note")),
                    ButtonVariant::Secondary,
                    ButtonSize::Md,
                    move || sub_mode.set(HistorySubMode::Note),
                )
            },
        ))
        // Versions List
        .child(dynamic(move || {
            let _ = revision.get();
            let is_trash = trash_view.get();
            let query = search_text.get().to_lowercase();
            let descending = sort_desc.get();
            let result = state.with(|s| {
                s.history_repo.as_ref()
                    .ok_or_else(|| "No history folder is open.".to_string())
                    .and_then(|repo| repo.list_versions(true).map_err(|error| error.to_string()))
            });
            let (versions, current_display_number) = match result {
                Ok(list) => {
                    let current_display_number = list
                        .iter()
                        .filter(|version| version.state == VersionState::Active)
                        .map(|version| version.display_number)
                        .max();
                    let mut filtered: Vec<VersionRecord> = list
                        .into_iter()
                        .filter(|v| {
                            let state_match = if is_trash {
                                v.state == VersionState::Trash
                            } else {
                                v.state == VersionState::Active
                            };
                            if !state_match {
                                return false;
                            }
                            if query.is_empty() {
                                return true;
                            }
                            let num_str = v.display_number.to_string();
                            let note_str = v.note.as_deref().unwrap_or_default().to_lowercase();
                            let kind_str = format!("{:?}", v.source_kind).to_lowercase();
                            num_str.contains(&query) || note_str.contains(&query) || kind_str.contains(&query)
                        })
                        .collect();

                    filtered.sort_by(|a, b| {
                        if descending {
                            b.display_number.cmp(&a.display_number)
                        } else {
                            a.display_number.cmp(&b.display_number)
                        }
                    });
                    (filtered, current_display_number)
                }
                Err(error) => {
                    tracing::warn!(%error, "failed to load history catalog");
                    return card_panel(
                        state.with(|s| s.t("history.load_error")),
                        Some(state.with(|s| s.t("history.action_failed"))),
                        ui_button(
                            state.with(|s| s.t("history.retry")),
                            ButtonVariant::Secondary,
                            ButtonSize::Md,
                            move || {
                                revision.update(|value| *value = value.wrapping_add(1));
                            },
                        ),
                    ).into_element();
                }
            };

            if focus_pending.get_untracked().is_some_and(|target| !versions.iter().any(|version| version.version_id == target)) {
                after_answer(move || {
                    focus_pending.set(None);
                    scope_button.focus();
                });
            }

            if versions.is_empty() {
                let empty_msg = if is_trash {
                    state.with(|s| s.t("history.recycle_empty"))
                } else {
                    state.with(|s| s.t("history.catalog_empty"))
                };
                return card_panel(
                    if is_trash {
                        state.with(|s| s.t("history.recycle_title"))
                    } else {
                        state.with(|s| s.t("history.catalog_title"))
                    },
                    Some(state.with(|s| s.t("history.catalog_empty_description"))),
                    view().p(px(8.0)).child(text(empty_msg).text_sm().text_color(colors::TEXT_MUTED)),
                )
                .into_element();
            }

            let mut col = view().flex_col().gap(px(10.0));

            for v in versions {
                let v_id = v.version_id;
                let v_num = v.display_number;
                let is_baseline = v.source_kind == VersionSourceKind::InitialBaseline;
                let is_current =
                    !is_trash && current_display_number.is_some_and(|number| number == v_num);
                let is_selectable = is_trash || (!is_baseline && !is_current);
                let protection_label = if is_baseline {
                    Some(state.with(|s| s.t("history.protected_baseline_version")))
                } else if is_current {
                    Some(state.with(|s| s.t("history.protected_current_version")))
                } else {
                    None
                };
                let raw_note = v.note.as_deref().unwrap_or_default();
                let note_display = if raw_note.is_empty() {
                    state.with(|s| s.t("history.no_note"))
                } else {
                    raw_note.to_owned()
                };
                let note_label = if raw_note.is_empty() {
                    state.with(|s| s.t("history.add_note"))
                } else {
                    state.with(|s| s.t("history.edit_note"))
                };
                let note_rev = v.annotation_revision;
                let note_button = element_ref();
                if focus_pending.get_untracked() == Some(v_id) {
                    after_answer(move || {
                        focus_pending.set(None);
                        note_button.focus();
                    });
                }
                let manifest_hex = to_hex(&v.manifest_hash);
                let manifest_preview = if manifest_hex.len() >= 16 {
                    format!("{}…", &manifest_hex[..16])
                } else {
                    manifest_hex
                };
                let source_desc = state.with(|s| s.version_source_label(v.source_kind));

                let is_selected = state.with(|s| s.history_view.batch_selected.contains(&v_id));
                let card = view()
                    .p(px(12.0))
                    .rounded_md()
                    .bg(if is_selected { colors::BG_CARD_SUBTLE } else { colors::BG_CARD })
                    .border(px(1.0))
                    .border_color(if is_selected { colors::STATUS_INFO } else { colors::BORDER_DEFAULT })
                    .child(
                        view()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                view()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(10.0))
                                    .child(
                                        view()
                                            .flex_row()
                                            .flex_wrap()
                                            .items_center()
                                            .flex_1()
                                            .min_w(px(320.0))
                                            .gap(px(10.0))
                                            .child(ui_button(
                                                if !is_selectable {
                                                    state.with(|s| s.t("history.protected"))
                                                } else {
                                                    state.with(|s| {
                                                        s.t(if is_selected {
                                                            "history.selected"
                                                        } else {
                                                            "history.select"
                                                        })
                                                    })
                                                },
                                                if is_selected { ButtonVariant::Primary } else { ButtonVariant::Ghost },
                                                ButtonSize::Sm,
                                                move || {
                                                    state.with(|s| {
                                                        if s.history_view.batch_selected.contains(&v_id) {
                                                            s.history_view.batch_selected.remove(&v_id);
                                                        } else {
                                                            s.history_view.batch_selected.insert(v_id);
                                                        }
                                                    });
                                                    revision.update(|val| *val = val.wrapping_add(1));
                                                },
                                            )
                                            .disabled(move || !is_selectable)
                                            .accessibility_label(
                                                if let Some(label) = &protection_label {
                                                    format!(
                                                        "{}: {label}",
                                                        state
                                                            .with(|s| s.t("history.version_label"))
                                                    )
                                                } else {
                                                    state
                                                        .with(|s| s.t("history.select_version_entry"))
                                                        .replace("{version}", &v_num.to_string())
                                                },
                                            ))
                                            .child(ui_badge(format!("#{v_num}"), BadgeVariant::Accent))
                                            .child(if let Some(label) = protection_label.clone() {
                                                ui_badge(label, BadgeVariant::Warning)
                                                    .into_element()
                                            } else {
                                                view().into_element()
                                            })
                                            .child(
                                                text(format!(
                                                    "{} #{v_num} ({source_desc})",
                                                    state.with(|s| s.t("history.version_label"))
                                                ))
                                                    .text_sm()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(colors::TEXT_PRIMARY),
                                            )
                                            .child(
                                                text(format!(
                                                    "{}: {manifest_preview}",
                                                    state.with(|s| s.t("history.manifest_label"))
                                                ))
                                                    .text_xs()
                                                    .font_family("monospace")
                                                    .text_color(colors::TEXT_MUTED),
                                            ),
                                    )
                                    .child(
                                        view()
                                            .flex_row()
                                            .flex_wrap()
                                            .items_center()
                                            .justify_end()
                                            .gap(px(6.0))
                                            // Compare Button
                                            .child(when(
                                                move || !is_trash,
                                                move || {
                                                    ui_button(
                                                        state.with(|s| s.t("history.compare")),
                                                        ButtonVariant::Ghost,
                                                        ButtonSize::Sm,
                                                        move || {
                                                            state.with(|s| {
                                                                s.history_view.compare_version_id = Some(v_id);
                                                            });
                                                            sub_mode.set(HistorySubMode::Compare);
                                                        },
                                                    )
                                                },
                                            ))
                                            // Restore Button
                                            .child(when(
                                                move || !is_trash,
                                                move || {
                                                    ui_button(
                                                        state.with(|s| s.t("history.restore")),
                                                        ButtonVariant::Secondary,
                                                        ButtonSize::Sm,
                                                        move || {
                                                            state.with(|s| {
                                                                s.history_view.selected_version_id = Some(v_id);
                                                            });
                                                            sub_mode.set(HistorySubMode::RestorePreview);
                                                        },
                                                    )
                                                },
                                            ))
                                            // Export Button
                                            .child(when(
                                                move || !is_trash,
                                                move || {
                                                    ui_button(
                                                        state.with(|s| s.t("history.export")),
                                                        ButtonVariant::Ghost,
                                                        ButtonSize::Sm,
                                                        move || {
                                                            state.with(|s| {
                                                                s.history_view.selected_version_id = Some(v_id);
                                                            });
                                                            sub_mode.set(HistorySubMode::Export);
                                                        },
                                                    )
                                                },
                                            ))
                                            // Note Button
                                            .child(ui_button(
                                                note_label,
                                                ButtonVariant::Ghost,
                                                ButtonSize::Sm,
                                                move || {
                                                    let opened = state.with(|s| {
                                                        let current = s.history_repo.as_ref()
                                                            .ok_or_else(|| "No history folder is open.".to_string())
                                                            .and_then(|repo| {
                                                                let version = repo.get_version(v_id)
                                                                    .map_err(|error| error.to_string())?
                                                                    .filter(|version| version.state != VersionState::Purged)
                                                                    .ok_or_else(|| "This version is no longer available.".to_string())?;
                                                                Ok((version, repo.history_dir().to_path_buf()))
                                                            });
                                                        match current {
                                                            Ok((version, history_dir)) => {
                                                                let path = s.workspace_root.clone().unwrap_or_default();
                                                                s.history_view.begin_note(&version, path, history_dir)
                                                                    .map_err(|error| error.to_string())
                                                            }
                                                            Err(error) => Err(error),
                                                        }
                                                    });
                                                    match opened {
                                                        Ok(_) => sub_mode.set(HistorySubMode::Note),
                                                        Err(error) => {
                                                            tracing::warn!(
                                                                %error,
                                                                "failed to open version note"
                                                            );
                                                            status_text.set(Some((
                                                                state.with(|state| {
                                                                    state.t("history.action_failed")
                                                                }),
                                                                true,
                                                            )));
                                                        }
                                                    }
                                                },
                                            ).element_ref(&note_button))
                                            // Trash / Untrash / Purge Actions
                                            .child(if is_trash {
                                                view()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(6.0))
                                                    .child(ui_button(
                                                        state.with(|s| s.t("history.restore_active")),
                                                        ButtonVariant::Secondary,
                                                        ButtonSize::Sm,
                                                        move || {
                                                            let result = state.with(|s| {
                                                                let success_message = s
                                                                    .t("history.version_restored")
                                                                    .replace(
                                                                        "{version}",
                                                                        &v_num.to_string(),
                                                                    );
                                                                apply_history_mutation(
                                                                    s,
                                                                    |s| {
                                                                        s.history_repo
                                                                            .as_mut()
                                                                            .ok_or_else(|| {
                                                                                "No history folder is open."
                                                                                    .to_string()
                                                                            })?
                                                                            .restore_from_trash(&[v_id])
                                                                            .map_err(|error| {
                                                                                error.to_string()
                                                                            })
                                                                    },
                                                                    || success_message,
                                                                )
                                                            });
                                                            match result {
                                                                HistoryMutation::Success(message) => {
                                                                    status_text.set(Some((
                                                                        message, false,
                                                                    )));
                                                                }
                                                                HistoryMutation::Failure(error) => {
                                                                    tracing::warn!(
                                                                        %error,
                                                                        version = v_num,
                                                                        "history restore failed"
                                                                    );
                                                                    status_text.set(Some((
                                                                        state.with(|state| {
                                                                            state.t("history.action_failed")
                                                                        }),
                                                                        true,
                                                                    )));
                                                                }
                                                            }
                                                            revision.update(|value| {
                                                                *value = value.wrapping_add(1)
                                                            });
                                                        },
                                                    ))
                                                    .child(ui_button(
                                                        state.with(|s| s.t("history.purge")),
                                                        ButtonVariant::Danger,
                                                        ButtonSize::Sm,
                                                        move || {
                                                            state.with(|s| {
                                                                s.history_view.cleanup_version_id = Some(v_id);
                                                            });
                                                            sub_mode.set(HistorySubMode::CleanupPreview);
                                                        },
                                                    ))
                                                    .into_element()
                                            } else {
                                                ui_button(
                                                    state.with(|s| s.t("history.move_to_trash")),
                                                    ButtonVariant::Ghost,
                                                    ButtonSize::Sm,
                                                    move || {
                                                        let result = state.with(|s| {
                                                            let success_message = s
                                                                .t("history.version_trashed")
                                                                .replace(
                                                                    "{version}",
                                                                    &v_num.to_string(),
                                                                );
                                                            apply_history_mutation(
                                                                s,
                                                                |s| {
                                                                    s.history_repo
                                                                        .as_mut()
                                                                        .ok_or_else(|| {
                                                                            "No history folder is open."
                                                                                .to_string()
                                                                        })?
                                                                        .move_to_trash(&[v_id])
                                                                        .map_err(|error| {
                                                                            error.to_string()
                                                                        })
                                                                },
                                                                || success_message,
                                                            )
                                                        });
                                                        match result {
                                                            HistoryMutation::Success(message) => {
                                                                status_text
                                                                    .set(Some((message, false)));
                                                            }
                                                            HistoryMutation::Failure(error) => {
                                                                tracing::warn!(
                                                                    %error,
                                                                    version = v_num,
                                                                    "history trash failed"
                                                                );
                                                                status_text.set(Some((
                                                                    state.with(|state| {
                                                                        state.t("history.action_failed")
                                                                    }),
                                                                    true,
                                                                )));
                                                            }
                                                        }
                                                        revision.update(|value| {
                                                            *value = value.wrapping_add(1)
                                                        });
                                                    },
                                                )
                                                .disabled(move || !is_selectable)
                                                .into_element()
                                            }),
                                    ),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(
                                        text(format!(
                                            "{}: {note_display}",
                                            state.with(|s| s.t("history.note_label"))
                                        ))
                                            .text_xs()
                                            .text_color(colors::TEXT_SECONDARY),
                                    )
                                    .child(
                                        text(format!(
                                            "{}: {note_rev}",
                                            state.with(|s| s.t("history.annotation_label"))
                                        ))
                                            .text_xs()
                                            .text_color(colors::TEXT_MUTED),
                                    ),
                            ),
                    );

                col = col.child(card);
            }

            col.into_element()
        }))
}
