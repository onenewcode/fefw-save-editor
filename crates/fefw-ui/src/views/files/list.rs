//! Virtual workspace registry with stable file identities and attached inspection.

use nsh_core::prelude::*;

use crate::application::workspace::{FileCapability, FileId};
use crate::state::preferences::PreferencesStore;
use crate::state::stores::FocusReturn;
use crate::state::{ActiveView, AppState, FeedbackStore, NavigationStore, Tab, WorkspaceStore};
use crate::theme::{colors, layout};
use crate::ui::{BadgeVariant, ButtonSize, ButtonVariant, ui_badge, ui_button, ui_virtual_list};

#[derive(Clone, PartialEq, Eq)]
struct FileRow {
    file_id: Option<FileId>,
    path: String,
    byte_len: u64,
    digest: String,
    capability: FileCapability,
    exclusion_reason: Option<String>,
}

fn file_rows(state: &AppState) -> Vec<FileRow> {
    let Some(session) = state.workspace() else {
        return Vec::new();
    };
    let mut rows = session
        .documents()
        .iter()
        .map(|document| FileRow {
            file_id: Some(document.entry().file_id),
            path: document.entry().display_path.clone(),
            byte_len: document.working_bytes().len() as u64,
            digest: document
                .entry()
                .content_sha256
                .iter()
                .take(8)
                .map(|byte| format!("{byte:02x}"))
                .collect(),
            capability: document.entry().capability.clone(),
            exclusion_reason: None,
        })
        .collect::<Vec<_>>();
    rows.extend(
        session
            .coverage()
            .excluded_observations
            .iter()
            .filter(|observation| observation.path_key.is_exact_root_name("Global"))
            .map(|observation| FileRow {
                file_id: None,
                path: observation.path_key.display_path(),
                byte_len: 0,
                digest: String::new(),
                capability: FileCapability::Excluded,
                exclusion_reason: Some(observation.policy_reason.clone()),
            }),
    );
    rows
}

/// Lists managed files and root Global metadata without opening excluded content.
pub fn files_list_pane(
    state: Stored<AppState>,
    _feedback: FeedbackStore,
    active_view: Signal<ActiveView>,
    file_revision: Signal<u64>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let workspace = use_context::<WorkspaceStore>();
    let navigation = use_context::<NavigationStore>();
    let rows = computed(move || {
        let _ = file_revision.get();
        state.with(|state| file_rows(state))
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .flex_col()
        .gap_3()
        .child(
            text(move || preferences.text("files.title"))
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            text(move || {
                rows.with(|rows| {
                    let managed = rows.iter().filter(|row| row.file_id.is_some()).count();
                    format!(
                        "{}: {managed} · {}: {}",
                        preferences.text("files.managed"),
                        preferences.text("files.excluded"),
                        rows.len() - managed
                    )
                })
            })
            .text_xs()
            .text_color(colors::TEXT_MUTED),
        )
        .child(
            text(move || preferences.text("files.global_notice"))
                .text_xs()
                .text_color(colors::STATUS_INFO),
        )
        .child(
            ui_virtual_list(
                move || rows.with(Vec::len),
                move |position| {
                    dynamic(move || {
                        let Some(row) = rows.with(|rows| rows.get(position.index()).cloned())
                        else {
                            return view().into_element();
                        };
                        let _ = preferences.language.get();
                        let (badge, tone) = match &row.capability {
                            FileCapability::DomainEditable => {
                                ("files.badge_editable", BadgeVariant::Default)
                            }
                            FileCapability::ProtectedAuxiliary => {
                                ("files.badge_auxiliary", BadgeVariant::Info)
                            }
                            FileCapability::UnknownFormat => {
                                ("files.badge_unknown", BadgeVariant::Warning)
                            }
                            FileCapability::DecodingFailed(_) => {
                                ("files.badge_decode_failed", BadgeVariant::Warning)
                            }
                            FileCapability::Excluded => {
                                ("files.badge_excluded", BadgeVariant::Info)
                            }
                            FileCapability::ReadOnlyRaw => ("files.badge_raw", BadgeVariant::Info),
                        };
                        let editable = row.capability == FileCapability::DomainEditable;
                        let file_id = row.file_id;
                        let current_file = workspace
                            .map(|workspace| workspace.current_file.get_untracked())
                            .unwrap_or_else(|| state.with(|app| app.current_file_id));
                        let details_id = file_id.map_or_else(
                            || "file-details-action-unavailable".to_owned(),
                            |file| {
                                if current_file == Some(file) {
                                    "file-details-action".to_owned()
                                } else {
                                    format!("file-details-action-{}", file.0)
                                }
                            },
                        );
                        let details_ref = element_ref();
                        if let (Some(workspace), Some(file)) = (workspace, file_id)
                            && current_file == Some(file)
                        {
                            workspace.details_trigger.replace(Some(details_ref));
                        }
                        view()
                            .test_id(&format!(
                                "file-registry-{}",
                                file_id.map_or(0, |file| file.0)
                            ))
                            .flex_col()
                            .gap_2()
                            .py_3()
                            .border_b_1()
                            .border_color(colors::BORDER_SUBTLE)
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_3()
                                    .child(
                                        text(row.path)
                                            .text_sm()
                                            .font_weight(FontWeight::MEDIUM)
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .truncate(),
                                    )
                                    .child(ui_badge(preferences.text(badge), tone))
                                    .child(when(
                                        move || file_id.is_some(),
                                        move || {
                                            view()
                                                .flex_row()
                                                .gap_2()
                                                .child(when(
                                                    move || editable,
                                                    move || {
                                                        ui_button(
                                                            move || {
                                                                preferences
                                                                    .text("files.open_studio")
                                                            },
                                                            ButtonVariant::Secondary,
                                                            ButtonSize::Sm,
                                                            move || {
                                                                let Some(file_id) = file_id else {
                                                                    return;
                                                                };
                                                                if let Some(workspace) = workspace {
                                                                    workspace.select_file(file_id);
                                                                } else {
                                                                    state.with(|app| {
                                                                        app.select_file(file_id)
                                                                    });
                                                                    file_revision.update(
                                                                        |revision| {
                                                                            *revision = revision
                                                                                .wrapping_add(1)
                                                                        },
                                                                    );
                                                                }
                                                                active_view.set(
                                                                    ActiveView::Editor(Tab::Units),
                                                                );
                                                            },
                                                        )
                                                    },
                                                ))
                                                .child(
                                                    view().test_id(&details_id).child(
                                                        ui_button(
                                                            move || {
                                                                preferences
                                                                    .text("files.view_details")
                                                            },
                                                            ButtonVariant::Ghost,
                                                            ButtonSize::Sm,
                                                            move || {
                                                                let Some(file_id) = file_id else {
                                                                    return;
                                                                };
                                                                if let Some(workspace) = workspace {
                                                                    workspace
                                                                        .details_trigger
                                                                        .replace(Some(details_ref));
                                                                    workspace.return_focus.set(
                                                                        Some(FocusReturn::Details),
                                                                    );
                                                                    workspace.select_file(file_id);
                                                                } else {
                                                                    state.with(|app| {
                                                                        app.select_file(file_id)
                                                                    });
                                                                    file_revision.update(
                                                                        |revision| {
                                                                            *revision = revision
                                                                                .wrapping_add(1)
                                                                        },
                                                                    );
                                                                }
                                                                if let Some(navigation) = navigation
                                                                {
                                                                    active_view
                                                                        .set(ActiveView::Files);
                                                                    navigation
                                                                        .details_open
                                                                        .set(true);
                                                                } else {
                                                                    active_view.set(
                                                                        ActiveView::FileContent,
                                                                    );
                                                                }
                                                            },
                                                        )
                                                        .element_ref(&details_ref),
                                                    ),
                                                )
                                        },
                                    )),
                            )
                            .child(if row.exclusion_reason.is_some() {
                                view()
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        text(preferences.text("files.excluded_policy"))
                                            .text_xs()
                                            .text_color(colors::TEXT_MUTED),
                                    )
                                    .child(
                                        text(preferences.text("files.metadata_only"))
                                            .text_xs()
                                            .text_color(colors::TEXT_MUTED),
                                    )
                            } else {
                                view()
                                    .flex_row()
                                    .gap_4()
                                    .child(
                                        text(format!(
                                            "{}: {}",
                                            preferences.text("files.size_label"),
                                            row.byte_len
                                        ))
                                        .text_xs()
                                        .font_family("monospace")
                                        .text_color(colors::TEXT_MUTED),
                                    )
                                    .child(
                                        text(format!("SHA-256: {}", row.digest))
                                            .text_xs()
                                            .font_family("monospace")
                                            .text_color(colors::TEXT_MUTED),
                                    )
                            })
                            .into_element()
                    })
                },
            )
            .keys(move || {
                rows.with(|rows| {
                    rows.iter()
                        .map(|row| {
                            row.file_id.map_or_else(
                                || format!("excluded:{}", row.path),
                                |id| id.0.to_string(),
                            )
                        })
                        .collect::<Vec<_>>()
                })
            })
            .estimated_item_size(px(layout::FILE_ROW_HEIGHT))
            .empty(
                text(move || preferences.text("files.empty"))
                    .text_sm()
                    .text_color(colors::TEXT_MUTED),
            ),
        )
}
