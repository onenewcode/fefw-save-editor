//! Raw content and metadata inspection view for non-domain files.

use nsh_core::prelude::*;

use crate::state::{ActiveView, AppState};
use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, card_panel, ui_button};

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn file_content_pane(
    state: Stored<AppState>,
    active_view: Signal<ActiveView>,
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
                            text("File Content Inspection")
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(move || {
                                state.with(|s| {
                                    s.current_file_name()
                                        .unwrap_or_else(|| "Unknown".to_string())
                                })
                            })
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                        ),
                )
                .child(ui_button(
                    "← Back to Files",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        active_view.set(ActiveView::Files);
                    },
                )),
        )
        .child(dynamic(move || {
            let (is_global, display_path, byte_len, sha, bytes_preview) = state.with(|s| {
                if let (Some(sess), Some(fid)) = (&s.session, s.current_file_id)
                    && let Some(doc) = sess.get_document(fid)
                {
                    let preview_len = doc.working_bytes.len().min(512);
                    let preview = format_hex_dump(&doc.working_bytes[..preview_len]);
                    return (
                        doc.entry.path_key.as_str() == "Global",
                        doc.entry.display_path.clone(),
                        doc.entry.byte_len,
                        to_hex(&doc.entry.content_sha256),
                        preview,
                    );
                }
                (false, "No File".to_string(), 0, String::new(), String::new())
            });

            if is_global {
                return card_panel(
                    "Root Entry 'Global' — Strictly Excluded",
                    Some("Safety Policy Guarantee"),
                    view()
                        .flex_col()
                        .gap(px(8.0))
                        .child(
                            text("Per the architectural invariant, root 'Global' is strictly excluded from reading, parsing, hex preview, and transactional backups.")
                                .text_sm()
                                .text_color(colors::STATUS_WARNING),
                        )
                        .child(
                            text("Only filesystem metadata is recorded. Contents remain untouched.")
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        ),
                )
                .into_element();
            }

            card_panel(
                format!("Binary View: {display_path}"),
                Some(format!("{byte_len} bytes · SHA: {sha}")),
                view()
                    .flex_col()
                    .gap(px(8.0))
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

fn format_hex_dump(data: &[u8]) -> String {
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
        out.push_str("<empty file>\n");
    }
    out
}
