//! History version list model and production pane.
//!
//! The pane reads the live `HistoryStore` for the open workspace, lists the
//! committed versions with their provenance, and drives compare, restore, export
//! and delete. Initial baselines and the current version stay protected from
//! deletion; every destructive action is confirmed with a stable version id.

use nsh_core::prelude::*;

use crate::application::history::{VersionId, VersionRecord, VersionSourceKind};

use crate::state::history::HistorySubMode;
use crate::state::operations::WorkspaceCoordinator;
use crate::state::{AppState, JobOutcome, WorkspaceOperation, dispatch};
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, card_panel,
    confirm_dialog, search_input_box_with_change, ui_badge, ui_button, ui_selectable_row,
};

use super::history_delete::HistoryDeleteConfirmation;

/// Identity of a history list request, independent of display number or list position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HistoryListRequest {
    pub workspace_id: u64,
    pub generation: u64,
}

/// Cached list input accepted only from a facade response with the same identity.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct HistoryListSnapshot {
    pub request: Option<HistoryListRequest>,
    pub versions: Vec<VersionRecord>,
}

/// Replaces the visible list only when the callback still belongs to this request.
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

/// Deletion scope shown to the user before confirmation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HistoryDeleteTarget {
    pub version_id: VersionId,
    pub display_number: u32,
}

/// Owning generation captured with an asynchronous history list callback.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HistoryCallbackBinding {
    pub workspace_id: u64,
    pub generation: u64,
}

/// Drops stale callbacks from a previously opened workspace or refreshed catalog.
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

/// Builds a delete target from a concrete version identity, never a row index.
#[must_use]
pub fn delete_target(version: &VersionRecord) -> HistoryDeleteTarget {
    HistoryDeleteTarget {
        version_id: version.version_id,
        display_number: version.display_number,
    }
}

/// Confirms a delete only while its stable id and display number still match.
#[must_use]
pub fn delete_target_matches(target: &HistoryDeleteTarget, version: &VersionRecord) -> bool {
    target.version_id == version.version_id && target.display_number == version.display_number
}

/// Initial baseline and current version stay protected from history deletion.
#[must_use]
pub fn version_delete_protected(version: &VersionRecord, is_current: bool) -> bool {
    is_current || version.source_kind == VersionSourceKind::InitialBaseline
}

/// Chooses the pair of historical VersionIds for a compare request.
#[must_use]
pub fn historical_compare_pair(
    versions: &[VersionRecord],
    selected: VersionId,
) -> Option<(VersionId, VersionId)> {
    if versions.len() < 2 || !versions.iter().any(|v| v.version_id == selected) {
        return None;
    }
    let left = versions
        .iter()
        .find(|version| version.version_id != selected)?;
    Some((left.version_id, selected))
}

/// Locale key for a version's provenance.
#[must_use]
pub fn source_locale_key(source: VersionSourceKind) -> &'static str {
    match source {
        VersionSourceKind::InitialBaseline => "history.source_initial_baseline",
        VersionSourceKind::Save => "history.source_save",
        VersionSourceKind::Restore => "history.source_restore",
    }
}

/// True when a version's number or provenance matches the user's query.
#[must_use]
pub fn version_matches_query(version: &VersionRecord, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    let number = version.display_number.to_string();
    let source = version.source_kind.as_str().to_lowercase();
    number.contains(&query) || format!("#{number}").contains(&query) || source.contains(&query)
}

/// The current version of the workspace is the newest recorded one.
#[must_use]
pub fn current_version_id(versions: &[VersionRecord]) -> Option<VersionId> {
    versions
        .iter()
        .max_by_key(|version| version.display_number)
        .map(|version| version.version_id)
}

/// Formats a committed version timestamp as an explicit UTC instant.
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

/// Converts days since the Unix epoch to a civil date (proleptic Gregorian, UTC).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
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
    let year = if month <= 2 { year + 1 } else { year };
    (year, month as u32, day as u32)
}

/// First eight bytes of a SHA-256 digest as copyable hex.
#[must_use]
pub fn short_hex(hash: &[u8; 32]) -> String {
    hash.iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Full 32-byte SHA-256 digest as copyable hex.
#[must_use]
pub fn full_hex(hash: &[u8; 32]) -> String {
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn history_list_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    sub_mode: Signal<HistorySubMode>,
    search_text: Signal<String>,
    sort_desc: Signal<bool>,
) -> impl IntoElement {
    let refresh = signal(0u64);
    let list_rev = signal(0u64);
    let load_failed = signal(false);
    let delete_open = signal(false);
    let delete_confirmation = signal(None::<HistoryDeleteConfirmation>);
    // The confirmation dialog owns the callback, so the poll task is started under the
    // pane's owner: closing the dialog must not cancel the task that installs the result.
    let list_owner = Owner::current();

    effect(move || {
        // Re-list whenever the pane is (re)entered or a delete/save asked for a refresh.
        let _ = sub_mode.get();
        let _ = refresh.get();
        let listed = state.with(|s| {
            s.history_repo
                .as_ref()
                .map(|history| history.list_versions())
        });
        let failed = match listed {
            Some(Ok(versions)) => {
                state.with(|s| {
                    s.history_view.versions = versions;
                    s.history_view.catalog_revision =
                        s.history_view.catalog_revision.wrapping_add(1);
                });
                false
            }
            Some(Err(error)) => {
                state.with(|s| {
                    s.history_view.versions.clear();
                    let message = format!("{}: {error}", s.t("history.load_error"));
                    s.status_message = Some((message, true));
                });
                true
            }
            None => {
                state.with(|s| s.history_view.versions.clear());
                false
            }
        };
        load_failed.set(failed);
        list_rev.update(|value| *value = value.wrapping_add(1));
    });

    let retry = move || refresh.update(|value| *value = value.wrapping_add(1));
    let bump = move || list_rev.update(|value| *value = value.wrapping_add(1));

    view()
        .flex_col()
        .gap(px(16.0))
        .child(
            view().flex_row().items_center().justify_between().child(
                view()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        text(state.with(|s| s.t("history.title")))
                            .text_xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(colors::TEXT_HEADING),
                    )
                    .child(
                        text(state.with(|s| s.t("history.desc")))
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                    ),
            ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .child(view().flex_1().child(search_input_box_with_change(
                    state.with(|s| s.t("history.filter_placeholder")),
                    search_text,
                    move |_| bump(),
                )))
                .child(ui_button(
                    move || {
                        if sort_desc.get() {
                            state.with(|s| s.t("history.sort_newest"))
                        } else {
                            state.with(|s| s.t("history.sort_oldest"))
                        }
                    },
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        sort_desc.update(|value| *value = !*value);
                        bump();
                    },
                )),
        )
        .child(dynamic(move || {
            let _ = list_rev.get();
            let sort_newest = sort_desc.get();
            let query = search_text.get();
            let failed = load_failed.get();

            if failed {
                return card_panel(
                    state.with(|s| s.t("history.load_error")),
                    Some(state.with(|s| s.t("history.action_failed"))),
                    view().flex_col().gap(px(8.0)).p(px(8.0)).child(ui_button(
                        state.with(|s| s.t("history.retry")),
                        ButtonVariant::Secondary,
                        ButtonSize::Sm,
                        retry,
                    )),
                )
                .into_element();
            }

            let (mut versions, selected, current) = state.with(|s| {
                (
                    s.history_view.versions.clone(),
                    s.history_view.selected_version_id,
                    current_version_id(&s.history_view.versions),
                )
            });

            if versions.is_empty() {
                return card_panel(
                    state.with(|s| s.t("history.catalog_title")),
                    Some(state.with(|s| s.t("history.catalog_empty_description"))),
                    view().flex_col().gap(px(8.0)).p(px(8.0)).child(
                        text(state.with(|s| s.t("history.catalog_empty")))
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                    ),
                )
                .into_element();
            }

            if !sort_newest {
                versions.reverse();
            }
            let matched: Vec<VersionRecord> = versions
                .into_iter()
                .filter(|version| version_matches_query(version, &query))
                .collect();

            if matched.is_empty() {
                return card_panel(
                    state.with(|s| s.t("history.catalog_title")),
                    Some(state.with(|s| s.t("history.catalog_empty_description"))),
                    view()
                        .flex_col()
                        .gap(px(8.0))
                        .p(px(8.0))
                        .child(
                            text(state.with(|s| s.t("history.filter_no_match")))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        )
                        .child(ui_button(
                            state.with(|s| s.t("history.clear_filter")),
                            ButtonVariant::Ghost,
                            ButtonSize::Sm,
                            move || {
                                search_text.set(String::new());
                                bump();
                            },
                        )),
                )
                .into_element();
            }

            let mut rows = view().flex_col().gap(px(6.0));
            for version in &matched {
                let version_id = version.version_id;
                let display_number = version.display_number;
                let is_current = Some(version_id) == current;
                let is_selected = selected == Some(version_id);
                let is_baseline = version.source_kind == VersionSourceKind::InitialBaseline;
                let source = state.with(|s| s.t(source_locale_key(version.source_kind)));
                let file_count_label = state.with(|s| {
                    s.t("history.file_count")
                        .replace("{count}", &version.files.len().to_string())
                });
                let timestamp = utc_timestamp(version.created_at);
                let manifest = short_hex(&version.manifest_hash);
                let current_badge = state.with(|s| s.t("history.protected_current_version"));
                let baseline_badge = state.with(|s| s.t("history.protected_baseline_version"));
                let version_label = state.with(|s| s.t("history.version_label"));

                rows = rows.child(ui_selectable_row(
                    move || is_selected,
                    SharedString::from(format!("{version_label} #{display_number} · {source}")),
                    move || {
                        state.with(|s| s.history_view.selected_version_id = Some(version_id));
                        bump();
                    },
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    text(format!("#{display_number}"))
                                        .text_sm()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(colors::TEXT_HEADING),
                                )
                                .child(ui_badge(source, BadgeVariant::Default))
                                .child(if is_current {
                                    ui_badge(current_badge, BadgeVariant::Success).into_element()
                                } else if is_baseline {
                                    ui_badge(baseline_badge, BadgeVariant::Info).into_element()
                                } else {
                                    view().into_element()
                                }),
                        )
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(10.0))
                                .child(text(timestamp).text_xs().text_color(colors::TEXT_SECONDARY))
                                .child(
                                    text(file_count_label)
                                        .text_xs()
                                        .text_color(colors::TEXT_MUTED),
                                )
                                .child(
                                    text(format!("{manifest}…"))
                                        .text_xs()
                                        .text_color(colors::TEXT_MUTED),
                                ),
                        ),
                ));
            }

            let (has_selection, can_delete, blocked_reason) = state.with(|s| {
                let selected_version = s.history_view.selected_version_id.and_then(|selected| {
                    s.history_view
                        .versions
                        .iter()
                        .find(|version| version.version_id == selected)
                });
                match selected_version {
                    None => (false, false, None),
                    Some(version) => {
                        let is_current = Some(version.version_id)
                            == current_version_id(&s.history_view.versions);
                        let reason = if is_current {
                            Some(s.t("history.protected_current_version"))
                        } else if version.source_kind == VersionSourceKind::InitialBaseline {
                            Some(s.t("history.protected_baseline_version"))
                        } else {
                            None
                        };
                        (true, !version_delete_protected(version, is_current), reason)
                    }
                }
            });

            let actions = view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(6.0))
                .child(
                    ui_button(
                        state.with(|s| s.t("history.compare")),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || {
                            let pair = state.with(|s| {
                                s.history_view.selected_version_id.and_then(|selected| {
                                    historical_compare_pair(&s.history_view.versions, selected)
                                })
                            });
                            if let Some((left, right)) = pair {
                                state.with(|s| {
                                    s.history_view.compare_version_id = Some(left);
                                    s.history_view.selected_version_id = Some(right);
                                });
                                sub_mode.set(HistorySubMode::Compare);
                            }
                        },
                    )
                    .disabled(move || !has_selection),
                )
                .child(
                    ui_button(
                        state.with(|s| s.t("history.restore")),
                        ButtonVariant::Secondary,
                        ButtonSize::Sm,
                        move || sub_mode.set(HistorySubMode::RestorePreview),
                    )
                    .disabled(move || !has_selection),
                )
                .child(
                    ui_button(
                        state.with(|s| s.t("history.export")),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || sub_mode.set(HistorySubMode::Export),
                    )
                    .disabled(move || !has_selection),
                )
                .child(
                    ui_button(
                        state.with(|s| s.t("history.delete")),
                        ButtonVariant::DangerGhost,
                        ButtonSize::Sm,
                        move || {
                            let target = state.with(|s| {
                                s.history_view.selected_version_id.and_then(|selected| {
                                    s.history_view
                                        .versions
                                        .iter()
                                        .find(|version| version.version_id == selected)
                                        .map(|version| {
                                            HistoryDeleteConfirmation::new(
                                                version,
                                                Some(version.version_id)
                                                    == current_version_id(&s.history_view.versions),
                                            )
                                        })
                                })
                            });
                            delete_confirmation.set(target);
                            delete_open.set(target.is_some());
                        },
                    )
                    .disabled(move || !can_delete),
                );

            let mut body = view().flex_col().gap(px(10.0)).p(px(8.0)).child(rows);
            if let Some(reason) = blocked_reason {
                body = body.child(text(reason).text_xs().text_color(colors::TEXT_MUTED));
            }
            if state.with(|s| s.history_view.versions.len()) < 2 {
                body = body.child(
                    text(state.with(|s| s.t("history.compare_need_two")))
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                );
            }
            body = body.child(actions);

            view()
                .flex_col()
                .gap(px(8.0))
                .child(card_panel(
                    state.with(|s| s.t("history.catalog_title")),
                    Some(state.with(|s| s.t("history.catalog_subtitle"))),
                    body,
                ))
                .child(confirm_dialog(
                    delete_open,
                    move || {
                        let number = delete_confirmation
                            .get()
                            .map_or(0, |confirmation| confirmation.target.display_number);
                        ConfirmDialogProps {
                            title: state.with(|s| s.t("history.delete_confirm")),
                            message: state
                                .with(|s| s.t("history.delete_dialog_desc"))
                                .replace("{version}", &number.to_string()),
                            variant: DialogVariant::Danger,
                            badge_text: state.with(|s| s.t("dialog.warning")),
                            confirm_text: state.with(|s| s.t("history.delete")),
                            cancel_text: state.with(|s| s.t("action.cancel")),
                        }
                    },
                    move || {
                        let Some(confirmation) = delete_confirmation.get_untracked() else {
                            return;
                        };
                        let version_id = confirmation.target.version_id;
                        let display_number = confirmation.target.display_number;
                        let prepared = state.with(|s| {
                            let fresh = s
                                .history_view
                                .versions
                                .iter()
                                .find(|version| version.version_id == version_id)
                                .cloned();
                            let Some(version) = fresh else {
                                return Err(s.t("history.delete_stale"));
                            };
                            let is_current = Some(version.version_id)
                                == current_version_id(&s.history_view.versions);
                            if !confirmation.is_valid_for(&version, is_current) {
                                return Err(if is_current {
                                    s.t("history.protected_current_version")
                                } else {
                                    s.t("history.protected_baseline_version")
                                });
                            }
                            WorkspaceCoordinator::prepare_history_delete(s, vec![version_id])
                                .map_err(|error| {
                                    format!("{}: {error}", s.t("history.action_failed"))
                                })
                        });
                        let job = match prepared {
                            Ok(job) => job,
                            Err(message) => {
                                state.with(|s| s.status_message = Some((message.clone(), true)));
                                status_text.set(Some((message, true)));
                                return;
                            }
                        };
                        // Deletion rewrites the redb tables and collects unreferenced objects,
                        // so it claims the workspace for the whole worker leg: a save or restore
                        // staging new objects must never overlap the collection.
                        if let Err(message) =
                            state.with(|s| s.begin_operation(WorkspaceOperation::Delete))
                        {
                            status_text.set(Some((message, true)));
                            return;
                        }
                        list_owner.run(|| {
                            dispatch(
                                move || job.execute(),
                                move |outcome| {
                                    let (message, failed, deleted) = state.with(|s| {
                                        s.end_operation();
                                        match outcome {
                                            JobOutcome::Done(Ok(_)) => {
                                                let message = s.t("history.deleted").replace(
                                                    "{version}",
                                                    &display_number.to_string(),
                                                );
                                                s.status_message = Some((message.clone(), false));
                                                s.history_view.selected_version_id = None;
                                                (message, false, true)
                                            }
                                            JobOutcome::Done(Err(error)) => (
                                                format!(
                                                    "{}: {error}",
                                                    s.t("history.action_failed")
                                                ),
                                                true,
                                                false,
                                            ),
                                            JobOutcome::WorkerFailed => {
                                                tracing::warn!(
                                                    "the delete worker stopped without a result"
                                                );
                                                (s.t("history.action_failed"), true, false)
                                            }
                                        }
                                    });
                                    status_text.set(Some((message, failed)));
                                    if deleted {
                                        refresh.update(|value| *value = value.wrapping_add(1));
                                    }
                                },
                            );
                        });
                    },
                    move || delete_open.set(false),
                ))
                .into_element()
        }))
}
