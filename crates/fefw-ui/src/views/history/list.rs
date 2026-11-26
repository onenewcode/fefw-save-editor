//! Virtualized committed-version catalog with stable selection and guarded native deletion.

use nsh_core::prelude::*;

use crate::application::history::{VersionId, VersionRecord, VersionSourceKind};
use crate::state::history::HistorySubMode;
use crate::state::preferences::PreferencesStore;
use crate::state::{
    AppState, FeedbackStore, JobOutcome, WorkspaceOperation, WorkspaceStore, dispatch,
};
use crate::theme::{colors, layout};
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant,
    search_input_box_with_change, ui_alert_dialog, ui_badge, ui_button, ui_selectable_row,
    ui_virtual_list,
};

use super::history_delete::HistoryDeleteConfirmation;

/// Identity of one history query within a workspace.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HistoryListRequest {
    pub workspace_id: u64,
    pub generation: u64,
}

/// Catalog rows accepted only for their originating query.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct HistoryListSnapshot {
    pub request: Option<HistoryListRequest>,
    pub versions: Vec<VersionRecord>,
}

/// Accepts a catalog only while its workspace and query generation remain current.
#[must_use]
pub fn apply_history_list_snapshot(
    expected: &HistoryListRequest,
    snapshot: HistoryListSnapshot,
) -> Option<HistoryListSnapshot> {
    let request = snapshot.request?;
    let binding = HistoryCallbackBinding {
        workspace_id: expected.workspace_id,
        generation: expected.generation,
    };
    accept_history_callback(&binding, &request, &snapshot.versions).then_some(snapshot)
}

/// Immutable identity displayed by a version-deletion confirmation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HistoryDeleteTarget {
    pub version_id: VersionId,
    pub display_number: u32,
}

/// The workspace and generation that own an asynchronous history result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HistoryCallbackBinding {
    pub workspace_id: u64,
    pub generation: u64,
}

/// Rejects results from a replaced workspace or an older catalog query.
#[must_use]
pub fn accept_history_callback(
    expected: &HistoryCallbackBinding,
    result: &HistoryListRequest,
    versions: &[VersionRecord],
) -> bool {
    expected.workspace_id == result.workspace_id
        && expected.generation == result.generation
        && versions
            .iter()
            .all(|version| version.workspace_id.0 == expected.workspace_id)
}

/// Captures a concrete version identity for confirmation.
#[must_use]
pub fn delete_target(version: &VersionRecord) -> HistoryDeleteTarget {
    HistoryDeleteTarget {
        version_id: version.version_id,
        display_number: version.display_number,
    }
}

/// Checks the confirmed identity against the currently available record.
#[must_use]
pub fn delete_target_matches(target: &HistoryDeleteTarget, version: &VersionRecord) -> bool {
    target.version_id == version.version_id && target.display_number == version.display_number
}

/// Initial baseline and current versions cannot be removed.
#[must_use]
pub fn version_delete_protected(version: &VersionRecord, is_current: bool) -> bool {
    is_current || version.source_kind == VersionSourceKind::InitialBaseline
}

/// Selects two distinct catalog versions for comparison.
#[must_use]
pub fn historical_compare_pair(
    versions: &[VersionRecord],
    selected: VersionId,
) -> Option<(VersionId, VersionId)> {
    if versions.len() < 2
        || !versions
            .iter()
            .any(|version| version.version_id == selected)
    {
        return None;
    }
    let left = versions
        .iter()
        .find(|version| version.version_id != selected)?;
    Some((left.version_id, selected))
}

/// Translation key for version provenance.
#[must_use]
pub fn source_locale_key(source: VersionSourceKind) -> &'static str {
    match source {
        VersionSourceKind::InitialBaseline => "history.source_initial_baseline",
        VersionSourceKind::Save => "history.source_save",
        VersionSourceKind::Restore => "history.source_restore",
    }
}

/// Matches the immutable version number or provenance against a query.
#[must_use]
pub fn version_matches_query(version: &VersionRecord, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || version.display_number.to_string().contains(&query)
        || format!("#{}", version.display_number).contains(&query)
        || version.source_kind.as_str().to_lowercase().contains(&query)
}

/// The newest catalog entry identifies the current workspace version.
#[must_use]
pub fn current_version_id(versions: &[VersionRecord]) -> Option<VersionId> {
    versions
        .iter()
        .max_by_key(|version| version.display_number)
        .map(|version| version.version_id)
}

/// Formats a committed timestamp as an explicit UTC instant.
#[must_use]
pub fn utc_timestamp(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let seconds_of_day = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        seconds_of_day / 3_600,
        (seconds_of_day % 3_600) / 60
    )
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    (
        if month <= 2 { year + 1 } else { year },
        month as u32,
        day as u32,
    )
}

/// First eight bytes of a digest for compact display.
#[must_use]
pub fn short_hex(hash: &[u8; 32]) -> String {
    hash.iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Complete digest for copyable technical details.
#[must_use]
pub fn full_hex(hash: &[u8; 32]) -> String {
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Keeps catalog chrome mounted while filtering and virtual cells update independently.
pub fn history_list_pane(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    sub_mode: Signal<HistorySubMode>,
    search_text: Signal<String>,
    sort_desc: Signal<bool>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let refresh = signal(0_u64);
    let versions = signal(Vec::<VersionRecord>::new());
    let selected = signal(state.with(|app| app.history_view.selected_version_id));
    let load_failed = signal(false);
    let delete_open = signal(false);
    let confirmation = signal(None::<HistoryDeleteConfirmation>);
    let owner = use_context::<WorkspaceStore>().map_or_else(Owner::current, WorkspaceStore::owner);
    effect(move || {
        let _ = refresh.get();
        let result = state.with(|app| {
            app.history_repo
                .as_ref()
                .map(|history| history.list_versions())
        });
        match result {
            Some(Ok(next)) => {
                state.with(|app| {
                    app.history_view.versions = next.clone();
                    app.history_view.catalog_revision =
                        app.history_view.catalog_revision.wrapping_add(1);
                });
                versions.set(next);
                load_failed.set(false);
            }
            Some(Err(error)) => {
                tracing::warn!(%error, "load history versions failed");
                versions.set(Vec::new());
                load_failed.set(true);
                feedback.error(preferences.text("history.load_error"));
            }
            None => {
                versions.set(Vec::new());
                load_failed.set(false);
            }
        }
    });
    let matched = computed(move || {
        let query = search_text.get();
        let mut entries = versions.with(|versions| {
            versions
                .iter()
                .filter(|version| version_matches_query(version, &query))
                .cloned()
                .collect::<Vec<_>>()
        });
        entries.sort_by_key(|version| version.display_number);
        if sort_desc.get() {
            entries.reverse();
        }
        entries
    });
    let current = computed(move || versions.with(|versions| current_version_id(versions)));
    let selected_version = computed(move || {
        versions.with(|versions| {
            versions
                .iter()
                .find(|version| Some(version.version_id) == selected.get())
                .cloned()
        })
    });
    let retry = move || refresh.update(|revision| *revision = revision.wrapping_add(1));
    view()
        .flex_1()
        .min_h(px(0.0))
        .flex_col()
        .gap_3()
        .child(
            text(move || preferences.text("history.title"))
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            text(move || preferences.text("history.desc"))
                .text_xs()
                .text_color(colors::TEXT_MUTED),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(search_input_box_with_change(
                            move || preferences.text("history.filter_placeholder"),
                            search_text,
                            |_| {},
                        )),
                )
                .child(ui_button(
                    move || {
                        preferences.text(if sort_desc.get() {
                            "history.sort_newest"
                        } else {
                            "history.sort_oldest"
                        })
                    },
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || sort_desc.update(|value| *value = !*value),
                )),
        )
        .child(when(
            move || load_failed.get(),
            move || {
                ui_button(
                    move || preferences.text("history.retry"),
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    retry,
                )
            },
        ))
        .child(
            ui_virtual_list(
                move || matched.with(Vec::len),
                move |position| {
                    dynamic(move || {
                        let version =
                            matched.with(|versions| versions.get(position.index()).cloned());
                        let Some(version) = version else {
                            return view().into_element();
                        };
                        let _ = preferences.language.get();
                        let source = preferences.text(source_locale_key(version.source_kind));
                        let version_id = version.version_id;
                        let is_current = current.get() == Some(version_id);
                        let is_baseline = version.source_kind == VersionSourceKind::InitialBaseline;
                        ui_selectable_row(
                            move || selected.get() == Some(version_id),
                            format!(
                                "{} #{} · {source}",
                                preferences.text("history.version_label"),
                                version.display_number
                            ),
                            move || {
                                state.with(|app| {
                                    app.history_view.selected_version_id = Some(version_id)
                                });
                                selected.set(Some(version_id));
                            },
                            view()
                                .flex_col()
                                .gap_1()
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            text(format!("#{}", version.display_number))
                                                .text_sm()
                                                .font_family("monospace")
                                                .font_weight(FontWeight::SEMIBOLD),
                                        )
                                        .child(ui_badge(source, BadgeVariant::Default))
                                        .child(if is_current {
                                            ui_badge(
                                                preferences
                                                    .text("history.protected_current_version"),
                                                BadgeVariant::Info,
                                            )
                                            .into_element()
                                        } else if is_baseline {
                                            ui_badge(
                                                preferences
                                                    .text("history.protected_baseline_version"),
                                                BadgeVariant::Info,
                                            )
                                            .into_element()
                                        } else {
                                            view().into_element()
                                        }),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_3()
                                        .child(
                                            text(utc_timestamp(version.created_at))
                                                .text_xs()
                                                .text_color(colors::TEXT_SECONDARY),
                                        )
                                        .child(
                                            text(preferences.text("history.file_count").replace(
                                                "{count}",
                                                &version.files.len().to_string(),
                                            ))
                                            .text_xs()
                                            .text_color(colors::TEXT_MUTED),
                                        )
                                        .child(
                                            text(short_hex(&version.manifest_hash))
                                                .text_xs()
                                                .font_family("monospace")
                                                .text_color(colors::TEXT_MUTED),
                                        ),
                                ),
                        )
                        .into_element()
                    })
                },
            )
            .keys(move || {
                matched.with(|versions| {
                    versions
                        .iter()
                        .map(|version| version.version_id.0.to_string())
                        .collect::<Vec<_>>()
                })
            })
            .estimated_item_size(px(layout::HISTORY_ROW_HEIGHT))
            .test_id("history-versions")
            .empty(
                view()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(
                        text(move || {
                            preferences.text(if versions.with(Vec::is_empty) {
                                "history.catalog_empty"
                            } else {
                                "history.filter_no_match"
                            })
                        })
                        .text_sm()
                        .text_color(colors::TEXT_MUTED),
                    )
                    .child(ui_button(
                        move || preferences.text("history.clear_filter"),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || search_text.set(String::new()),
                    )),
            ),
        )
        .child(
            text(move || {
                selected_version.with(|version| match version {
                    Some(version) if Some(version.version_id) == current.get() => {
                        preferences.text("history.protected_current_version")
                    }
                    Some(version) if version.source_kind == VersionSourceKind::InitialBaseline => {
                        preferences.text("history.protected_baseline_version")
                    }
                    _ => String::new(),
                })
            })
            .text_xs()
            .text_color(colors::TEXT_MUTED),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    ui_button(
                        move || preferences.text("history.compare"),
                        ButtonVariant::Secondary,
                        ButtonSize::Sm,
                        move || {
                            if let Some((left, right)) =
                                selected.get_untracked().and_then(|selected| {
                                    versions.with(|versions| {
                                        historical_compare_pair(versions, selected)
                                    })
                                })
                            {
                                state.with(|app| {
                                    app.history_view.compare_version_id = Some(left);
                                    app.history_view.selected_version_id = Some(right);
                                });
                                sub_mode.set(HistorySubMode::Compare);
                            }
                        },
                    )
                    .disabled(move || {
                        selected_version.get().is_none() || versions.with(Vec::len) < 2
                    }),
                )
                .child(
                    ui_button(
                        move || preferences.text("history.restore"),
                        ButtonVariant::Secondary,
                        ButtonSize::Sm,
                        move || sub_mode.set(HistorySubMode::RestorePreview),
                    )
                    .disabled(move || selected_version.get().is_none()),
                )
                .child(
                    ui_button(
                        move || preferences.text("history.export"),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || sub_mode.set(HistorySubMode::Export),
                    )
                    .disabled(move || selected_version.get().is_none()),
                )
                .child(
                    ui_button(
                        move || preferences.text("history.delete"),
                        ButtonVariant::DangerGhost,
                        ButtonSize::Sm,
                        move || {
                            let target = selected_version.get_untracked().map(|version| {
                                HistoryDeleteConfirmation::new(
                                    &version,
                                    current.get_untracked() == Some(version.version_id),
                                )
                            });
                            confirmation.set(target);
                            delete_open.set(target.is_some());
                        },
                    )
                    .disabled(move || {
                        selected_version.with(|version| {
                            version.as_ref().is_none_or(|version| {
                                version_delete_protected(
                                    version,
                                    current.get() == Some(version.version_id),
                                )
                            })
                        })
                    }),
                ),
        )
        .child(ui_alert_dialog(
            delete_open,
            move || {
                ConfirmDialogProps::localized(
                    preferences.text("history.delete_confirm"),
                    preferences.text("history.delete_dialog_desc").replace(
                        "{version}",
                        &confirmation
                            .get()
                            .map_or(0, |confirmation| confirmation.target.display_number)
                            .to_string(),
                    ),
                    DialogVariant::Danger,
                    preferences.text("history.delete"),
                    |key| preferences.text(key),
                )
            },
            move || {
                let Some(confirmation) = confirmation.get_untracked() else {
                    return;
                };
                let version_id = confirmation.target.version_id;
                let prepared = state.with(|app| {
                    let fresh = app
                        .history_view
                        .versions
                        .iter()
                        .find(|version| version.version_id == version_id);
                    let Some(version) = fresh else {
                        return Err(app.t("history.delete_stale"));
                    };
                    let is_current =
                        Some(version_id) == current_version_id(&app.history_view.versions);
                    if !confirmation.is_valid_for(version, is_current) {
                        return Err(app.t(if is_current {
                            "history.protected_current_version"
                        } else {
                            "history.protected_baseline_version"
                        }));
                    }
                    app.prepare_history_delete(vec![version_id])
                        .map_err(|error| {
                            tracing::warn!(%error, "prepare history delete failed");
                            app.t("history.action_failed")
                        })
                });
                let job = match prepared {
                    Ok(job) => job,
                    Err(message) => {
                        feedback.error(message);
                        return;
                    }
                };
                if let Err(message) =
                    state.with(|app| app.begin_operation(WorkspaceOperation::Delete))
                {
                    feedback.error(message);
                    return;
                }
                owner.run(|| {
                    dispatch(
                        state.with(|state| state.lifetime_guard.clone()),
                        move || job.execute(),
                        move |outcome| {
                            state.with(|app| app.end_operation());
                            match outcome {
                                JobOutcome::Done(Ok(_)) => {
                                    state.with(|app| app.history_view.selected_version_id = None);
                                    selected.try_set(None);
                                    feedback.success(preferences.text("history.deleted").replace(
                                        "{version}",
                                        &confirmation.target.display_number.to_string(),
                                    ));
                                    if let Some(revision) = refresh.try_get() {
                                        refresh.try_set(revision.wrapping_add(1));
                                    }
                                }
                                JobOutcome::Done(Err(error)) => {
                                    tracing::warn!(%error, "delete history version failed");
                                    feedback.error(preferences.text("history.action_failed"));
                                }
                                JobOutcome::WorkerFailed => {
                                    feedback.error(preferences.text("history.action_failed"));
                                }
                            }
                        },
                    )
                });
            },
            || {},
        ))
}
