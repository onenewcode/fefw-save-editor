//! Export pane: package one committed version into a destination folder.
//!
//! Export reads an immutable version and never rewrites the working baseline or
//! the dirty state. Global and excluded entries are not part of any version, so a
//! package can never contain them.

use std::path::PathBuf;

use nsh_core::prelude::*;

use crate::application::history::{VersionId, VersionRecord};

use crate::state::history::HistorySubMode;
use crate::state::{
    AppState, FeedbackStore, JobOutcome, PreferencesStore, WorkspaceOperation, WorkspaceStore,
    dispatch,
};
use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, card_panel, text_input, ui_button};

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
    state.workspace()?.root_path().parent().map(PathBuf::from)
}

/// Suggested package name for a version, stable across runs.
#[must_use]
pub fn export_display_name(version: &VersionRecord) -> String {
    format!("version-{}", version.display_number)
}

pub fn history_export_pane(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    sub_mode: Signal<HistorySubMode>,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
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
    let export_owner =
        use_context::<WorkspaceStore>().map_or_else(Owner::current, WorkspaceStore::owner);

    view()
        .flex_col()
        .gap_4()
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    view()
                        .flex_col()
                        .gap_1()
                        .child(
                            text(move || preferences.text("history.export_title"))
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(move || preferences.text("history.export_desc"))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        )
                        .child(
                            text(move || preferences.text("history.export_no_baseline_change"))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(ui_button(
                    move || preferences.text("action.cancel"),
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        sub_mode.set(HistorySubMode::List);
                    },
                )),
        )
        .child(dynamic(move || {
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
                        .gap_2()
                        .p_2()
                        .child(ui_button(move || preferences.text("history.select_version"), ButtonVariant::Secondary, ButtonSize::Sm, move || sub_mode.set(HistorySubMode::List))),
                )
                .into_element();
            };

            let target = export_target(&version);
            let display_name = export_display_name(&version);
            let version_id = target.version_id;
            let name = display_name.clone();
            let package_name = name.clone();

            let mut body = view()
                .flex_col()
                .gap_3()
                .p_2()
                .child(
                    text(move || format!(
                        "{} #{} · {} · {}",
                        preferences.text("history.target"),
                        target.display_number,
                        preferences.text(source_locale_key(version.source_kind)),
                        preferences.text("history.file_count").replace("{count}", &target.file_count.to_string())
                    ))
                    .text_sm()
                    .text_color(colors::TEXT_PRIMARY),
                )
                .child(
                    text(move || format!(
                        "{}: {}…",
                        preferences.text("history.manifest_label"),
                        short_hex(&version.manifest_hash)
                    ))
                    .text_xs()
                    .text_color(colors::TEXT_MUTED),
                )
                .child(
                    text(move || format!(
                        "{}: {package_name}",
                        preferences.text("history.export_package_name")
                    ))
                    .text_xs()
                    .text_color(colors::TEXT_MUTED),
                );

            if dirty {
                body = body.child(
                    text(move || preferences.text("history.export_dirty_notice"))
                        .text_xs()
                        .text_color(colors::STATUS_WARNING),
                );
            }

            body = body
                .child(
                    text(move || preferences.text("history.export_destination"))
                        .text_xs()
                        .text_color(colors::TEXT_SECONDARY),
                )
                .child(text_input(
                    move || preferences.text("history.export_destination"),
                    move || preferences.text("history.export_destination_placeholder"),
                    destination,
                ))
                .child(
                    view().flex_row().justify_end().child(
                        ui_button(
                            move || preferences.text("history.generate_export"),
                            ButtonVariant::Primary,
                            ButtonSize::Sm,
                            move || {
                                let path = destination.get().trim().to_string();
                                if path.is_empty() {
                                    let message =
                                        state.with(|s| s.t("history.export_select_destination"));
                                    feedback.error(message);
                                    return;
                                }
                                let destination_path = PathBuf::from(path);
                                state.with(|s| {
                                    s.history_view.export_target_dir =
                                        Some(destination_path.clone());
                                });
                                let prepared = state.with(|s| {
                                    s.prepare_export(version_id,
                                        destination_path.clone(),
                                        name.clone(),
                                    )
                                });
                                let job = match prepared {
                                    Ok(job) => job,
                                    Err(error) => {
                                        tracing::warn!(%error, "prepare history export failed");
                                        let message = state.with(|s| s.t("history.export_failed"));
                                        feedback.error(message);
                                        return;
                                    }
                                };
                                // Exporting reads version objects; a delete collects them. Claim
                                // the workspace for the whole worker leg so no save, restore, or
                                // delete interleaves with the read.
                                if let Err(message) = state
                                    .with(|s| s.begin_operation(WorkspaceOperation::Export))
                                {
                                    feedback.error(message);
                                    return;
                                }
                                busy.set(true);
                                // The export reads version objects and writes a package, so it
                                // runs on a blocking worker; the engine task only installs the
                                // status once the owned job is done.
                                export_owner.run(|| {
                                    dispatch(
                                        state.with(|state| state.lifetime_guard.clone()),
                                        move || job.execute(),
                                        move |outcome| {
                                            busy.try_set(false);
                                            let result = state.with(|s| {
                                                s.end_operation();
                                                match outcome {
                                                    JobOutcome::Done(Ok(package)) => Ok(format!(
                                                        "{} {}",
                                                        s.t("history.export_succeeded"),
                                                        package.display()
                                                    )),
                                                    JobOutcome::Done(Err(error)) => {
                                                        tracing::warn!(%error, "export history version failed");
                                                        Err(s.t("history.export_failed"))
                                                    }
                                                    JobOutcome::WorkerFailed => {
                                                        tracing::warn!(
                                                            "the export worker stopped without a package"
                                                        );
                                                        Err(s.t("history.export_failed"))
                                                    }
                                                }
                                            });
                                            match result {
                                                Ok(message) => feedback.success(message),
                                                Err(message) => feedback.error(message),
                                            }
                                        },
                                    );
                                });
                            },
                        )
                        .disabled(move || busy.get()),
                    ),
                );

            card_panel(
                move || preferences.text("history.export_version_package")
                    .replace("{version}", &target.display_number.to_string()),
                Some(move || preferences.text("history.export_desc")),
                body,
            )
            .into_element()
        }))
}
