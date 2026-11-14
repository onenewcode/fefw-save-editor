//! History version comparison view between two snapshots.

use nsh_core::prelude::*;

use fefw_core::infra::history::version::FileDiffStatus;

use crate::state::AppState;
use crate::state::history::HistorySubMode;
use crate::theme::colors;
use crate::ui::{BadgeVariant, ButtonSize, ButtonVariant, card_panel, ui_badge, ui_button};

pub fn history_compare_pane(
    state: Stored<AppState>,
    sub_mode: Signal<HistorySubMode>,
) -> impl IntoElement {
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
                            text("Version Comparison")
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text("Comparing file manifests and SHA-256 digests across versions.")
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(ui_button(
                    "← Back to Versions",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        sub_mode.set(HistorySubMode::List);
                    },
                )),
        )
        .child(dynamic(move || {
            let (comparison, error_msg) = state.with(|s| {
                if let (Some(repo), Some(right_id)) =
                    (&s.history_repo, s.history_view.compare_version_id)
                {
                    let versions = repo.list_versions(false).unwrap_or_default();
                    if versions.len() < 2 {
                        return (
                            None,
                            Some("Need at least two committed versions to compare.".to_string()),
                        );
                    }
                    // Compare right_id against previous version or first version
                    let left_id = versions
                        .iter()
                        .find(|v| v.version_id != right_id)
                        .map(|v| v.version_id)
                        .unwrap_or(versions[0].version_id);

                    match repo.compare_versions(left_id, right_id) {
                        Ok(comp) => (Some(comp), None),
                        Err(e) => (None, Some(format!("Failed to compare versions: {e}"))),
                    }
                } else {
                    (
                        None,
                        Some("No versions selected for comparison.".to_string()),
                    )
                }
            });

            if let Some(err) = error_msg {
                return card_panel(
                    "Comparison Unavailable",
                    Some("Notice"),
                    view()
                        .p(px(8.0))
                        .child(text(err).text_sm().text_color(colors::TEXT_MUTED)),
                )
                .into_element();
            }

            let comp = comparison.unwrap();
            let left_num = comp.left_version.display_number;
            let right_num = comp.right_version.display_number;

            let mut col = view().flex_col().gap(px(10.0));

            col = col.child(
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(ui_badge(
                        format!("Left: #{left_num}"),
                        BadgeVariant::Default,
                    ))
                    .child(text("vs").text_xs().text_color(colors::TEXT_MUTED))
                    .child(ui_badge(
                        format!("Right: #{right_num}"),
                        BadgeVariant::Accent,
                    )),
            );

            for entry in comp.entries {
                let path = entry.display_path.clone();
                let status_badge = match entry.status {
                    FileDiffStatus::Added => ui_badge("ADDED", BadgeVariant::Success),
                    FileDiffStatus::Modified => ui_badge("MODIFIED", BadgeVariant::Warning),
                    FileDiffStatus::Removed => ui_badge("REMOVED", BadgeVariant::Danger),
                    FileDiffStatus::Unchanged => ui_badge("UNCHANGED", BadgeVariant::Default),
                    FileDiffStatus::Excluded => ui_badge("EXCLUDED", BadgeVariant::Default),
                };

                let card = view()
                    .p(px(10.0))
                    .rounded_md()
                    .bg(colors::BG_CARD)
                    .border(px(1.0))
                    .border_color(colors::BORDER_DEFAULT)
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(status_badge)
                                    .child(
                                        text(path)
                                            .text_sm()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(colors::TEXT_PRIMARY),
                                    ),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        text(format!(
                                            "Left: {} bytes",
                                            entry
                                                .left_len
                                                .map(|l| l.to_string())
                                                .unwrap_or_else(|| "-".to_string())
                                        ))
                                        .text_xs()
                                        .text_color(colors::TEXT_MUTED),
                                    )
                                    .child(text("→").text_xs().text_color(colors::TEXT_MUTED))
                                    .child(
                                        text(format!(
                                            "Right: {} bytes",
                                            entry
                                                .right_len
                                                .map(|l| l.to_string())
                                                .unwrap_or_else(|| "-".to_string())
                                        ))
                                        .text_xs()
                                        .text_color(colors::TEXT_MUTED),
                                    ),
                            ),
                    );

                col = col.child(card);
            }

            col.into_element()
        }))
}
