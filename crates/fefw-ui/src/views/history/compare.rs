//! History comparison pane: file-level diff of two committed versions.
//!
//! The comparison is byte-level: each file is reported as added, modified,
//! removed, unchanged or excluded with its length and SHA-256 digests. It never
//! fabricates semantic character-level differences.

use nsh_core::prelude::*;

use crate::application::history::{FileDiffStatus, VersionComparison, VersionId};

use crate::state::AppState;
use crate::state::history::HistorySubMode;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, card_panel, ui_badge, ui_button, ui_selectable_row,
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
    history
        .compare_versions(left, right)
        .map_err(|error| format!("{}: {error}", state.t("history.compare_failed")))
}

/// One side of the comparison: a labeled list of committed versions to pick from.
fn version_selector(
    state: Stored<AppState>,
    revision: Signal<u64>,
    left: bool,
    selected: Option<VersionId>,
) -> impl IntoElement {
    let versions = state.with(|s| s.history_view.versions.clone());
    let side_label = state.with(|s| {
        if left {
            s.t("history.left")
        } else {
            s.t("history.right")
        }
    });

    view()
        .flex_col()
        .gap(px(4.0))
        .child(
            text(side_label)
                .text_xs()
                .text_color(colors::TEXT_SECONDARY),
        )
        .child(
            view()
                .flex_col()
                .gap(px(4.0))
                .children(versions.into_iter().map(move |version| {
                    let version_id = version.version_id;
                    let is_selected = selected == Some(version_id);
                    let label = state.with(|s| {
                        format!(
                            "{} #{} · {}",
                            s.t("history.version_label"),
                            version.display_number,
                            s.t(source_locale_key(version.source_kind))
                        )
                    });
                    let accessible = label.clone();
                    ui_selectable_row(
                        move || is_selected,
                        SharedString::from(accessible),
                        move || {
                            state.with(|s| {
                                if left {
                                    s.history_view.compare_version_id = Some(version_id);
                                } else {
                                    s.history_view.selected_version_id = Some(version_id);
                                }
                            });
                            revision.update(|value| *value = value.wrapping_add(1));
                        },
                        view().child(text(label).text_xs().text_color(colors::TEXT_PRIMARY)),
                    )
                })),
        )
}

pub fn history_compare_pane(
    state: Stored<AppState>,
    sub_mode: Signal<HistorySubMode>,
) -> impl IntoElement {
    let revision = signal(0u64);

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
                            text(state.with(|s| s.t("history.compare_title")))
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(state.with(|s| s.t("history.compare_desc")))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        )
                        .child(
                            text(state.with(|s| s.t("history.compare_historical_notice")))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(ui_button(
                    state.with(|s| s.t("history.back_to_versions")),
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
                    view().flex_col().gap(px(8.0)).p(px(8.0)),
                )
                .into_element();
            }

            let selectors = view()
                .flex_row()
                .gap(px(10.0))
                .child(version_selector(state, revision, true, left))
                .child(version_selector(state, revision, false, right));

            let comparison = state.with(|s| load_comparison(s, left, right));

            let body = match comparison {
                Err(message) => view()
                    .flex_col()
                    .gap(px(8.0))
                    .p(px(8.0))
                    .child(text(message).text_xs().text_color(colors::TEXT_MUTED))
                    .child(selectors),
                Ok(comparison) => {
                    let (added, modified, removed, unchanged, excluded) =
                        comparison_counts(&comparison);
                    let summary = state.with(|s| {
                        [
                            ("history.added", added),
                            ("history.modified", modified),
                            ("history.removed", removed),
                            ("history.unchanged", unchanged),
                            ("history.excluded", excluded),
                        ]
                        .iter()
                        .map(|(key, count)| format!("{} {}", s.t(key), count))
                        .collect::<Vec<_>>()
                        .join(" · ")
                    });
                    let left_label = state.with(|s| s.t("history.left"));
                    let right_label = state.with(|s| s.t("history.right"));
                    let mut rows = view().flex_col().gap(px(6.0));
                    for entry in &comparison.entries {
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
                        rows = rows.child(
                            view()
                                .flex_col()
                                .gap(px(2.0))
                                .p(px(8.0))
                                .rounded_md()
                                .bg(colors::BG_CARD_SUBTLE)
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            text(entry.display_path.clone())
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(colors::TEXT_PRIMARY),
                                        )
                                        .child(ui_badge(status_label, variant)),
                                )
                                .child(
                                    text(format!(
                                        "{left_label}: {left_len} · {left_hash}  →  \
                                         {right_label}: {right_len} · {right_hash}"
                                    ))
                                    .text_xs()
                                    .text_color(colors::TEXT_MUTED),
                                ),
                        );
                    }
                    view()
                        .flex_col()
                        .gap(px(10.0))
                        .p(px(8.0))
                        .child(selectors)
                        .child(text(summary).text_xs().text_color(colors::TEXT_SECONDARY))
                        .child(rows)
                }
            };

            card_panel(
                state.with(|s| s.t("history.compare_title")),
                Some(state.with(|s| s.t("history.compare_desc"))),
                body,
            )
            .into_element()
        }))
}
