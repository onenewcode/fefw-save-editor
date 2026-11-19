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

            let Some(vid) = target_id else {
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
            };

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
                                let display_name = format!("Version #{version_num}");
                                // Build on the engine, export on a blocking worker, install the
                                // result. The pane does not unmount until the job finishes, so
                                // the spawned task's owner survives.
                                let job = state.with(|s| {
                                    WorkspaceCoordinator::prepare_export(s, vid, dest, display_name)
                                });
                                match job {
                                    Ok(job) => {
                                        let slot: std::sync::Arc<
                                            std::sync::Mutex<Option<Result<PathBuf, String>>>,
                                        > = std::sync::Arc::new(std::sync::Mutex::new(None));
                                        {
                                            let slot = std::sync::Arc::clone(&slot);
                                            blocking(move || {
                                                let outcome =
                                                    job.execute().map_err(|e| e.to_string());
                                                if let Ok(mut slot) = slot.lock() {
                                                    *slot = Some(outcome);
                                                }
                                            });
                                        }
                                        spawn(async move {
                                            let outcome = loop {
                                                let taken = slot
                                                    .lock()
                                                    .ok()
                                                    .and_then(|mut slot| slot.take());
                                                if let Some(outcome) = taken {
                                                    break outcome;
                                                }
                                                timer(std::time::Duration::from_millis(10)).await;
                                            };
                                            let message = state.with(|s| match outcome {
                                                Ok(pkg_path) => {
                                                    tracing::info!(
                                                        package = %pkg_path.display(),
                                                        version = version_num,
                                                        "history version exported"
                                                    );
                                                    (s.t("history.export_succeeded"), false)
                                                }
                                                Err(error) => {
                                                    tracing::warn!(%error, "history export failed");
                                                    (s.t("history.export_failed"), true)
                                                }
                                            });
                                            status_text.set(Some(message));
                                            sub_mode.set(HistorySubMode::List);
                                        });
                                    }
                                    Err(error) => {
                                        tracing::warn!(%error, "history export unavailable");
                                        let message = state.with(|s| s.t("history.export_failed"));
                                        status_text.set(Some((message, true)));
                                    }
                                }
                            }
                        },
                    ))),
            )
            .into_element()
        }))
}
