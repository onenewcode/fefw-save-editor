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
                            text("Pending Changes & Scoped Discard")
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(move || {
                                state.with(|s| {
                                    if let Some(sess) = &s.session {
                                        let changes = sess.compute_pending_changes();
                                        format!(
                                            "{} modified fields across {} files · {} in-flight drafts",
                                            changes.len(),
                                            changes.affected_file_count(),
                                            s.drafts.drafts.len()
                                        )
                                    } else {
                                        "No workspace loaded.".to_string()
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
                            "Discard All",
                            ButtonVariant::Danger,
                            ButtonSize::Sm,
                            move || {
                                state.with(|s| {
                                    s.discard_scope(DiscardScope::Workspace);
                                    status_text.set(s.status_message.clone());
                                    is_dirty.set(s.is_dirty());
                                });
                            },
                        ))
                        // Save All
                        .child(ui_button(
                            "Save All (Create Version)",
                            ButtonVariant::Primary,
                            ButtonSize::Sm,
                            move || {
                                state.with(|s| {
                                    s.save_all();
                                    status_text.set(s.status_message.clone());
                                    is_dirty.set(s.is_dirty());
                                });
                            },
                        )),
                ),
        )
        // Grouped Pending Diffs
        .child(dynamic(move || {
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
                    "No Pending Changes",
                    Some("All working files match disk baseline"),
                    view()
                        .p(px(8.0))
                        .child(
                            text("There are no unsaved modifications in the active workspace session.")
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
                                        text(format!("Baseline: {base_val}"))
                                            .text_xs()
                                            .text_color(colors::TEXT_MUTED),
                                    )
                                    .child(text("→").text_xs().text_color(colors::TEXT_MUTED))
                                    .child(
                                        text(format!("Modified: {curr_val}"))
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(colors::STATUS_SUCCESS),
                                    ),
                            )
                            .child(ui_button(
                                "Discard Field",
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                move || {
                                    let f_id = fid_for_discard.clone();
                                    state.with(|s| {
                                        s.discard_scope(DiscardScope::Field {
                                            file_id: fid,
                                            field_id: f_id,
                                            record_id,
                                        });
                                        status_text.set(s.status_message.clone());
                                        is_dirty.set(s.is_dirty());
                                    });
                                },
                            )),
                    );
                }

                let file_card = card_panel(
                    format!("📁 {}", path_str),
                    Some(format!("{count} modified fields")),
                    view()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            view()
                                .flex_row()
                                .justify_end()
                                .child(ui_button(
                                    format!("Discard Changes in {p_str}"),
                                    ButtonVariant::Secondary,
                                    ButtonSize::Sm,
                                    move || {
                                        state.with(|s| {
                                            s.discard_scope(DiscardScope::Document { file_id: fid });
                                            status_text.set(s.status_message.clone());
                                            is_dirty.set(s.is_dirty());
                                        });
                                    },
                                )),
                        )
                        .child(rows),
                );

                col = col.child(file_card);
            }

            col.into_element()
        }))
}
