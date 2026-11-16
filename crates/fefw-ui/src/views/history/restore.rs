//! History version restore preview and execution view.

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::state::history::HistorySubMode;
use crate::state::operations::WorkspaceCoordinator;
use crate::theme::colors;
use crate::ui::{BadgeVariant, ButtonSize, ButtonVariant, card_panel, ui_badge, ui_button};

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn history_restore_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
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
                            text(state.with(|s| s.t("history.restore_title")))
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(state.with(|s| s.t("history.restore_desc")))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(ui_button(
                            state.with(|s| s.t("action.cancel")),
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || {
                                sub_mode.set(HistorySubMode::List);
                            },
                        )),
                ),
        )
        // Warning Banner
        .child(
            view()
                .flex_row()
                .items_center()
                .p(px(12.0))
                .rounded_md()
                .bg(colors::BG_CARD_SUBTLE)
                .border(px(1.0))
                .border_color(colors::BORDER_DEFAULT)
                .child(
                    text(format!(
                        "⚠ {}",
                        state.with(|s| s.t("history.restore_warning"))
                    ))
                    .text_xs()
                    .text_color(colors::STATUS_WARNING),
                ),
        )
        // Manifest Entries & Restore Action
        .child(dynamic(move || {
            let (target_id, version_num, manifest_entries) = state.with(|s| {
                if let (Some(repo), Some(vid)) =
                    (&s.history_repo, s.history_view.selected_version_id)
                    && let Ok(Some(v)) = repo.get_version(vid)
                {
                    let entries = repo
                        .get_manifest_entries(&v.manifest_hash)
                        .unwrap_or_default();
                    return (Some(vid), v.display_number, entries);
                }
                (None, 0, Vec::new())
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

            let mut col = view().flex_col().gap(px(12.0));

            col = col.child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        text(format!(
                            "{} #{version_num} ({})",
                            state.with(|s| s.t("history.restore")),
                            state.with(|s| {
                                s.t("history.file_count")
                                    .replace("{count}", &manifest_entries.len().to_string())
                            })
                        ))
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_PRIMARY),
                    )
                    .child(ui_button(
                        format!(
                            "{} #{version_num}",
                            state.with(|s| s.t("history.confirm_restore"))
                        ),
                        ButtonVariant::Danger,
                        ButtonSize::Sm,
                        move || {
                            let message = state.with(|s| {
                                match WorkspaceCoordinator::restore_version(s, vid) {
                                    Ok(v_rec) => {
                                        let message = s.t("history.restore_succeeded").replace(
                                            "{version}",
                                            &v_rec.display_number.to_string(),
                                        );
                                        s.status_message = Some((message, false));
                                    }
                                    Err(error) => {
                                        tracing::warn!(%error, "version restore failed");
                                        let message =
                                            if error.to_string().contains("unsettled field inputs")
                                            {
                                                s.t("history.restore_blocked_dirty")
                                            } else {
                                                s.t("history.restore_failed")
                                            };
                                        s.status_message = Some((message, true));
                                    }
                                }
                                s.status_message.clone()
                            });
                            status_text.set(message);
                            sub_mode.set(HistorySubMode::List);
                        },
                    )),
            );

            for m in manifest_entries {
                let path = m.path_key.display_path();
                let size = m.byte_len;
                let sha_hex = to_hex(&m.content_sha256);
                let sha_preview = if sha_hex.len() >= 16 {
                    format!("{}…", &sha_hex[..16])
                } else {
                    sha_hex
                };

                let card = view()
                    .p(px(8.0))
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
                                    .gap(px(8.0))
                                    .child(ui_badge(
                                        state.with(|s| s.t("history.target")),
                                        BadgeVariant::Default,
                                    ))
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
                                    .gap(px(12.0))
                                    .child(
                                        text(
                                            state
                                                .with(|s| s.t("history.byte_count"))
                                                .replace("{size}", &size.to_string()),
                                        )
                                        .text_xs()
                                        .text_color(colors::TEXT_MUTED),
                                    )
                                    .child(
                                        text(format!("SHA: {sha_preview}"))
                                            .text_xs()
                                            .font_family("monospace")
                                            .text_color(colors::TEXT_MUTED),
                                    ),
                            ),
                    );

                col = col.child(card);
            }

            col.into_element()
        }))
}
