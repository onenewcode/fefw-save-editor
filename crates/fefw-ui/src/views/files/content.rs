//! Raw content and metadata inspection view for non-domain files.

use nsh_core::prelude::*;

use fefw_core::infra::workspace_reader::FileCapability;

use crate::app::EditorTextContext;
use crate::state::{ActiveView, AppState};
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, ReadOnlyReason, ReadOnlyState, UnknownReason, card_panel, ui_button,
    ui_readonly_state_with_localizer,
};

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn file_content_pane(
    state: Stored<AppState>,
    active_view: Signal<ActiveView>,
) -> impl IntoElement {
    file_content_details(state, move || active_view.set(ActiveView::Files))
}

/// Renders file metadata and a bounded raw preview as an attached detail surface.  The caller
/// supplies dismissal so the surface can return focus to the single document selector.
pub fn file_content_details(
    state: Stored<AppState>,
    on_close: impl Fn() + 'static,
) -> impl IntoElement {
    let editor_text = state.with(|s| EditorTextContext::new(&s.i18n));
    let (
        title,
        unknown,
        back,
        no_file,
        global_title,
        global_subtitle,
        global_desc,
        metadata_only,
        binary_view,
        bytes_label,
        empty_file_label,
    ) = state.with(|s| {
        (
            s.t("files.content_title"),
            s.t("files.unknown"),
            s.t("files.back"),
            s.t("files.no_file"),
            s.t("files.global_title"),
            s.t("files.global_subtitle"),
            s.t("files.global_desc"),
            s.t("files.global_metadata"),
            s.t("files.binary_view"),
            s.t("files.bytes_label"),
            s.t("files.empty_file"),
        )
    });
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
                            text(title)
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(move || {
                                state.with(|s| {
                                    s.current_file_name().unwrap_or_else(|| unknown.clone())
                                })
                            })
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(ui_button(
                    back,
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    on_close,
                )),
        )
        .child(dynamic(move || {
            let (is_global, display_path, byte_len, sha, capability, bytes_preview) =
                state.with(|s| {
                    if let (Some(sess), Some(fid)) = (&s.session, s.current_file_id)
                        && let Some(doc) = sess.get_document(fid)
                    {
                        let preview_len = doc.working_bytes.len().min(512);
                        let preview =
                            format_hex_dump(&doc.working_bytes[..preview_len], &empty_file_label);
                        return (
                            doc.entry.path_key.as_str() == "Global",
                            doc.entry.display_path.clone(),
                            doc.entry.byte_len,
                            to_hex(&doc.entry.content_sha256),
                            doc.entry.capability.clone(),
                            preview,
                        );
                    }
                    (
                        false,
                        no_file.clone(),
                        0,
                        String::new(),
                        FileCapability::UnknownFormat,
                        String::new(),
                    )
                });

            if is_global {
                return card_panel(
                    global_title.clone(),
                    Some(global_subtitle.clone()),
                    view()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            text(global_desc.clone())
                                .text_sm()
                                .text_color(colors::STATUS_WARNING),
                        )
                        .child(
                            text(metadata_only.clone())
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        ),
                )
                .into_element();
            }

            card_panel(
                format!("{binary_view}: {display_path}"),
                Some(format!("{bytes_label}: {byte_len} · SHA-256: {sha}")),
                view()
                    .flex_col()
                    .gap(px(8.0))
                    .child({
                        let state = capability_state(&capability, &display_path);
                        let labels = editor_text.readonly_state_labels(&state);
                        ui_readonly_state_with_localizer(
                            state,
                            labels,
                            Some(editor_text.readonly_state_localizer()),
                        )
                    })
                    .child(
                        view()
                            .p(px(12.0))
                            .bg(colors::BG_CARD_SUBTLE)
                            .rounded_md()
                            .child(
                                text(bytes_preview)
                                    .text_xs()
                                    .font_family("monospace")
                                    .text_color(colors::TEXT_PRIMARY),
                            ),
                    ),
            )
            .into_element()
        }))
}

fn capability_state(capability: &FileCapability, subject: &str) -> ReadOnlyState {
    match capability {
        FileCapability::DomainEditable => ReadOnlyState::Editable,
        FileCapability::ReadOnlyRaw => ReadOnlyState::ReadOnly {
            reason: ReadOnlyReason::UnsupportedFormat {
                format: Some(subject.to_owned()),
            },
        },
        FileCapability::ProtectedAuxiliary => ReadOnlyState::ReadOnly {
            reason: ReadOnlyReason::Protected {
                subject: subject.to_owned(),
            },
        },
        FileCapability::UnknownFormat => ReadOnlyState::Unknown {
            reason: UnknownReason::UnrecognizedFormat,
        },
        FileCapability::DecodingFailed(detail) => ReadOnlyState::Unknown {
            reason: UnknownReason::UnknownValue {
                subject: format!("{subject}: {detail}"),
            },
        },
        FileCapability::Excluded => ReadOnlyState::ReadOnly {
            reason: ReadOnlyReason::Protected {
                subject: format!("{subject} (excluded)"),
            },
        },
    }
}

fn format_hex_dump(data: &[u8], empty_label: &str) -> String {
    let mut out = String::new();
    for (i, chunk) in data.chunks(16).enumerate() {
        use std::fmt::Write;
        let _ = write!(&mut out, "{:08x}  ", i * 16);
        for byte in chunk {
            let _ = write!(&mut out, "{:02x} ", byte);
        }
        if chunk.len() < 16 {
            for _ in chunk.len()..16 {
                out.push_str("   ");
            }
        }
        out.push_str(" |");
        for byte in chunk {
            if byte.is_ascii_graphic() || *byte == b' ' {
                out.push(*byte as char);
            } else {
                out.push('.');
            }
        }
        out.push_str("|\n");
    }
    if data.is_empty() {
        out.push_str(empty_label);
        out.push('\n');
    }
    out
}
