//! History version catalog list view (with Recycle Bin toggle, batch selection, filtering, and sorting).

use nsh_base::input;
use nsh_core::prelude::*;
use std::time::Duration;

use fefw_core::infra::history::version::{VersionRecord, VersionState};

use crate::state::AppState;
use crate::state::history::HistorySubMode;
use crate::theme::colors;
use crate::ui::{BadgeVariant, ButtonSize, ButtonVariant, card_panel, ui_badge, ui_button};

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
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
                            text("Version History Catalog")
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text("Browse saved folder versions and add notes to help identify them.")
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
                                    "View Active Versions"
                                } else {
                                    "View Recycle Bin"
                                }
                            },
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || {
                                state.with(|s| {
                                    s.history_view.is_trash_view = !s.history_view.is_trash_view;
                                    s.history_view.batch_selected.clear();
                                    trash_view.set(s.history_view.is_trash_view);
                                });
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
                        .placeholder("Filter versions by note, number or kind...")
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
                            "Sort: Newest First ▼"
                        } else {
                            "Sort: Oldest First ▲"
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
                        .child(ui_badge(format!("{selected_count} selected"), BadgeVariant::Accent))
                        .child(ui_button(
                            "Clear Selection",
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
                                "Restore Selected to Active",
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                move || {
                                    state.with(|s| {
                                        let ids: Vec<_> = s.history_view.batch_selected.iter().copied().collect();
                                        if let Some(repo) = s.history_repo.as_mut() {
                                            match repo.restore_from_trash(&ids) {
                                                Ok(()) => {
                                                    s.history_view.batch_selected.clear();
                                                    s.history_view.catalog_revision = s.history_view.catalog_revision.wrapping_add(1);
                                                    status_text.set(Some((format!("Restored {} version(s) to active history.", ids.len()), false)));
                                                }
                                                Err(e) => {
                                                    status_text.set(Some((format!("Batch restore failed: {e}"), true)));
                                                }
                                            }
                                        }
                                    });
                                    revision.update(|v| *v = v.wrapping_add(1));
                                },
                            )
                        } else {
                            ui_button(
                                "Move Selected to Recycle Bin",
                                ButtonVariant::Danger,
                                ButtonSize::Sm,
                                move || {
                                    state.with(|s| {
                                        let ids: Vec<_> = s.history_view.batch_selected.iter().copied().collect();
                                        if let Some(repo) = s.history_repo.as_mut() {
                                            match repo.move_to_trash(&ids) {
                                                Ok(()) => {
                                                    s.history_view.batch_selected.clear();
                                                    s.history_view.catalog_revision = s.history_view.catalog_revision.wrapping_add(1);
                                                    status_text.set(Some((format!("Moved {} version(s) to recycle bin.", ids.len()), false)));
                                                }
                                                Err(e) => {
                                                    status_text.set(Some((format!("Batch trash failed: {e}"), true)));
                                                }
                                            }
                                        }
                                    });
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
                    "Resume note editor",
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
            let versions = match result {
                Ok(list) => {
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
                    filtered
                }
                Err(error) => {
                    return card_panel(
                        "History could not be loaded",
                        Some(error),
                        ui_button("Retry", ButtonVariant::Secondary, ButtonSize::Md, move || {
                            revision.update(|value| *value = value.wrapping_add(1));
                        }),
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
                    "Recycle bin is empty. No tombstoned versions."
                } else {
                    "No committed versions in catalog."
                };
                return card_panel(
                    if is_trash { "Recycle Bin" } else { "Version Catalog" },
                    Some("Catalog is empty"),
                    view().p(px(8.0)).child(text(empty_msg).text_sm().text_color(colors::TEXT_MUTED)),
                )
                .into_element();
            }

            let mut col = view().flex_col().gap(px(10.0));

            for v in versions {
                let v_id = v.version_id;
                let v_num = v.display_number;
                let raw_note = v.note.as_deref().unwrap_or_default();
                let note_display = if raw_note.is_empty() { "No note" } else { raw_note }.to_owned();
                let note_label = if raw_note.is_empty() { "Add note…" } else { "Edit note…" };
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
                    format!("{}...", &manifest_hex[..16])
                } else {
                    manifest_hex
                };
                let source_desc = format!("{:?}", v.source_kind);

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
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(10.0))
                                            .child(ui_button(
                                                if is_selected { "✓" } else { "○" },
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
                                            ))
                                            .child(ui_badge(format!("#{v_num}"), BadgeVariant::Accent))
                                            .child(
                                                text(format!("Version #{v_num} ({source_desc})"))
                                                    .text_sm()
                                                    .font_weight(FontWeight::BOLD)
                                                    .text_color(colors::TEXT_PRIMARY),
                                            )
                                            .child(
                                                text(format!("Manifest: {manifest_preview}"))
                                                    .text_xs()
                                                    .font_family("monospace")
                                                    .text_color(colors::TEXT_MUTED),
                                            ),
                                    )
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(6.0))
                                            // Compare Button
                                            .child(when(
                                                move || !is_trash,
                                                move || {
                                                    ui_button(
                                                        "Compare",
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
                                                        "Restore",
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
                                                        "Export...",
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
                                                        Err(error) => status_text.set(Some((error, true))),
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
                                                        "Restore to Active",
                                                        ButtonVariant::Secondary,
                                                        ButtonSize::Sm,
                                                        move || {
                                                            state.with(|s| {
                                                                let result = s.history_repo.as_mut()
                                                                    .ok_or_else(|| "No history folder is open.".to_string())
                                                                    .and_then(|repo| repo.restore_from_trash(&[v_id]).map_err(|error| error.to_string()));
                                                                match result {
                                                                    Ok(()) => {
                                                                        s.history_view.catalog_revision = s.history_view.catalog_revision.wrapping_add(1);
                                                                        revision.update(|value| *value = value.wrapping_add(1));
                                                                        status_text.set(Some((format!("Version #{v_num} returned to active history."), false)));
                                                                    }
                                                                    Err(error) => status_text.set(Some((error, true))),
                                                                }
                                                            });
                                                        },
                                                    ))
                                                    .child(ui_button(
                                                        "Permanent Purge...",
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
                                                    "Move to Trash",
                                                    ButtonVariant::Ghost,
                                                    ButtonSize::Sm,
                                                    move || {
                                                        state.with(|s| {
                                                            let result = s.history_repo.as_mut()
                                                                .ok_or_else(|| "No history folder is open.".to_string())
                                                                .and_then(|repo| repo.move_to_trash(&[v_id]).map_err(|error| error.to_string()));
                                                            match result {
                                                                Ok(()) => {
                                                                    s.history_view.catalog_revision = s.history_view.catalog_revision.wrapping_add(1);
                                                                    revision.update(|value| *value = value.wrapping_add(1));
                                                                    status_text.set(Some((format!("Version #{v_num} moved to the recycle bin."), false)));
                                                                }
                                                                Err(error) => status_text.set(Some((error, true))),
                                                            }
                                                        });
                                                    },
                                                )
                                                .into_element()
                                            }),
                                    ),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(
                                        text(format!("Note: {note_display}"))
                                            .text_xs()
                                            .text_color(colors::TEXT_SECONDARY),
                                    )
                                    .child(
                                        text(format!("Annotation rev: {note_rev}"))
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
