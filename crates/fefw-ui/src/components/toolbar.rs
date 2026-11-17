//! Top application toolbar with clean branding, file operations, and settings access.
//!
//! Follows ergonomic design standards:
//! - Visual clarity: Brand -> Active File -> Primary File Operations -> Settings
//! - Pointer-driven controls: Direct folder, save, close, and history workflows
//! - Natural states: Clear dirty indication
//! - Reactive internationalization updating instantly on language change
//! - Static SVG vector gear icon

use nsh_core::prelude::*;

use crate::state::{ActiveView, AppState, Tab};
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, NavPillVariant, icon_gear, nav_pill, ui_badge,
    ui_button, ui_chip,
};

/// Configuration and reactive signals for the top application toolbar.
#[derive(Clone, Copy)]
pub struct ToolbarProps {
    pub has_save: Signal<bool>,
    pub is_dirty: Signal<bool>,
    pub active_view: Signal<ActiveView>,
    pub active_tab: Signal<Tab>,
    pub settings_open: Signal<bool>,
    pub close_confirm_open: Signal<bool>,
    pub folder_dialog_open: Signal<bool>,
    pub folder_dialog_path: Signal<String>,
    pub folder_dialog_error: Signal<Option<String>>,
    pub lang_signal: Signal<String>,
    pub file_revision: Signal<u64>,
    pub drafts_revision: Signal<u64>,
    pub pending_change_count: Signal<usize>,
    pub open_folder_after_close: Signal<bool>,
}

pub fn render_toolbar(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    props: ToolbarProps,
) -> impl IntoElement {
    let ToolbarProps {
        has_save,
        is_dirty,
        active_view,
        active_tab,
        settings_open,
        close_confirm_open,
        folder_dialog_open,
        folder_dialog_path,
        folder_dialog_error,
        lang_signal,
        file_revision,
        drafts_revision,
        pending_change_count,
        open_folder_after_close,
    } = props;
    // Overlay triggers take focus back when their dialog closes.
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

    let i18n = state.with(|s| s.i18n.clone());

    view()
        .flex_col()
        .w_full()
        .bg(colors::BG_HEADER)
        .border_b(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .w_full()
                .px(px(16.0))
                .py(px(8.0))
                .child(
                    view()
                        .flex_row()
                        .flex_1()
                        .items_center()
                        .gap(px(10.0))
                        .min_w(px(0.0))
                        .child(
                            text(move || {
                                let _ = lang_signal.get();
                                state.with(|s| s.t("app.title"))
                            })
                            .font_weight(FontWeight::BOLD)
                            .text_base()
                            .text_color(colors::TEXT_HEADING),
                        )
                        .child(when(
                            move || has_save.get(),
                            move || {
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .min_w(px(0.0))
                                    .child(
                                        text(move || {
                                            let _ = lang_signal.get();
                                            let _ = file_revision.get();
                                            state.with(|s| {
                                                let folder = s
                                                    .game_folder
                                                    .as_ref()
                                                    .and_then(|path| path.file_name())
                                                    .and_then(|name| name.to_str())
                                                    .unwrap_or("folder");
                                                format!(
                                                    "{folder} / {} ({}/{})",
                                                    s.active_slot_name(),
                                                    s.active_slot_idx + 1,
                                                    s.available_slots.len().max(1)
                                                )
                                            })
                                        })
                                        .max_w(px(360.0))
                                        .truncate()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors::TEXT_SECONDARY),
                                    )
                                    .child(
                                        ui_button(
                                            move || {
                                                let _ = lang_signal.get();
                                                format!(
                                                    "‹ {}",
                                                    state.with(|s| { s.t("action.previous_file") })
                                                )
                                            },
                                            ButtonVariant::Ghost,
                                            ButtonSize::Sm,
                                            move || {
                                                let result = state.with(|s| {
                                                    let switched = s.prev_slot();
                                                    (
                                                        switched,
                                                        s.status_message.clone(),
                                                        s.is_dirty(),
                                                    )
                                                });
                                                if result.0 {
                                                    status_text.set(result.1);
                                                    is_dirty.set(result.2);
                                                    file_revision.update(|value| {
                                                        *value = value.wrapping_add(1)
                                                    });
                                                }
                                            },
                                        )
                                        .accessibility_label(move || {
                                            let _ = lang_signal.get();
                                            Some(state.with(|s| s.t("action.previous_file")).into())
                                        }),
                                    )
                                    .child(
                                        ui_button(
                                            move || {
                                                let _ = lang_signal.get();
                                                format!(
                                                    "{} ›",
                                                    state.with(|s| { s.t("action.next_file") })
                                                )
                                            },
                                            ButtonVariant::Ghost,
                                            ButtonSize::Sm,
                                            move || {
                                                let result = state.with(|s| {
                                                    let switched = s.next_slot();
                                                    (
                                                        switched,
                                                        s.status_message.clone(),
                                                        s.is_dirty(),
                                                    )
                                                });
                                                if result.0 {
                                                    status_text.set(result.1);
                                                    is_dirty.set(result.2);
                                                    file_revision.update(|value| {
                                                        *value = value.wrapping_add(1)
                                                    });
                                                }
                                            },
                                        )
                                        .accessibility_label(move || {
                                            let _ = lang_signal.get();
                                            Some(state.with(|s| s.t("action.next_file")).into())
                                        }),
                                    )
                                    .child(ui_button(
                                        move || {
                                            let _ = lang_signal.get();
                                            state.with(|s| s.t("action.refresh"))
                                        },
                                        ButtonVariant::Ghost,
                                        ButtonSize::Sm,
                                        move || {
                                            let (refreshed, status, dirty) = state.with(|s| {
                                                let refreshed = s.refresh_workspace();
                                                (refreshed, s.status_message.clone(), s.is_dirty())
                                            });
                                            status_text.set(status);
                                            is_dirty.set(dirty);
                                            if refreshed {
                                                has_save.set(true);
                                                file_revision
                                                    .update(|value| *value = value.wrapping_add(1));
                                            }
                                        },
                                    ))
                                    .child(when(
                                        move || is_dirty.get(),
                                        move || {
                                            let _ = lang_signal.get();
                                            ui_badge(
                                                state.with(|s| s.t("app.unsaved_changes")),
                                                BadgeVariant::Warning,
                                            )
                                        },
                                    ))
                            },
                        )),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.0))
                        // Only a loaded workspace needs a folder action here; on the welcome
                        // screen the hero button is the single affordance for it.
                        .child(when(
                            move || has_save.get(),
                            move || {
                                ui_button(
                                    move || {
                                        let _ = lang_signal.get();
                                        state.with(|s| s.t("action.open_folder"))
                                    },
                                    ButtonVariant::Secondary,
                                    ButtonSize::Sm,
                                    move || {
                                        if is_dirty.get() {
                                            open_folder_after_close.set(true);
                                            close_confirm_open.set(true);
                                            return;
                                        }
                                        folder_dialog_path.set(state.with(|s| {
                                            s.config
                                                .last_game_folder
                                                .as_ref()
                                                .map(|path| path.display().to_string())
                                                .unwrap_or_default()
                                        }));
                                        folder_dialog_error.set(None);
                                        folder_dialog_open.set(true);
                                    },
                                )
                                .element_ref(&folder_ref)
                            },
                        ))
                        .child(when(
                            move || has_save.get(),
                            move || {
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(ui_button(
                                        move || {
                                            let _ = lang_signal.get();
                                            state.with(|s| s.t("action.save"))
                                        },
                                        ButtonVariant::Primary,
                                        ButtonSize::Sm,
                                        move || {
                                            let message = state.with(|s| {
                                                s.save_all();
                                                (s.status_message.clone(), s.is_dirty())
                                            });
                                            status_text.set(message.0);
                                            is_dirty.set(message.1);
                                            drafts_revision.update(|revision| {
                                                *revision = revision.wrapping_add(1);
                                            });
                                        },
                                    ))
                                    .child(ui_button(
                                        move || {
                                            let _ = lang_signal.get();
                                            state.with(|s| s.t("action.close"))
                                        },
                                        ButtonVariant::Secondary,
                                        ButtonSize::Sm,
                                        move || {
                                            if is_dirty.get() {
                                                open_folder_after_close.set(false);
                                                close_confirm_open.set(true);
                                                return;
                                            }
                                            state.with(|s| s.close_file());
                                            status_text.set(None);
                                            has_save.set(false);
                                            is_dirty.set(false);
                                        },
                                    ))
                            },
                        ))
                        .child(
                            ui_chip(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(icon_gear(14.0))
                                    .child(
                                        text(move || {
                                            let _ = lang_signal.get();
                                            state.with(|s| s.t("action.settings"))
                                        })
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors::TEXT_SECONDARY),
                                    ),
                                move || settings_open.set(true),
                            )
                            .element_ref(&settings_ref),
                        ),
                ),
        )
        .child(when(
            move || has_save.get(),
            move || {
                let i18n = i18n.clone();
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.0))
                    .w_full()
                    .px(px(16.0))
                    .py(px(5.0))
                    .bg(colors::BG_SIDEBAR)
                    .border_t(px(1.0))
                    .border_color(colors::BORDER_SUBTLE)
                    .child(workspace_nav_button(
                        move || {
                            let _ = lang_signal.get();
                            state.with(|s| s.t("action.studio"))
                        },
                        ActiveView::Editor(Tab::Units),
                        active_view,
                        move || {
                            active_tab.set(Tab::Units);
                            active_view.set(ActiveView::Editor(Tab::Units));
                        },
                    ))
                    .child(workspace_nav_button(
                        move || {
                            let _ = lang_signal.get();
                            state.with(|s| s.t("action.files"))
                        },
                        ActiveView::Files,
                        active_view,
                        move || active_view.set(ActiveView::Files),
                    ))
                    .child(workspace_nav_button(
                        move || {
                            let _ = lang_signal.get();
                            let i18n = i18n.clone();
                            let label = i18n.t("action.changes");
                            let count = pending_change_count.get();
                            if count > 0 {
                                format!("{label} ({count})")
                            } else {
                                label.to_string()
                            }
                        },
                        ActiveView::PendingChanges,
                        active_view,
                        move || active_view.set(ActiveView::PendingChanges),
                    ))
                    .child(workspace_nav_button(
                        move || {
                            let _ = lang_signal.get();
                            state.with(|s| s.t("action.history"))
                        },
                        ActiveView::History,
                        active_view,
                        move || active_view.set(ActiveView::History),
                    ))
                    .child(workspace_nav_button(
                        move || {
                            let _ = lang_signal.get();
                            state.with(|s| s.t("action.recovery"))
                        },
                        ActiveView::Recovery,
                        active_view,
                        move || active_view.set(ActiveView::Recovery),
                    ))
            },
        ))
}

fn workspace_nav_button(
    label: impl IntoReactive<SharedString> + 'static,
    destination: ActiveView,
    active_view: Signal<ActiveView>,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let is_selected = move || match destination {
        ActiveView::Editor(_) => matches!(active_view.get(), ActiveView::Editor(_)),
        _ => active_view.get() == destination,
    };
    nav_pill(
        is_selected,
        NavPillVariant::Filled,
        false,
        text(label)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(move || {
                if is_selected() {
                    colors::TEXT_ON_PRIMARY
                } else {
                    colors::TEXT_SECONDARY
                }
            }),
        on_press,
    )
}
