//! Persistent directory commands above the active save-slot and editor navigation.

use std::rc::Rc;

use fefw_core::app::workspace::FileId;
use nsh_base::SelectItem;
use nsh_core::prelude::*;

use crate::components::save_action::save_workspace;
use crate::state::{ActiveView, AppState, Tab, ToolbarSnapshot};
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, icon_chevron_down, icon_chevron_left, icon_chevron_right,
    icon_folder, icon_gear, ui_button, workspace_command, workspace_destination,
    workspace_icon_button, workspace_slot_select, workspace_tooltip,
};

/// Root-owned signals consumed by the workspace command bands.
#[derive(Clone, Copy)]
pub struct ToolbarProps {
    pub has_save: Signal<bool>,
    pub is_dirty: Signal<bool>,
    pub active_view: Signal<ActiveView>,
    pub active_tab: Signal<Tab>,
    pub settings_open: Signal<bool>,
    pub close_confirm_open: Signal<bool>,
    pub folder_dialog_open: Signal<bool>,
    pub lang_signal: Signal<String>,
    pub file_revision: Signal<u64>,
    pub drafts_revision: Signal<u64>,
    pub toolbar_snapshot: Signal<ToolbarSnapshot>,
    pub open_folder_after_close: Signal<bool>,
}

/// Renders stable command bands; document switching never remounts their controls.
pub fn render_toolbar(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    props: ToolbarProps,
    open_folder: Rc<dyn Fn()>,
) -> impl IntoElement {
    let ToolbarProps {
        has_save,
        is_dirty,
        active_view,
        active_tab,
        settings_open,
        close_confirm_open,
        folder_dialog_open,
        lang_signal,
        file_revision,
        drafts_revision,
        toolbar_snapshot,
        open_folder_after_close,
    } = props;
    let saving = signal(false);
    let editable = computed(move || {
        let _ = file_revision.get();
        state.with(|s| s.save_file.is_some())
    });
    let i18n = stored(state.with(|s| s.i18n.clone()));
    let t = move |key: &str| i18n.with(|i| i.t(key).to_string());
    let settings_ref = element_ref();
    let folder_ref = element_ref();
    let settings_was_open = signal(false);
    let folder_was_open = signal(false);
    effect(move || {
        let open = settings_open.get();
        if settings_was_open.get() && !open {
            settings_ref.focus();
        }
        settings_was_open.set(open);
    });
    effect(move || {
        let open = folder_dialog_open.get();
        if folder_was_open.get() && !open {
            folder_ref.focus();
        }
        folder_was_open.set(open);
    });

    let save = move || {
        if !has_save.get_untracked()
            || settings_open.get_untracked()
            || folder_dialog_open.get_untracked()
            || close_confirm_open.get_untracked()
        {
            return;
        }
        save_workspace(state, status_text, is_dirty, drafts_revision, saving);
    };
    on_key("mod+s", move |_| save());

    let top = view()
        .test_id("workspace-commands")
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_3()
        .px_4()
        .py_2()
        .min_h(px(48.0))
        .child(
            text(move || {
                let _ = lang_signal.get();
                t("app.title")
            })
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors::TEXT_HEADING),
        )
        .child(when(
            move || has_save.get(),
            move || {
                let open_folder = Rc::clone(&open_folder);
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .min_w(px(0.0))
                    .child(icon_folder(16.0))
                    .child(
                        text(move || {
                            let _ = file_revision.get();
                            state.with(|s| {
                                s.game_folder
                                    .as_ref()
                                    .and_then(|path| path.file_name())
                                    .map(|name| name.to_string_lossy().into_owned())
                                    .unwrap_or_default()
                            })
                        })
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_HEADING)
                        .max_w(px(180.0))
                        .truncate()
                        .tooltip(workspace_tooltip(move || {
                            let _ = file_revision.get();
                            state.with(|s| {
                                s.game_folder
                                    .as_ref()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or_default()
                            })
                        })),
                    )
                    .child(
                        ui_button(
                            move || {
                                let _ = lang_signal.get();
                                t("action.open_folder_short")
                            },
                            ButtonVariant::Ghost,
                            ButtonSize::Sm,
                            move || {
                                if is_dirty.get_untracked() {
                                    open_folder_after_close.set(true);
                                    close_confirm_open.set(true);
                                    return;
                                }
                                (*open_folder)();
                            },
                        )
                        .element_ref(&folder_ref)
                        .disabled(move || saving.get()),
                    )
            },
        ))
        .child(when(
            move || has_save.get(),
            move || {
                view()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(
                        workspace_destination(
                            move || {
                                let _ = lang_signal.get();
                                t("action.studio")
                            },
                            move || matches!(active_view.get(), ActiveView::Editor(_)),
                            move || active_view.set(ActiveView::Editor(active_tab.get_untracked())),
                        )
                        .disabled(move || !editable.get()),
                    )
                    .child(workspace_destination(
                        move || {
                            let _ = lang_signal.get();
                            t("action.files")
                        },
                        move || {
                            matches!(
                                active_view.get(),
                                ActiveView::Files | ActiveView::FileContent
                            )
                        },
                        move || active_view.set(ActiveView::Files),
                    ))
                    .child(workspace_destination(
                        move || {
                            let _ = lang_signal.get();
                            t("action.history")
                        },
                        move || active_view.get() == ActiveView::History,
                        move || active_view.set(ActiveView::History),
                    ))
            },
        ))
        .child(view().flex_1())
        .child(when(
            move || has_save.get(),
            move || {
                view()
                    .test_id("workspace-save")
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(workspace_destination(
                        move || {
                            let _ = lang_signal.get();
                            let label = t("action.changes");
                            let count = toolbar_snapshot.get().pending_count;
                            if count == 0 {
                                label
                            } else {
                                format!("{label} ({count})")
                            }
                        },
                        move || active_view.get() == ActiveView::PendingChanges,
                        move || active_view.set(ActiveView::PendingChanges),
                    ))
                    .child(
                        view()
                            .tooltip(workspace_tooltip(move || {
                                let _ = lang_signal.get();
                                format!("{} · {}", t("toolbar.save_scope"), key_label("mod+s"))
                            }))
                            .child(
                                ui_button(
                                    move || {
                                        let _ = lang_signal.get();
                                        state.with(|s| {
                                            s.t(if saving.get() {
                                                "toolbar.saving"
                                            } else {
                                                "action.save"
                                            })
                                        })
                                    },
                                    ButtonVariant::Primary,
                                    ButtonSize::Sm,
                                    save,
                                )
                                .min_w(px(88.0))
                                .h(px(32.0))
                                .disabled(move || {
                                    let _ = drafts_revision.get();
                                    let _ = file_revision.get();
                                    saving.get()
                                        || toolbar_snapshot.get().pending_count == 0
                                        || toolbar_snapshot.get().draft_count > 0
                                }),
                            ),
                    )
            },
        ))
        .child(
            workspace_command(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(icon_gear(16.0))
                    .child(
                        text(move || {
                            let _ = lang_signal.get();
                            t("action.settings")
                        })
                        .text_xs()
                        .text_color(colors::TEXT_SECONDARY),
                    ),
                move || settings_open.set(true),
            )
            .element_ref(&settings_ref),
        );

    let lower = when(
        move || has_save.get(),
        move || {
            view()
                .test_id("document-commands")
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_3()
                .px_4()
                .py_2()
                .border_t(px(1.0))
                .border_color(colors::BORDER_SUBTLE)
                .bg(colors::BG_SIDEBAR)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .min_w(px(0.0))
                        .child(
                            workspace_icon_button(
                                move || {
                                    let _ = lang_signal.get();
                                    Some(t("action.previous_file").into())
                                },
                                icon_chevron_left(14.0),
                                move || {
                                    switch_relative(
                                        state,
                                        file_revision,
                                        is_dirty,
                                        active_view,
                                        active_tab,
                                        false,
                                    )
                                },
                            )
                            .disabled(move || {
                                saving.get() || toolbar_snapshot.get().slots.len() < 2
                            }),
                        )
                        .child(workspace_slot_select(
                            move || {
                                let _ = lang_signal.get();
                                Some(t("toolbar.choose_slot").into())
                            },
                            move || {
                                let _ = lang_signal.get();
                                toolbar_snapshot
                                    .get()
                                    .slots
                                    .into_iter()
                                    .map(|slot| {
                                        let status = if slot.has_drafts {
                                            t("toolbar.draft")
                                        } else if slot.changed {
                                            t("app.unsaved_changes")
                                        } else if !slot.editable {
                                            t("toolbar.read_only")
                                        } else {
                                            String::new()
                                        };
                                        let title = if status.is_empty() {
                                            slot.path
                                        } else {
                                            format!("{} · {status}", slot.path)
                                        };
                                        SelectItem::new(slot.file_id.0.to_string(), title)
                                    })
                                    .collect()
                            },
                            move || {
                                let _ = file_revision.get();
                                state.with(|s| s.current_file_id.map(|id| id.0.to_string().into()))
                            },
                            view()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    text(move || {
                                        let _ = file_revision.get();
                                        state.with(|s| {
                                            let total = s.available_slots.len();
                                            let position = s
                                                .available_slots
                                                .iter()
                                                .position(|slot| {
                                                    slot.file_id == s.current_file_id.map(|id| id.0)
                                                })
                                                .map_or(0, |index| index + 1);
                                            format!("{} ({position}/{total})", s.active_slot_name())
                                        })
                                    })
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors::TEXT_HEADING)
                                    .max_w(px(230.0))
                                    .truncate(),
                                )
                                .child(icon_chevron_down(14.0)),
                            move || saving.get(),
                            move |next| {
                                if saving.get_untracked() {
                                    return;
                                }
                                let Some(id) =
                                    next.as_ref().and_then(|value| value.parse::<u64>().ok())
                                else {
                                    return;
                                };
                                let editable = state.with(|s| {
                                    s.select_file(FileId(id));
                                    s.save_file.is_some()
                                });
                                active_view.set(if editable {
                                    ActiveView::Editor(active_tab.get_untracked())
                                } else {
                                    ActiveView::FileContent
                                });
                                file_revision.update(|value| *value = value.wrapping_add(1));
                            },
                        ))
                        .child(
                            workspace_icon_button(
                                move || {
                                    let _ = lang_signal.get();
                                    Some(t("action.next_file").into())
                                },
                                icon_chevron_right(14.0),
                                move || {
                                    switch_relative(
                                        state,
                                        file_revision,
                                        is_dirty,
                                        active_view,
                                        active_tab,
                                        true,
                                    )
                                },
                            )
                            .disabled(move || {
                                saving.get() || toolbar_snapshot.get().slots.len() < 2
                            }),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1()
                        .children(
                            [
                                ("nav.units", Tab::Units),
                                ("nav.convoy", Tab::Convoy),
                                ("nav.economy", Tab::Economy),
                                ("nav.supports", Tab::Supports),
                                ("nav.flags", Tab::Flags),
                            ]
                            .into_iter()
                            .map(move |(key, tab)| {
                                workspace_destination(
                                    move || {
                                        let _ = lang_signal.get();
                                        t(key)
                                    },
                                    move || {
                                        matches!(active_view.get(), ActiveView::Editor(_))
                                            && active_tab.get() == tab
                                    },
                                    move || {
                                        active_tab.set(tab);
                                        active_view.set(ActiveView::Editor(tab));
                                    },
                                )
                                .disabled(move || !editable.get())
                                .into_element()
                            }),
                        ),
                )
                .child(view().flex_1())
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            text(move || {
                                let _ = lang_signal.get();
                                if is_dirty.get() {
                                    t("app.unsaved_changes")
                                } else {
                                    t("toolbar.clean")
                                }
                            })
                            .text_xs()
                            .text_color(move || {
                                if is_dirty.get() {
                                    colors::STATUS_WARNING
                                } else {
                                    colors::TEXT_MUTED
                                }
                            }),
                        )
                        .child(
                            text(move || {
                                let _ = lang_signal.get();
                                let drafts = toolbar_snapshot.get().draft_count;
                                if drafts > 0 {
                                    t("toolbar.drafts").replace("{count}", &drafts.to_string())
                                } else {
                                    String::new()
                                }
                            })
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                        ),
                )
        },
    );

    view()
        .flex_col()
        .w_full()
        .bg(colors::BG_HEADER)
        .border_b(px(1.0))
        .border_color(colors::BORDER_SUBTLE)
        .child(top)
        .child(lower)
}

fn switch_relative(
    state: Stored<AppState>,
    revision: Signal<u64>,
    dirty: Signal<bool>,
    active_view: Signal<ActiveView>,
    active_tab: Signal<Tab>,
    next: bool,
) {
    let changed = state.with(|s| if next { s.next_slot() } else { s.prev_slot() });
    if changed {
        let editable = state.with(|s| s.save_file.is_some());
        match active_view.get_untracked() {
            ActiveView::Editor(_) | ActiveView::FileContent => active_view.set(if editable {
                ActiveView::Editor(active_tab.get_untracked())
            } else {
                ActiveView::FileContent
            }),
            _ => {}
        }
        dirty.set(state.with(|s| s.is_dirty()));
        revision.update(|value| *value = value.wrapping_add(1));
    }
}
