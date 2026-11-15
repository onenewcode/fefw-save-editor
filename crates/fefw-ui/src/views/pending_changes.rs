//! Pending changes review and scoped discard view.

use nsh_core::prelude::*;

use fefw_core::app::workspace::FileId;
use fefw_core::app::workspace::changes::{DiscardScope, PendingDiff};

use crate::state::{ActiveView, AppState};
use crate::theme::colors;
use crate::ui::{BadgeVariant, ButtonSize, ButtonVariant, card_panel, ui_badge, ui_button};

pub fn pending_changes_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    _active_view: Signal<ActiveView>,
) -> impl IntoElement {
    let changes_revision = signal(0usize);
    let (
        title,
        no_workspace,
        discard_all,
        save_all,
        empty_title,
        empty_desc,
        empty_body,
        summary_fields,
        summary_files,
        summary_drafts,
        baseline_label,
        modified_label,
        discard_field,
        modified_fields,
        discard_file,
    ) = state.with(|s| {
        (
            s.t("pending.title"),
            s.t("pending.no_workspace"),
            s.t("pending.discard_all"),
            s.t("pending.save_all"),
            s.t("pending.empty_title"),
            s.t("pending.empty_desc"),
            s.t("pending.empty_body"),
            s.t("pending.summary_fields"),
            s.t("pending.summary_files"),
            s.t("pending.summary_drafts"),
            s.t("pending.baseline"),
            s.t("pending.modified"),
            s.t("pending.discard_field"),
            s.t("pending.modified_fields"),
            s.t("pending.discard_file"),
        )
    });
    view()
        .flex_col()
        .gap(px(16.0))
        // Header & Actions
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
                            text(title)
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(move || {
                                let _ = changes_revision.get();
                                state.with(|s| {
                                    if let Some(sess) = &s.session {
                                        let changes = sess.compute_pending_changes();
                                        format!(
                                            "{summary_fields}: {} · {summary_files}: {} · \
                                             {summary_drafts}: {}",
                                            changes.len(),
                                            changes.affected_file_count(),
                                            s.drafts.drafts.len()
                                        )
                                    } else {
                                        no_workspace.clone()
                                    }
                                })
                            })
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        // Discard All
                        .child(ui_button(
                            discard_all,
                            ButtonVariant::Danger,
                            ButtonSize::Sm,
                            move || {
                                let (message, dirty) = state.with(|s| {
                                    s.discard_scope(DiscardScope::Workspace);
                                    (s.status_message.clone(), s.is_dirty())
                                });
                                status_text.set(message);
                                is_dirty.set(dirty);
                                changes_revision.update(|value| {
                                    *value = value.wrapping_add(1);
                                });
                            },
                        ))
                        // Save All
                        .child(ui_button(
                            save_all,
                            ButtonVariant::Primary,
                            ButtonSize::Sm,
                            move || {
                                let (message, dirty) = state.with(|s| {
                                    s.save_all();
                                    (s.status_message.clone(), s.is_dirty())
                                });
                                status_text.set(message);
                                is_dirty.set(dirty);
                                changes_revision.update(|value| {
                                    *value = value.wrapping_add(1);
                                });
                            },
                        )),
                ),
        )
        // Grouped Pending Diffs
        .child(dynamic(move || {
            let _ = changes_revision.get();
            let (diffs, is_empty) = state.with(|s| {
                if let Some(sess) = &s.session {
                    let c = sess.compute_pending_changes();
                    let empty = c.diffs.is_empty();
                    (c.diffs, empty)
                } else {
                    (Vec::new(), true)
                }
            });

            if is_empty {
                return card_panel(
                    empty_title.clone(),
                    Some(empty_desc.clone()),
                    view().p(px(8.0)).child(
                        text(empty_body.clone())
                            .text_sm()
                            .text_color(colors::TEXT_MUTED),
                    ),
                )
                .into_element();
            }

            // Group diffs by file_id
            use std::collections::BTreeMap;
            let mut grouped: BTreeMap<u64, (String, Vec<PendingDiff>)> = BTreeMap::new();
            for d in diffs {
                let fid_raw = d.file_id.0;
                let path_display = d.path_key.display_path();
                grouped
                    .entry(fid_raw)
                    .or_insert_with(|| (path_display, Vec::new()))
                    .1
                    .push(d);
            }

            let mut col = view().flex_col().gap(px(12.0));

            for (fid_raw, (path_str, file_diffs)) in grouped {
                let fid = FileId(fid_raw);
                let p_str = path_str.clone();
                let count = file_diffs.len();

                let mut rows = view().flex_col().gap(px(6.0));

                for d in file_diffs {
                    let field_id = d.field_id.clone();
                    let record_id = d.record_id;
                    let cat = d.category.clone();
                    let ent = d.entity_name.clone();
                    let fld = d.field_name.clone();
                    let base_val = d.baseline_display.clone();
                    let curr_val = d.current_display.clone();
                    let fid_for_discard = field_id.clone();

                    rows = rows.child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .p(px(8.0))
                            .rounded_md()
                            .bg(colors::BG_CARD_SUBTLE)
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(12.0))
                                    .child(ui_badge(cat, BadgeVariant::Default))
                                    .child(
                                        text(format!("{ent} · {fld}"))
                                            .text_sm()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(colors::TEXT_PRIMARY),
                                    )
                                    .child(
                                        text(format!("{baseline_label}: {base_val}"))
                                            .text_xs()
                                            .text_color(colors::TEXT_MUTED),
                                    )
                                    .child(text("→").text_xs().text_color(colors::TEXT_MUTED))
                                    .child(
                                        text(format!("{modified_label}: {curr_val}"))
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(colors::STATUS_SUCCESS),
                                    ),
                            )
                            .child(ui_button(
                                discard_field.clone(),
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                move || {
                                    let f_id = fid_for_discard.clone();
                                    let (message, dirty) = state.with(|s| {
                                        s.discard_scope(DiscardScope::Field {
                                            file_id: fid,
                                            field_id: f_id,
                                            record_id,
                                        });
                                        (s.status_message.clone(), s.is_dirty())
                                    });
                                    status_text.set(message);
                                    is_dirty.set(dirty);
                                    changes_revision.update(|value| {
                                        *value = value.wrapping_add(1);
                                    });
                                },
                            )),
                    );
                }

                let file_card = card_panel(
                    format!("📁 {}", path_str),
                    Some(format!("{count} {modified_fields}")),
                    view()
                        .flex_col()
                        .gap(px(8.0))
                        .child(view().flex_row().justify_end().child(ui_button(
                            format!("{discard_file} {p_str}"),
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || {
                                let (message, dirty) = state.with(|s| {
                                    s.discard_scope(DiscardScope::Document { file_id: fid });
                                    (s.status_message.clone(), s.is_dirty())
                                });
                                status_text.set(message);
                                is_dirty.set(dirty);
                                changes_revision.update(|value| {
                                    *value = value.wrapping_add(1);
                                });
                            },
                        )))
                        .child(rows),
                );

                col = col.child(file_card);
            }

            col.into_element()
        }))
}
