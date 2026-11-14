//! Dynamic workspace file registry list view.

use nsh_core::prelude::*;

use fefw_core::infra::workspace_reader::FileCapability;

use crate::state::{ActiveView, AppState, Tab};
use crate::theme::colors;
use crate::ui::{BadgeVariant, ButtonSize, ButtonVariant, ui_badge, ui_button};

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn files_list_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    active_view: Signal<ActiveView>,
    file_revision: Signal<u64>,
) -> impl IntoElement {
    view()
        .flex_col()
        .gap(px(16.0))
        // Title & Summary Bar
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
                            text("Workspace Files Registry")
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(move || {
                                state.with(|s| {
                                    if let Some(sess) = &s.session {
                                        let managed_count = sess.documents.len();
                                        let excluded_count =
                                            sess.coverage.excluded_observations.len();
                                        format!(
                                            "Managed files: {managed_count} · Excluded: {excluded_count}"
                                        )
                                    } else {
                                        "No workspace session loaded.".to_string()
                                    }
                                })
                            })
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                        ),
                ),
        )
        // Global Exclusion Notice
        .child(
            view()
                .flex_row()
                .items_center()
                .p(px(12.0))
                .rounded_md()
                .bg(colors::BG_CARD_SUBTLE)
                .border(px(1.0))
                .border_color(colors::BORDER_SUBTLE)
                .child(
                    text("ℹ Root entry 'Global' is strictly excluded from reading, parsing, and archiving per safety invariants.")
                        .text_xs()
                        .text_color(colors::TEXT_SECONDARY),
                ),
        )
        // File Registry List
        .child(dynamic(move || {
            let items = state.with(|s| {
                let mut list = Vec::new();
                if let Some(sess) = &s.session {
                    for doc in &sess.documents {
                        list.push((
                            false,
                            doc.entry.file_id.0,
                            doc.entry.display_path.clone(),
                            doc.entry.byte_len,
                            to_hex(&doc.entry.content_sha256),
                            doc.entry.capability.clone(),
                            None,
                        ));
                    }
                    for ex in &sess.coverage.excluded_observations {
                        list.push((
                            true,
                            0,
                            ex.path_key.display_path(),
                            0,
                            String::new(),
                            FileCapability::ReadOnlyRaw,
                            Some(ex.policy_reason.clone()),
                        ));
                    }
                }
                list
            });

            if items.is_empty() {
                return view()
                    .p(px(20.0))
                    .child(
                        text("No files in workspace.")
                            .text_sm()
                            .text_color(colors::TEXT_MUTED),
                    )
                    .into_element();
            }

            let mut col = view().flex_col().gap(px(10.0));
            for (is_excluded, fid_raw, path, byte_len, sha, cap, reason) in items {
                let fid = fefw_core::app::workspace::FileId(fid_raw);
                let path_label = path.clone();

                let badge = if is_excluded {
                    ui_badge("EXCLUDED", BadgeVariant::Warning)
                } else {
                    match cap {
                        FileCapability::DomainEditable => {
                            ui_badge("EDITABLE SAVE", BadgeVariant::Success)
                        }
                        FileCapability::ProtectedAuxiliary => {
                            ui_badge("AUXILIARY", BadgeVariant::Info)
                        }
                        FileCapability::UnknownFormat => {
                            ui_badge("UNKNOWN", BadgeVariant::Warning)
                        }
                        FileCapability::DecodingFailed(_) => {
                            ui_badge("DECODE FAILED", BadgeVariant::Danger)
                        }
                        FileCapability::Excluded => {
                            ui_badge("EXCLUDED", BadgeVariant::Warning)
                        }
                        FileCapability::ReadOnlyRaw => {
                            ui_badge("RAW BINARY", BadgeVariant::Default)
                        }
                    }
                };

                let is_editable = !is_excluded && cap == FileCapability::DomainEditable;
                let is_other_readable = !is_excluded && cap != FileCapability::DomainEditable;

                let content = view()
                    .flex_col()
                    .gap(px(8.0))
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
                                    .child(badge)
                                    .child(
                                        text(path.clone())
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(colors::TEXT_PRIMARY),
                                    ),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(when(
                                        move || is_editable,
                                        move || {
                                            let p_clone = path_label.clone();
                                            ui_button(
                                                "Open in Studio",
                                                ButtonVariant::Primary,
                                                ButtonSize::Sm,
                                                move || {
                                                    state.with(|s| {
                                                        s.switch_file(fid);
                                                        status_text.set(Some((
                                                            format!("Switched to {}", p_clone),
                                                            false,
                                                        )));
                                                    });
                                                    file_revision.update(|v| *v = v.wrapping_add(1));
                                                    active_view.set(ActiveView::Editor(Tab::Units));
                                                },
                                            )
                                        },
                                    ))
                                    .child(when(
                                        move || is_other_readable,
                                        move || {
                                            ui_button(
                                                "Inspect Raw",
                                                ButtonVariant::Secondary,
                                                ButtonSize::Sm,
                                                move || {
                                                    state.with(|s| {
                                                        s.switch_file(fid);
                                                    });
                                                    active_view.set(ActiveView::FileContent);
                                                },
                                            )
                                        },
                                    )),
                            ),
                    )
                    .child(if is_excluded {
                        view()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                text(format!(
                                    "Exclusion reason: {}",
                                    reason.unwrap_or_else(|| "Excluded by policy".to_string())
                                ))
                                .text_xs()
                                .text_color(colors::STATUS_WARNING),
                            )
                            .child(
                                text("Metadata only: Content not read, parsed, or archived.")
                                    .text_xs()
                                    .text_color(colors::TEXT_MUTED),
                            )
                    } else {
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(16.0))
                            .child(
                                text(format!("Size: {byte_len} bytes"))
                                    .text_xs()
                                    .text_color(colors::TEXT_MUTED),
                            )
                            .child(
                                text(format!(
                                    "SHA-256: {}",
                                    if sha.len() >= 16 {
                                        format!("{}...", &sha[..16])
                                    } else {
                                        sha
                                    }
                                ))
                                .text_xs()
                                .font_family("monospace")
                                .text_color(colors::TEXT_MUTED),
                            )
                    });

                col = col.child(
                    view()
                        .p(px(12.0))
                        .rounded_md()
                        .bg(colors::BG_CARD)
                        .border(px(1.0))
                        .border_color(colors::BORDER_DEFAULT)
                        .child(content),
                );
            }

            col.into_element()
        }))
}
