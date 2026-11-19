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
    let (
        title,
        managed_label,
        excluded_label,
        no_session,
        global_notice,
        no_files,
        open_studio,
        inspect_raw,
        switched_template,
        exclusion_reason,
        metadata_only,
        size_label,
        bad_excluded,
        bad_editable,
        bad_auxiliary,
        bad_unknown,
        bad_decode_failed,
        bad_raw,
    ) = state.with(|s| {
        (
            s.t("files.title"),
            s.t("files.managed"),
            s.t("files.excluded"),
            s.t("files.no_session"),
            s.t("files.global_notice"),
            s.t("files.empty"),
            s.t("files.open_studio"),
            s.t("files.inspect_raw"),
            s.t("files.switched"),
            s.t("files.exclusion_reason"),
            s.t("files.metadata_only"),
            s.t("files.size_label"),
            s.t("files.badge_excluded"),
            s.t("files.badge_editable"),
            s.t("files.badge_auxiliary"),
            s.t("files.badge_unknown"),
            s.t("files.badge_decode_failed"),
            s.t("files.badge_raw"),
        )
    });
    view()
        .flex_col()
        .gap(px(16.0))
        // Title & Summary Bar
        .child(
            view().flex_row().items_center().justify_between().child(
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
                            state.with(|s| {
                                if let Some(sess) = &s.session {
                                    let managed_count = sess.documents.len();
                                    let excluded_count = sess
                                        .coverage
                                        .excluded_observations
                                        .iter()
                                        .filter(|observation| {
                                            observation.path_key.is_exact_root_name("Global")
                                        })
                                        .count();
                                    format!(
                                        "{managed_label}: {managed_count} · \
                                             {excluded_label}: {excluded_count}"
                                    )
                                } else {
                                    no_session.clone()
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
                    text(global_notice)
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
                    for ex in sess
                        .coverage
                        .excluded_observations
                        .iter()
                        .filter(|ex| ex.path_key.is_exact_root_name("Global"))
                    {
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
                        text(no_files.clone())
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
                    ui_badge(bad_excluded.clone(), BadgeVariant::Warning)
                } else {
                    match cap {
                        FileCapability::DomainEditable => {
                            ui_badge(bad_editable.clone(), BadgeVariant::Success)
                        }
                        FileCapability::ProtectedAuxiliary => {
                            ui_badge(bad_auxiliary.clone(), BadgeVariant::Info)
                        }
                        FileCapability::UnknownFormat => {
                            ui_badge(bad_unknown.clone(), BadgeVariant::Warning)
                        }
                        FileCapability::DecodingFailed(_) => {
                            ui_badge(bad_decode_failed.clone(), BadgeVariant::Danger)
                        }
                        FileCapability::Excluded => {
                            ui_badge(bad_excluded.clone(), BadgeVariant::Warning)
                        }
                        FileCapability::ReadOnlyRaw => {
                            ui_badge(bad_raw.clone(), BadgeVariant::Default)
                        }
                    }
                };

                let is_editable = !is_excluded && cap == FileCapability::DomainEditable;
                let is_other_readable = !is_excluded && cap != FileCapability::DomainEditable;
                let open_studio_for_row = open_studio.clone();
                let inspect_raw_for_row = inspect_raw.clone();
                let switched_template_for_row = switched_template.clone();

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
                                            let button_open_studio = open_studio_for_row.clone();
                                            let button_switched_template =
                                                switched_template_for_row.clone();
                                            ui_button(
                                                button_open_studio,
                                                ButtonVariant::Secondary,
                                                ButtonSize::Sm,
                                                move || {
                                                    state.with(|s| s.select_file(fid));
                                                    status_text.set(Some((
                                                        format!(
                                                            "{button_switched_template} {p_clone}"
                                                        ),
                                                        false,
                                                    )));
                                                    file_revision
                                                        .update(|v| *v = v.wrapping_add(1));
                                                    active_view.set(ActiveView::Editor(Tab::Units));
                                                },
                                            )
                                        },
                                    ))
                                    .child(when(
                                        move || is_other_readable,
                                        move || {
                                            let button_inspect_raw = inspect_raw_for_row.clone();
                                            ui_button(
                                                button_inspect_raw,
                                                ButtonVariant::Secondary,
                                                ButtonSize::Sm,
                                                move || {
                                                    state.with(|s| s.select_file(fid));
                                                    // The raw preview is a file context change too:
                                                    // the toolbar and route must update with it.
                                                    file_revision
                                                        .update(|v| *v = v.wrapping_add(1));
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
                                    "{exclusion_reason}: {}",
                                    reason.unwrap_or_default()
                                ))
                                .text_xs()
                                .text_color(colors::STATUS_WARNING),
                            )
                            .child(
                                text(metadata_only.clone())
                                    .text_xs()
                                    .text_color(colors::TEXT_MUTED),
                            )
                    } else {
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(16.0))
                            .child(
                                text(format!("{size_label}: {byte_len}"))
                                    .text_xs()
                                    .text_color(colors::TEXT_MUTED),
                            )
                            .child(
                                text(format!(
                                    "SHA-256: {}",
                                    if sha.len() >= 16 {
                                        format!("{}…", &sha[..16])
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
