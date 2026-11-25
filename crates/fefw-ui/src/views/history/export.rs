//! Export pane: package one committed version into a destination folder.
//!
//! Export reads an immutable version and never rewrites the working baseline or
//! the dirty state. Global and excluded entries are not part of any version, so a
//! package can never contain them.

use std::path::PathBuf;

use nsh_core::prelude::*;

use crate::application::history::{VersionId, VersionRecord};

use crate::state::history::HistorySubMode;
use crate::state::operations::WorkspaceCoordinator;
use crate::state::{AppState, JobOutcome, WorkspaceOperation, dispatch};
use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, card_panel, text_input, ui_button, ui_selectable_row};

use super::list::{short_hex, source_locale_key};

/// Export reads an immutable committed version and never changes the working baseline.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ExportTarget {
    pub version_id: VersionId,
    pub display_number: u32,
    pub file_count: usize,
}

/// Builds the export target for one version.
#[must_use]
pub fn export_target(version: &VersionRecord) -> ExportTarget {
    ExportTarget {
        version_id: version.version_id,
        display_number: version.display_number,
        file_count: version.files.len(),
    }
}

/// Default package destination: the workspace's parent directory.
#[must_use]
pub fn default_export_dir(state: &AppState) -> Option<PathBuf> {
    state
        .workspace_root
        .as_ref()
        .and_then(|root| root.parent().map(std::path::Path::to_path_buf))
}

/// Suggested package name for a version, stable across runs.
#[must_use]
pub fn export_display_name(version: &VersionRecord) -> String {
    format!("version-{}", version.display_number)
}

pub fn history_export_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    sub_mode: Signal<HistorySubMode>,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let revision = signal(0u64);
    let destination = signal(
        state
            .with(|s| {
                s.history_view
                    .export_target_dir
                    .clone()
                    .or_else(|| default_export_dir(s))
            })
            .map(|path| path.display().to_string())
            .unwrap_or_default(),
    );
    let busy = signal(false);
    // The export card can leave the tree while the worker runs; poll under the pane owner so
    // the completion still installs its status.
    let export_owner = Owner::current();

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
                        )
                        .child(
                            text(state.with(|s| s.t("history.export_no_baseline_change")))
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
            let _ = revision.get();
            let dirty = is_dirty.get();
            let (versions, selected) = state.with(|s| {
                (
                    s.history_view.versions.clone(),
                    s.history_view.selected_version_id,
                )
            });
            let version = selected.and_then(|selected| {
                versions
                    .iter()
                    .find(|version| version.version_id == selected)
                    .cloned()
            });

            let Some(version) = version else {
                return card_panel(
                    state.with(|s| s.t("history.no_version_selected")),
                    Some(state.with(|s| s.t("history.select_version"))),
                    view()
                        .flex_col()
                        .gap(px(8.0))
                        .p(px(8.0))
                        .children(versions.into_iter().map(|version| {
                            let version_id = version.version_id;
                            let label = format!(
                                "{} #{} · {}",
                                state.with(|s| s.t("history.version_label")),
                                version.display_number,
                                state.with(|s| s.t(source_locale_key(version.source_kind)))
                            );
                            ui_selectable_row(
                                move || false,
                                SharedString::from(label.clone()),
                                move || {
                                    state.with(|s| {
                                        s.history_view.selected_version_id = Some(version_id)
                                    });
                                    revision.update(|value| *value = value.wrapping_add(1));
                                },
                                view()
                                    .child(text(label).text_xs().text_color(colors::TEXT_PRIMARY)),
                            )
                        })),
                )
                .into_element();
            };

            let target = export_target(&version);
            let display_name = export_display_name(&version);
            let version_id = target.version_id;
            let name = display_name.clone();

            let mut body = view()
                .flex_col()
                .gap(px(10.0))
                .p(px(8.0))
                .child(
                    text(format!(
                        "{} #{} · {} · {}",
                        state.with(|s| s.t("history.target")),
                        target.display_number,
                        state.with(|s| s.t(source_locale_key(version.source_kind))),
                        state.with(|s| s
                            .t("history.file_count")
                            .replace("{count}", &target.file_count.to_string()))
                    ))
                    .text_sm()
                    .text_color(colors::TEXT_PRIMARY),
                )
                .child(
                    text(format!(
                        "{}: {}…",
                        state.with(|s| s.t("history.manifest_label")),
                        short_hex(&version.manifest_hash)
                    ))
                    .text_xs()
                    .text_color(colors::TEXT_MUTED),
                )
                .child(
                    text(format!(
                        "{}: {name}",
                        state.with(|s| s.t("history.export_package_name"))
                    ))
                    .text_xs()
                    .text_color(colors::TEXT_MUTED),
                );

            if dirty {
                body = body.child(
                    text(state.with(|s| s.t("history.export_dirty_notice")))
                        .text_xs()
                        .text_color(colors::STATUS_WARNING),
                );
            }

            body = body
                .child(
                    text(state.with(|s| s.t("history.export_destination")))
                        .text_xs()
                        .text_color(colors::TEXT_SECONDARY),
                )
                .child(text_input(
                    state.with(|s| s.t("history.export_destination")),
                    state.with(|s| s.t("history.export_destination_placeholder")),
                    destination,
                ))
                .child(
                    view().flex_row().justify_end().child(
                        ui_button(
                            state.with(|s| s.t("history.generate_export")),
                            ButtonVariant::Primary,
                            ButtonSize::Sm,
                            move || {
                                let path = destination.get().trim().to_string();
                                if path.is_empty() {
                                    let message =
                                        state.with(|s| s.t("history.export_select_destination"));
                                    state
                                        .with(|s| s.status_message = Some((message.clone(), true)));
                                    status_text.set(Some((message, true)));
                                    return;
                                }
                                let destination_path = PathBuf::from(path);
                                state.with(|s| {
                                    s.history_view.export_target_dir =
                                        Some(destination_path.clone());
                                });
                                let prepared = state.with(|s| {
                                    WorkspaceCoordinator::prepare_export(
                                        s,
                                        version_id,
                                        destination_path.clone(),
                                        name.clone(),
                                    )
                                });
                                let job = match prepared {
                                    Ok(job) => job,
                                    Err(error) => {
                                        let message = format!(
                                            "{}: {error}",
                                            state.with(|s| s.t("history.export_failed"))
                                        );
                                        state.with(|s| {
                                            s.status_message = Some((message.clone(), true))
                                        });
                                        status_text.set(Some((message, true)));
                                        return;
                                    }
                                };
                                // Exporting reads version objects; a delete collects them. Claim
                                // the workspace for the whole worker leg so no save, restore, or
                                // delete interleaves with the read.
                                if let Err(message) = state
                                    .with(|s| s.begin_operation(WorkspaceOperation::Export))
                                {
                                    status_text.set(Some((message, true)));
                                    return;
                                }
                                busy.set(true);
                                // The export reads version objects and writes a package, so it
                                // runs on a blocking worker; the engine task only installs the
                                // status once the owned job is done.
                                export_owner.run(|| {
                                    dispatch(
                                        move || job.execute(),
                                        move |outcome| {
                                            busy.set(false);
                                            let (message, failed) = state.with(|s| {
                                                s.end_operation();
                                                let (message, failed) = match outcome {
                                                    JobOutcome::Done(Ok(package)) => (
                                                        format!(
                                                            "{} {}",
                                                            s.t("history.export_succeeded"),
                                                            package.display()
                                                        ),
                                                        false,
                                                    ),
                                                    JobOutcome::Done(Err(error)) => (
                                                        format!(
                                                            "{}: {error}",
                                                            s.t("history.export_failed")
                                                        ),
                                                        true,
                                                    ),
                                                    JobOutcome::WorkerFailed => {
                                                        tracing::warn!(
                                                            "the export worker stopped without a package"
                                                        );
                                                        (s.t("history.export_failed"), true)
                                                    }
                                                };
                                                s.status_message =
                                                    Some((message.clone(), failed));
                                                (message, failed)
                                            });
                                            status_text.set(Some((message, failed)));
                                        },
                                    );
                                });
                            },
                        )
                        .disabled(move || busy.get()),
                    ),
                );

            card_panel(
                state.with(|s| {
                    s.t("history.export_version_package")
                        .replace("{version}", &target.display_number.to_string())
                }),
                Some(state.with(|s| s.t("history.export_desc"))),
                body,
            )
            .into_element()
        }))
}
