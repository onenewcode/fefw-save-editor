//! Managed export package generator view.

use nsh_core::prelude::*;
use std::path::PathBuf;

use crate::state::AppState;
use crate::state::history::HistorySubMode;
use crate::state::operations::WorkspaceCoordinator;
use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, card_panel, ui_button};

pub fn history_export_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    sub_mode: Signal<HistorySubMode>,
) -> impl IntoElement {
    let dest_path = signal(None::<PathBuf>);

    view()
        .flex_col()
        .gap(px(16.0))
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
                            text("Export Managed Version Package")
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text("Packages managed files, manifest.json, coverage.json (noting Global excluded), and export.json into an atomic folder.")
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(ui_button(
                    "Cancel",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        sub_mode.set(HistorySubMode::List);
                    },
                )),
        )
        .child(dynamic(move || {
            let (target_id, version_num) = state.with(|s| {
                if let (Some(repo), Some(vid)) =
                    (&s.history_repo, s.history_view.selected_version_id)
                    && let Ok(Some(v)) = repo.get_version(vid)
                {
                    return (Some(vid), v.display_number);
                }
                (None, 0)
            });

            if target_id.is_none() {
                return card_panel(
                    "No Version Selected",
                    Some("Notice"),
                    view().p(px(8.0)).child(text("Please select a version to export.").text_sm().text_color(colors::TEXT_MUTED)),
                )
                .into_element();
            }

            let vid = target_id.unwrap();

            card_panel(
                format!("Export Package for Version #{version_num}"),
                Some("Atomic package generation"),
                view()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .child(ui_button(
                                "Choose Destination Directory...",
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                move || {
                                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                        dest_path.set(Some(folder));
                                    }
                                },
                            ))
                            .child(
                                text(move || {
                                    dest_path
                                        .get()
                                        .map(|p| p.display().to_string())
                                        .unwrap_or_else(|| "No folder selected".to_string())
                                })
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                            ),
                    )
                    .child(
                        view()
                            .flex_row()
                            .justify_end()
                            .child(ui_button(
                                "Generate Export Package",
                                ButtonVariant::Primary,
                                ButtonSize::Sm,
                                move || {
                                    if let Some(dest) = dest_path.get() {
                                        state.with(|s| {
                                            let display_name = format!("Version #{version_num}");
                                            match WorkspaceCoordinator::export_version(s, vid, dest, &display_name) {
                                                Ok(pkg_path) => {
                                                    s.status_message = Some((
                                                        format!("Exported package successfully to {}", pkg_path.display()),
                                                        false,
                                                    ));
                                                    status_text.set(s.status_message.clone());
                                                }
                                                Err(e) => {
                                                    s.status_message = Some((format!("Export failed: {e}"), true));
                                                    status_text.set(s.status_message.clone());
                                                }
                                            }
                                        });
                                        sub_mode.set(HistorySubMode::List);
                                    } else {
                                        status_text.set(Some(("Please select a destination folder first.".to_string(), true)));
                                    }
                                },
                            )),
                    ),
            )
            .into_element()
        }))
}
