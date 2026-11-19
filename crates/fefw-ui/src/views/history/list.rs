//! History version list: browse, filter, sort, compare, restore, export, and delete.

use nsh_core::prelude::*;

use fefw_core::infra::history::version::{VersionRecord, VersionSourceKind};

use crate::state::AppState;
use crate::state::history::HistorySubMode;
use crate::state::operations::WorkspaceCoordinator;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, card_panel, search_input_box_with_change, ui_badge,
    ui_button,
};

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn history_list_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    sub_mode: Signal<HistorySubMode>,
    search_text: Signal<String>,
    sort_desc: Signal<bool>,
) -> impl IntoElement {
    let revision = signal(state.with(|s| s.history_view.catalog_revision));
    let pending_delete = signal(None::<u64>);
    // Set while a delete is on the blocking worker. The confirm buttons stay mounted (the
    // task's owner must outlive the spawn) and a second press is ignored until it clears.
    let deleting = signal(false);
    let bump = move || revision.update(|value| *value = value.wrapping_add(1));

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
                        let next = !sort_desc.get();
                        sort_desc.set(next);
                        bump();
                    },
                )),
        )
        .child(dynamic(move || {
            let _ = revision.get();
            let query = search_text.get().to_lowercase();
            let descending = sort_desc.get();
            let pending = pending_delete.get();

            let result = state.with(|s| {
                s.history_repo
                    .as_ref()
                    .ok_or_else(|| "No history folder is open.".to_string())
                    .and_then(|repo| repo.list_versions().map_err(|error| error.to_string()))
            });

            let versions = match result {
                Ok(list) => list,
                Err(error) => {
                    tracing::warn!(%error, "failed to load history catalog");
                    return card_panel(
                        state.with(|s| s.t("history.load_error")),
                        Some(state.with(|s| s.t("history.action_failed"))),
                        ui_button(
                            state.with(|s| s.t("history.retry")),
                            ButtonVariant::Secondary,
                            ButtonSize::Md,
                            bump,
                        ),
                    )
                    .into_element();
                }
            };

            let current_display_number = versions.first().map(|version| version.display_number);
            let mut filtered: Vec<VersionRecord> = versions
                .into_iter()
                .filter(|version| {
                    if query.is_empty() {
                        return true;
                    }
                    version.display_number.to_string().contains(&query)
                        || format!("{:?}", version.source_kind)
                            .to_lowercase()
                            .contains(&query)
                })
                .collect();
            filtered.sort_by(|a, b| {
                if descending {
                    b.display_number.cmp(&a.display_number)
                } else {
                    a.display_number.cmp(&b.display_number)
                }
            });

            if filtered.is_empty() {
                return card_panel(
                    state.with(|s| s.t("history.catalog_title")),
                    Some(state.with(|s| s.t("history.catalog_empty_description"))),
                    view().p(px(8.0)).child(
                        text(state.with(|s| s.t("history.catalog_empty")))
                            .text_sm()
                            .text_color(colors::TEXT_MUTED),
                    ),
                )
                .into_element();
            }

            let mut column = view().flex_col().gap(px(10.0));

            for version in filtered {
                let version_id = version.version_id;
                let number = version.display_number;
                let is_baseline = version.source_kind == VersionSourceKind::InitialBaseline;
                let is_current = current_display_number == Some(number);
                let source_desc = state.with(|s| s.version_source_label(version.source_kind));
                let manifest = to_hex(&version.manifest_hash);
                let manifest_preview = if manifest.len() >= 16 {
                    format!("{}…", &manifest[..16])
                } else {
                    manifest
                };
                let protection = if is_baseline {
                    Some(state.with(|s| s.t("history.protected_baseline_version")))
                } else if is_current {
                    Some(state.with(|s| s.t("history.protected_current_version")))
                } else {
                    None
                };
                let deletable = protection.is_none();
                let confirming = pending == Some(version_id.0);

                let mut actions = view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_end()
                    .gap(px(6.0))
                    .child(ui_button(
                        state.with(|s| s.t("history.compare")),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || {
                            state.with(|s| {
                                s.history_view.compare_version_id = Some(version_id);
                            });
                            sub_mode.set(HistorySubMode::Compare);
                        },
                    ));

                actions = actions
                    .child(ui_button(
                        state.with(|s| s.t("history.restore")),
                        ButtonVariant::Secondary,
                        ButtonSize::Sm,
                        move || {
                            state.with(|s| {
                                s.history_view.selected_version_id = Some(version_id);
                            });
                            sub_mode.set(HistorySubMode::RestorePreview);
                        },
                    ))
                    .child(ui_button(
                        state.with(|s| s.t("history.export")),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || {
                            state.with(|s| {
                                s.history_view.selected_version_id = Some(version_id);
                            });
                            sub_mode.set(HistorySubMode::Export);
                        },
                    ));

                if deletable {
                    if confirming {
                        actions = actions
                            .child(ui_button(
                                state.with(|s| s.t("history.delete_confirm")),
                                ButtonVariant::Danger,
                                ButtonSize::Sm,
                                move || {
                                    // Build the delete on the engine, run the redb write + object
                                    // GC on a blocking worker, then install the result. The
                                    // catalog is bumped only after the write lands.
                                    if deleting.get() {
                                        return;
                                    }
                                    let job = state.with(|s| {
                                        WorkspaceCoordinator::prepare_history_delete(
                                            s,
                                            vec![version_id],
                                        )
                                    });
                                    deleting.set(true);
                                    match job {
                                        Ok(job) => {
                                            let slot: std::sync::Arc<
                                                std::sync::Mutex<Option<Result<usize, String>>>,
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
                                                    timer(std::time::Duration::from_millis(10))
                                                        .await;
                                                };
                                                match outcome {
                                                    Ok(_) => {
                                                        let message = state.with(|s| {
                                                            s.history_view.catalog_revision = s
                                                                .history_view
                                                                .catalog_revision
                                                                .wrapping_add(1);
                                                            s.t("history.deleted").replace(
                                                                "{version}",
                                                                &number.to_string(),
                                                            )
                                                        });
                                                        status_text.set(Some((message, false)));
                                                        deleting.set(false);
                                                        pending_delete.set(None);
                                                    }
                                                    Err(error) => {
                                                        tracing::warn!(
                                                            %error,
                                                            "history delete failed"
                                                        );
                                                        let message = state
                                                            .with(|s| s.t("history.action_failed"));
                                                        status_text.set(Some((message, true)));
                                                        deleting.set(false);
                                                    }
                                                }
                                                bump();
                                            });
                                        }
                                        Err(error) => {
                                            tracing::warn!(%error, "history delete unavailable");
                                            let message =
                                                state.with(|s| s.t("history.action_failed"));
                                            status_text.set(Some((message, true)));
                                            deleting.set(false);
                                            bump();
                                        }
                                    }
                                },
                            ))
                            .child(ui_button(
                                state.with(|s| s.t("action.cancel")),
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                move || {
                                    pending_delete.set(None);
                                    bump();
                                },
                            ));
                    } else {
                        actions = actions.child(ui_button(
                            state.with(|s| s.t("history.delete")),
                            ButtonVariant::DangerGhost,
                            ButtonSize::Sm,
                            move || {
                                pending_delete.set(Some(version_id.0));
                                bump();
                            },
                        ));
                    }
                }

                let card = view()
                    .p(px(12.0))
                    .rounded_md()
                    .bg(colors::BG_CARD)
                    .border(px(1.0))
                    .border_color(colors::BORDER_DEFAULT)
                    .child(
                        view().flex_col().gap(px(8.0)).child(
                            view()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .justify_between()
                                .gap(px(10.0))
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .items_center()
                                        .flex_1()
                                        .min_w(px(320.0))
                                        .gap(px(10.0))
                                        .child(ui_badge(format!("#{number}"), BadgeVariant::Accent))
                                        .child(if let Some(label) = protection.clone() {
                                            ui_badge(label, BadgeVariant::Warning).into_element()
                                        } else {
                                            view().into_element()
                                        })
                                        .child(
                                            text(format!(
                                                "{} #{number} ({source_desc})",
                                                state.with(|s| s.t("history.version_label"))
                                            ))
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(colors::TEXT_PRIMARY),
                                        )
                                        .child(
                                            text(format!(
                                                "{}: {manifest_preview}",
                                                state.with(|s| s.t("history.manifest_label"))
                                            ))
                                            .text_xs()
                                            .font_family("monospace")
                                            .text_color(colors::TEXT_MUTED),
                                        ),
                                )
                                .child(actions),
                        ),
                    );

                column = column.child(card);
            }

            column.into_element()
        }))
}
