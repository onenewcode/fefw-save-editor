//! Managed export package generator view.

use nsh_core::prelude::*;
use std::path::PathBuf;

use crate::state::AppState;
use crate::state::history::HistorySubMode;
use crate::state::operations::WorkspaceCoordinator;
use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, card_panel, text_input, ui_button};

pub fn history_export_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    sub_mode: Signal<HistorySubMode>,
) -> impl IntoElement {
    let destination = signal(String::new());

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
                            text(state.with(|s| s.t("history.export_title")))
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(state.with(|s| s.t("history.export_desc")))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(ui_button(
                    state.with(|s| s.t("action.cancel")),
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
                    state.with(|s| s.t("history.no_version_selected")),
                    Some(state.with(|s| s.t("history.notice"))),
                    view().p(px(8.0)).child(
                        text(state.with(|s| s.t("history.select_version")))
                            .text_sm()
                            .text_color(colors::TEXT_MUTED),
                    ),
                )
                .into_element();
            }

            let vid = target_id.unwrap();

            card_panel(
                state
                    .with(|s| s.t("history.export_version_package"))
                    .replace("{version}", &version_num.to_string()),
                Some(state.with(|s| s.t("history.export_desc"))),
                view()
                    .flex_col()
                    .gap(px(12.0))
                    .child(text_input(
                        state.with(|s| s.t("history.export_destination")),
                        state.with(|s| s.t("history.export_destination_placeholder")),
                        destination,
                    ))
                    .child(view().flex_row().justify_end().child(ui_button(
                        state.with(|s| s.t("history.generate_export")),
                        ButtonVariant::Primary,
                        ButtonSize::Sm,
                        move || {
                            let destination = destination.get();
                            if destination.trim().is_empty() {
                                status_text.set(Some((
                                    state.with(|s| s.t("history.export_select_destination")),
                                    true,
                                )));
                            } else {
                                let dest = PathBuf::from(destination.trim());
                                let message = state.with(|s| {
                                    let display_name = format!("Version #{version_num}");
                                    match WorkspaceCoordinator::export_version(
                                        s,
                                        vid,
                                        dest,
                                        &display_name,
                                    ) {
                                        Ok(pkg_path) => {
                                            tracing::info!(
                                                package = %pkg_path.display(),
                                                version = version_num,
                                                "history version exported"
                                            );
                                            s.status_message =
                                                Some((s.t("history.export_succeeded"), false));
                                        }
                                        Err(error) => {
                                            tracing::warn!(%error, "history export failed");
                                            s.status_message =
                                                Some((s.t("history.export_failed"), true));
                                        }
                                    }
                                    s.status_message.clone()
                                });
                                status_text.set(message);
                                sub_mode.set(HistorySubMode::List);
                            }
                        },
                    ))),
            )
            .into_element()
        }))
}
