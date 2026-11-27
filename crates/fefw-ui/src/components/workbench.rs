//! Persistent desktop navigation and commit controls beside a stable editor canvas.

use nsh_core::prelude::*;

use crate::state::stores::FocusReturn;
use crate::state::{
    ActiveView, FeedbackStore, NavigationStore, PreferencesStore, Tab, WorkspaceStore,
};
use crate::theme::{colors, layout};
use crate::ui::{
    ButtonSize, ButtonVariant, SelectItem, icon_check, icon_chevron_down, icon_coins, icon_folder,
    icon_gear, icon_history, icon_shield, icon_users, ui_button, workspace_command,
    workspace_destination, workspace_icon_button, workspace_slot_select, workspace_tooltip,
};

use super::workspace_shell::render_workspace_shell;

const DOMAINS: [(&str, &str, Tab, &str); 5] = [
    ("nav.units", "units", Tab::Units, "units"),
    ("nav.convoy", "convoy", Tab::Convoy, "folder"),
    ("nav.economy", "economy", Tab::Economy, "coins"),
    ("nav.supports", "supports", Tab::Supports, "shield"),
    ("nav.flags", "flags", Tab::Flags, "check"),
];

fn destination(key: &'static str, id: &str, target: ActiveView, icon: &'static str) -> View {
    let workspace = WorkspaceStore::get();
    let navigation = NavigationStore::get();
    let preferences = PreferencesStore::get();
    let icon = match icon {
        "folder" => icon_folder(16.0).into_element(),
        "units" => icon_users(16.0).into_element(),
        "coins" => icon_coins(16.0).into_element(),
        "shield" => icon_shield(16.0).into_element(),
        "check" => icon_check(16.0).into_element(),
        "history" => icon_history(16.0).into_element(),
        _ => icon_users(16.0).into_element(),
    };
    view().test_id(id).flex_none().child(
        workspace_destination(
            move || preferences.text(key),
            icon,
            move || navigation.active_view.get() == target,
            move || navigation.navigate(target, workspace.current_file.get_untracked()),
        )
        .flex_none()
        .w_full()
        .disabled(move || matches!(target, ActiveView::Editor(_)) && !workspace.editable()),
    )
}

fn anchor() -> View {
    let workspace = WorkspaceStore::get();
    let preferences = PreferencesStore::get();
    let folder_ref = element_ref();
    workspace.folder_trigger.replace(Some(folder_ref));
    view()
        .test_id("workspace-anchor")
        .flex_row()
        .items_center()
        .gap_1()
        .min_w(px(0.0))
        .child(
            view()
                .test_id("workspace-slot-select")
                .flex_1()
                .min_w(px(0.0))
                .child(workspace_slot_select(
                    move || Some(preferences.text("toolbar.choose_slot").into()),
                    move || {
                        workspace
                            .snapshot
                            .get()
                            .slots
                            .into_iter()
                            .map(|slot| {
                                let key = if slot.has_drafts {
                                    Some("toolbar.draft")
                                } else if slot.changed {
                                    Some("app.unsaved_changes")
                                } else if !slot.editable {
                                    Some("toolbar.read_only")
                                } else {
                                    None
                                };
                                let title = key.map_or_else(
                                    || slot.path.clone(),
                                    |key| format!("{} · {}", slot.path, preferences.text(key)),
                                );
                                SelectItem::new(slot.file_id.0.to_string(), title)
                            })
                            .collect()
                    },
                    move || {
                        workspace
                            .current_file
                            .get()
                            .map(|file| file.0.to_string().into())
                    },
                    view()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .min_w(px(0.0))
                        .flex_1()
                        .child(
                            text(move || {
                                let file = workspace.current_file.get();
                                workspace.snapshot.with(|snapshot| {
                                    snapshot
                                        .slots
                                        .iter()
                                        .find(|slot| Some(slot.file_id) == file)
                                        .map(|slot| slot.path.clone())
                                        .unwrap_or_default()
                                })
                            })
                            .text_sm()
                            .flex_1()
                            .min_w(px(0.0))
                            .truncate(),
                        )
                        .child(icon_chevron_down(14.0)),
                    move || workspace.saving.get(),
                    move |value| {
                        if let Some(file) =
                            value.as_ref().and_then(|value| value.parse::<u64>().ok())
                        {
                            workspace.select_file(crate::application::workspace::FileId(file));
                        }
                    },
                )),
        )
        .child(
            view().test_id("workspace-open-folder").child(
                workspace_icon_button(
                    move || Some(preferences.text("action.open_folder").into()),
                    icon_folder(16.0),
                    move || {
                        workspace.return_focus.set(Some(FocusReturn::Folder));
                        workspace.request_folder();
                    },
                )
                .element_ref(&folder_ref)
                .disabled(workspace.saving),
            ),
        )
}

fn utility_controls() -> View {
    let workspace = WorkspaceStore::get();
    let preferences = PreferencesStore::get();
    let settings_ref = element_ref();
    workspace.settings_trigger.replace(Some(settings_ref));
    view().flex_none().child(
        view().test_id("open-settings").child(
            workspace_command(
                view()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(icon_gear(16.0))
                    .child(text(move || preferences.text("action.settings")).text_sm()),
                move || {
                    workspace.return_focus.set(Some(FocusReturn::Settings));
                    preferences.settings_open.set(true);
                },
            )
            .w_full()
            .justify_start()
            .element_ref(&settings_ref),
        ),
    )
}

fn commit_controls() -> View {
    let workspace = WorkspaceStore::get();
    let navigation = NavigationStore::get();
    let preferences = PreferencesStore::get();
    view()
        .test_id("commit-dock")
        .flex_row()
        .items_center()
        .min_w(px(0.0))
        .flex_none()
        .gap_1()
        .child(
            view()
                .test_id("nav-changes-count")
                .flex_1()
                .min_w(px(0.0))
                .child(
                    workspace_command(
                        text(move || {
                            format!(
                                "{} ({})",
                                preferences.text("action.changes"),
                                workspace.snapshot.get().change_count()
                            )
                        })
                        .text_xs()
                        .min_w(px(0.0))
                        .truncate()
                        .text_color(colors::TEXT_PRIMARY),
                        move || {
                            navigation.navigate(
                                ActiveView::PendingChanges,
                                workspace.current_file.get_untracked(),
                            )
                        },
                    )
                    .flex_1()
                    .min_w(px(0.0))
                    .justify_start(),
                ),
        )
        .child(
            view()
                .test_id("workspace-save")
                .flex_none()
                .tooltip(workspace_tooltip(move || {
                    let snapshot = workspace.snapshot.get();
                    if snapshot.draft_count > 0 {
                        let files = snapshot
                            .slots
                            .iter()
                            .filter(|slot| slot.has_drafts)
                            .map(|slot| slot.path.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        preferences
                            .text("toolbar.save_blocked_drafts")
                            .replace("{count}", &snapshot.draft_count.to_string())
                            .replace("{files}", &files)
                    } else {
                        preferences.text("toolbar.save_scope")
                    }
                }))
                .child(
                    when(
                        move || {
                            workspace.editable() || workspace.snapshot.get().committed_count > 0
                        },
                        move || {
                            ui_button(
                                move || {
                                    preferences.text(if workspace.saving.get() {
                                        "toolbar.saving"
                                    } else {
                                        "action.save"
                                    })
                                },
                                ButtonVariant::Primary,
                                ButtonSize::Sm,
                                move || workspace.save(),
                            )
                            .flex_none()
                            .px_2()
                            .h(px(layout::CONTROL_HEIGHT))
                            .disabled(move || {
                                let snapshot = workspace.snapshot.get();
                                workspace.saving.get()
                                    || snapshot.committed_count == 0
                                    || snapshot.draft_count > 0
                            })
                        },
                    )
                    .otherwise(move || {
                        view().h(px(layout::CONTROL_HEIGHT)).justify_center().child(
                            text(move || preferences.text("toolbar.read_only"))
                                .text_sm()
                                .text_color(colors::STATUS_INFO),
                        )
                    }),
                ),
        )
}

fn domain_strip() -> View {
    view()
        .test_id("workspace-domains")
        .flex_none()
        .flex_col()
        .gap_1()
        .children(DOMAINS.into_iter().map(|(key, id, tab, icon)| {
            destination(
                key,
                &format!("nav-domain-{id}"),
                ActiveView::Editor(tab),
                icon,
            )
        }))
}

fn navigation_panel() -> View {
    let preferences = PreferencesStore::get();
    let workspace = WorkspaceStore::get();
    view()
        .test_id("workspace-navigation")
        .flex_col()
        .flex_none()
        .w(px(layout::SIDEBAR_WIDTH))
        .h_full()
        .bg(colors::BG_SIDEBAR)
        .px_2()
        .pt_2()
        .pb_2()
        .gap_2()
        .min_h(px(0.0))
        .border_r(px(1.0))
        .border_color(colors::BORDER_SUBTLE)
        .child(anchor().flex_none().px_1())
        .child(
            scroll()
                .test_id("workspace-navigation-scroll")
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .child(
                    view()
                        .flex_col()
                        .gap_4()
                        .px_1()
                        .child(
                            view()
                                .flex_col()
                                .gap_1()
                                .child(navigation_section(move || {
                                    preferences.text("sidebar.editing_domains")
                                }))
                                .child(domain_strip()),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap_1()
                                .child(navigation_section(move || {
                                    preferences.text("sidebar.archive_audit")
                                }))
                                .child(destination(
                                    "action.history",
                                    "nav-history",
                                    ActiveView::History,
                                    "history",
                                ))
                                .child(destination(
                                    "action.files",
                                    "nav-files",
                                    ActiveView::Files,
                                    "folder",
                                )),
                        ),
                ),
        )
        .child(
            view()
                .test_id("workspace-footer")
                .flex_none()
                .gap_2()
                .border_t(px(1.0))
                .border_color(colors::BORDER_SUBTLE)
                .pt_2()
                .child(when(
                    move || workspace.snapshot.get().change_count() > 0,
                    commit_controls,
                ))
                .child(utility_controls()),
        )
}

fn navigation_section(label: impl Fn() -> String + 'static) -> impl IntoElement {
    text(label)
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(colors::TEXT_MUTED)
        .px_2()
        .py_1()
}

fn view_header() -> View {
    let navigation = NavigationStore::get();
    let preferences = PreferencesStore::get();
    view()
        .test_id("view-header")
        .h(px(layout::VIEW_HEADER_HEIGHT))
        .flex_none()
        .px_4()
        .justify_center()
        .border_b(px(1.0))
        .border_color(colors::BORDER_SUBTLE)
        .child(
            text(move || {
                preferences.text(match navigation.active_view.get() {
                    ActiveView::Editor(tab) => {
                        DOMAINS
                            .iter()
                            .find(|(_, _, domain, _)| *domain == tab)
                            .expect("domain has a label")
                            .0
                    }
                    ActiveView::History => "action.history",
                    ActiveView::PendingChanges => "action.changes",
                    ActiveView::Files => "action.files",
                    ActiveView::FileContent => "files.details_title",
                })
            })
            .text_lg()
            .font_weight(FontWeight::SEMIBOLD),
        )
}

/// Builds the commands and canvas once, retaining focus and drafts through every resize.
pub fn render_workbench() -> impl IntoElement {
    NavigationStore::get().attach_workspace();
    let feedback = FeedbackStore::get();
    let preferences = PreferencesStore::get();
    view()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .flex_row()
        .child(navigation_panel())
        .child(
            view()
                .flex_row()
                .flex_1()
                .min_h(px(0.0))
                .min_w(px(0.0))
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .min_w(px(0.0))
                        .child(view_header())
                        .child(when(
                            move || {
                                feedback.message.with(|message| {
                                    message.as_ref().is_some_and(|(_, error)| *error)
                                })
                            },
                            move || {
                                view()
                                    .px_4()
                                    .py_2()
                                    .flex_row()
                                    .items_start()
                                    .gap_2()
                                    .child(crate::ui::ui_action_error_message(
                                        move || {
                                            preferences.text("editor.action_error.label.failure")
                                        },
                                        move || {
                                            feedback.message.with(|message| {
                                                message
                                                    .as_ref()
                                                    .map(|(text, _)| text.clone())
                                                    .unwrap_or_default()
                                            })
                                        },
                                    ))
                                    .child(ui_button(
                                        move || preferences.text("action.dismiss"),
                                        ButtonVariant::Ghost,
                                        ButtonSize::Sm,
                                        move || feedback.message.set(None),
                                    ))
                            },
                        ))
                        .child(render_workspace_shell()),
                ),
        )
}
