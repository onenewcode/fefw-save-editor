//! History comparison pane: file-level diff of two committed versions.
//!
//! The comparison is byte-level: each file is reported as added, modified,
//! removed, unchanged or excluded with its length and SHA-256 digests. It never
//! fabricates semantic character-level differences.

use nsh_core::prelude::*;

use crate::application::history::{FileDiffStatus, VersionComparison, VersionId};

use crate::state::history::HistorySubMode;
use crate::state::{AppState, PreferencesStore};
use crate::theme::{colors, layout};
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, SelectItem, card_panel, icon_chevron_right,
    ui_action_error_message, ui_badge, ui_button, ui_virtual_list, workspace_slot_select,
};

use super::list::{full_hex, source_locale_key};

/// A compare executed against the working tree is a different operation from a
/// historical VersionId-to-VersionId compare and must never reuse its result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HistoryCompareMode {
    Historical,
    WorkingTree,
}

/// Locale key for one file's byte-level difference status.
#[must_use]
pub fn status_locale_key(status: FileDiffStatus) -> &'static str {
    match status {
        FileDiffStatus::Added => "history.added",
        FileDiffStatus::Modified => "history.modified",
        FileDiffStatus::Removed => "history.removed",
        FileDiffStatus::Unchanged => "history.unchanged",
        FileDiffStatus::Excluded => "history.excluded",
    }
}

/// Badge tone for one file's byte-level difference status.
#[must_use]
pub fn status_badge_variant(status: FileDiffStatus) -> BadgeVariant {
    match status {
        FileDiffStatus::Added => BadgeVariant::Success,
        FileDiffStatus::Modified => BadgeVariant::Accent,
        FileDiffStatus::Removed => BadgeVariant::Danger,
        FileDiffStatus::Unchanged => BadgeVariant::Default,
        FileDiffStatus::Excluded => BadgeVariant::Info,
    }
}

/// Counts files per status so the pane can summarize without hiding any row.
#[must_use]
pub fn comparison_counts(comparison: &VersionComparison) -> (usize, usize, usize, usize, usize) {
    let mut added = 0;
    let mut modified = 0;
    let mut removed = 0;
    let mut unchanged = 0;
    let mut excluded = 0;
    for entry in &comparison.entries {
        match entry.status {
            FileDiffStatus::Added => added += 1,
            FileDiffStatus::Modified => modified += 1,
            FileDiffStatus::Removed => removed += 1,
            FileDiffStatus::Unchanged => unchanged += 1,
            FileDiffStatus::Excluded => excluded += 1,
        }
    }
    (added, modified, removed, unchanged, excluded)
}

/// Loads the comparison for the two selected versions, if both exist.
pub fn load_comparison(
    state: &AppState,
    left: Option<VersionId>,
    right: Option<VersionId>,
) -> Result<VersionComparison, String> {
    let (Some(left), Some(right)) = (left, right) else {
        return Err(state.t("history.compare_no_selection"));
    };
    let history = state
        .history_repo
        .as_ref()
        .ok_or_else(|| state.t("history.compare_unavailable"))?;
    history.compare_versions(left, right).map_err(|error| {
        tracing::warn!(%error, "compare history versions failed");
        state.t("history.compare_failed")
    })
}

/// One side of the comparison: a labeled list of committed versions to pick from.
fn version_selector(
    state: Stored<AppState>,
    revision: Signal<u64>,
    left: bool,
    selected: Option<VersionId>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);

    view()
        .flex_col()
        .gap_1()
        .child(
            text(move || {
                preferences.text(if left {
                    "history.left"
                } else {
                    "history.right"
                })
            })
            .text_xs()
            .text_color(colors::TEXT_SECONDARY),
        )
        .flex_1()
        .min_w(px(0.0))
        .child(workspace_slot_select(
            move || {
                let _ = preferences.language.get();
                Some(
                    state
                        .with(|app| {
                            app.t(if left {
                                "history.left"
                            } else {
                                "history.right"
                            })
                        })
                        .into(),
                )
            },
            move || {
                let _ = preferences.language.get();
                state.with(|app| {
                    app.history_view
                        .versions
                        .iter()
                        .map(|version| {
                            SelectItem::new(
                                version.version_id.0.to_string(),
                                format!(
                                    "#{} · {}",
                                    version.display_number,
                                    app.t(source_locale_key(version.source_kind))
                                ),
                            )
                        })
                        .collect()
                })
            },
            move || selected.map(|version| version.0.to_string().into()),
            text(move || {
                let _ = preferences.language.get();
                state.with(|app| {
                    app.history_view
                        .versions
                        .iter()
                        .find(|version| Some(version.version_id) == selected)
                        .map(|version| {
                            format!(
                                "#{} · {}",
                                version.display_number,
                                app.t(source_locale_key(version.source_kind))
                            )
                        })
                        .unwrap_or_else(|| app.t("history.select_version"))
                })
            })
            .text_sm(),
            || false,
            move |value| {
                let Some(version_id) = value
                    .as_ref()
                    .and_then(|value| value.parse::<u64>().ok())
                    .map(VersionId)
                else {
                    return;
                };
                state.with(|app| {
                    if left {
                        app.history_view.compare_version_id = Some(version_id);
                    } else {
                        app.history_view.selected_version_id = Some(version_id);
                    }
                });
                revision.update(|value| *value = value.wrapping_add(1));
            },
        ))
}

pub fn history_compare_pane(
    state: Stored<AppState>,
    sub_mode: Signal<HistorySubMode>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let revision = signal(0u64);

    view()
        .flex_1()
        .min_h(px(0.0))
        .flex_col()
        .gap_4()
        .child(
            view()
                .flex_none()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex_col()
                        .gap_1()
                        .child(
                            text(move || preferences.text("history.compare_title"))
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(move || preferences.text("history.compare_desc"))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        )
                        .child(
                            text(move || preferences.text("history.compare_historical_notice"))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(ui_button(
                    move || preferences.text("history.back_to_versions"),
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        sub_mode.set(HistorySubMode::List);
                    },
                )),
        )
        .child(dynamic(move || {
            let _ = revision.get();
            let (version_count, left, right) = state.with(|s| {
                (
                    s.history_view.versions.len(),
                    s.history_view.compare_version_id,
                    s.history_view.selected_version_id,
                )
            });

            if version_count < 2 {
                return card_panel(
                    state.with(|s| s.t("history.compare_unavailable")),
                    Some(state.with(|s| s.t("history.compare_need_two"))),
                    view().flex_col().gap_2().p_2(),
                )
                .into_element();
            }

            let selectors = view()
                .flex_row()
                .gap_3()
                .child(version_selector(state, revision, true, left))
                .child(version_selector(state, revision, false, right));

            let comparison = state.with(|s| load_comparison(s, left, right));

            let body = match comparison {
                Err(message) => view()
                    .flex_col()
                    .gap_2()
                    .p_2()
                    .child(ui_action_error_message(
                        move || preferences.text("history.compare_unavailable"),
                        message,
                    ))
                    .child(selectors),
                Ok(comparison) => {
                    let (added, modified, removed, unchanged, excluded) =
                        comparison_counts(&comparison);
                    let summary = move || {
                        [
                            ("history.added", added),
                            ("history.modified", modified),
                            ("history.removed", removed),
                            ("history.unchanged", unchanged),
                            ("history.excluded", excluded),
                        ]
                        .iter()
                        .map(|(key, count)| format!("{} {}", preferences.text(key), count))
                        .collect::<Vec<_>>()
                        .join(" · ")
                    };
                    let entries = std::rc::Rc::new(comparison.entries);
                    let row_entries = std::rc::Rc::clone(&entries);
                    let count = entries.len();
                    let rows = ui_virtual_list(count, move |position| {
                        let row_entries = std::rc::Rc::clone(&row_entries);
                        dynamic(move || {
                            preferences.language.get();
                            let left_label = preferences.text("history.left");
                            let right_label = preferences.text("history.right");
                            let Some(entry) = row_entries.get(position.index()) else {
                                return view().into_element();
                            };
                            let status_label = state.with(|s| s.t(status_locale_key(entry.status)));
                            let variant = status_badge_variant(entry.status);
                            let left_len = entry
                                .left_len
                                .map_or_else(|| "—".to_string(), |len| len.to_string());
                            let right_len = entry
                                .right_len
                                .map_or_else(|| "—".to_string(), |len| len.to_string());
                            let left_hash = entry.left_sha256.map_or_else(
                                || "—".to_string(),
                                |hash| full_hex(&hash)[..16].to_string(),
                            );
                            let right_hash = entry.right_sha256.map_or_else(
                                || "—".to_string(),
                                |hash| full_hex(&hash)[..16].to_string(),
                            );
                            view()
                                .flex_col()
                                .gap_1()
                                .p_2()
                                .border_b_1()
                                .border_color(colors::BORDER_SUBTLE)
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            text(entry.display_path.clone())
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .truncate()
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(colors::TEXT_PRIMARY),
                                        )
                                        .child(ui_badge(status_label, variant)),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .items_center()
                                        .gap_2()
                                        .text_color(colors::TEXT_MUTED)
                                        .child(
                                            text(format!("{left_label}: {left_len} · {left_hash}"))
                                                .text_xs()
                                                .font_family("monospace"),
                                        )
                                        .child(icon_chevron_right(14.0))
                                        .child(
                                            text(format!(
                                                "{right_label}: {right_len} · {right_hash}"
                                            ))
                                            .text_xs()
                                            .font_family("monospace"),
                                        ),
                                )
                                .into_element()
                        })
                    })
                    .keys(move || {
                        entries
                            .iter()
                            .map(|entry| entry.path_key.as_str().to_owned())
                            .collect::<Vec<_>>()
                    })
                    .estimated_item_size(px(layout::DIFF_ROW_HEIGHT))
                    .test_id("history-comparison-rows");
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .flex_col()
                        .gap_3()
                        .p_2()
                        .child(selectors)
                        .child(text(summary).text_xs().text_color(colors::TEXT_SECONDARY))
                        .child(rows)
                }
            };

            body.into_element()
        }))
}
