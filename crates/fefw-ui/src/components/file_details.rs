//! Attached file information and raw preview.
//!
//! File details are opened from the single document selector.  The component never resolves a
//! file from a visible row index.  It reads the selected `FileId`, keeps the relative path in the
//! heading, and presents capability restrictions beside the bytes that remain inspectable.

use crate::application::workspace::FileCapability;
use crate::application::workspace::FileId;
use nsh_core::prelude::*;

use crate::app::EditorTextContext;
use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, ReadOnlyReason, ReadOnlyState, ReadOnlyStateLabels, card_panel,
    ui_button, ui_readonly_state_with_localizer,
};

/// Immutable details used by the attached panel and contract tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDetailsSnapshot {
    pub file_id: FileId,
    pub relative_path: String,
    pub byte_len: u64,
    pub sha256: String,
    pub capability: FileCapability,
    pub preview: String,
}

impl FileDetailsSnapshot {
    /// Returns a path-first label so two files with the same basename remain distinguishable.
    pub fn display_label(&self) -> String {
        self.relative_path.clone()
    }

    /// Converts the file capability into the shared read-only presentation state.
    pub fn read_only_state(&self) -> ReadOnlyState {
        capability_state(&self.capability, &self.relative_path)
    }
}

/// Builds a stable snapshot from the current document.  `None` means that the selected identity
/// no longer exists in the current session and the caller should close the attached panel.
pub fn snapshot_for(state: &AppState, preview_limit: usize) -> Option<FileDetailsSnapshot> {
    let session = state.session.as_ref()?;
    let file_id = state.current_file_id?;
    let document = session.get_document(file_id)?;
    let preview_len = document.working_bytes.len().min(preview_limit);
    Some(FileDetailsSnapshot {
        file_id,
        relative_path: document.entry.display_path.clone(),
        byte_len: document.entry.byte_len,
        sha256: to_hex(&document.entry.content_sha256),
        capability: document.entry.capability.clone(),
        preview: format_hex_dump(&document.working_bytes[..preview_len]),
    })
}

/// Maps a file-level capability to the shared typed read-only state.
pub fn capability_state(capability: &FileCapability, subject: &str) -> ReadOnlyState {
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
            reason: crate::ui::UnknownReason::UnrecognizedFormat,
        },
        FileCapability::DecodingFailed(detail) => ReadOnlyState::Unknown {
            reason: crate::ui::UnknownReason::UnknownValue {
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

/// Renders the attached details panel.  The caller owns dismissal and restores the selector's
/// focus after `on_close` returns.
pub fn file_details_pane(
    state: Stored<AppState>,
    on_close: impl Fn() + 'static,
    labels: FileDetailsLabels,
) -> impl IntoElement {
    let heading_labels = labels.clone();
    let close_label = labels.close.clone();
    let body_labels = labels;
    let editor_text = state.with(|app| EditorTextContext::new(&app.i18n));
    view()
        .test_id("file-details")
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
                            text(heading_labels.title.clone())
                                .text_xl()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(dynamic({
                            move || {
                                let path = state
                                    .with(|value| value.current_file_name())
                                    .unwrap_or_else(|| heading_labels.no_file.clone());
                                text(path).text_xs().text_color(colors::TEXT_MUTED)
                            }
                        })),
                )
                .child(ui_button(
                    close_label,
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    on_close,
                )),
        )
        .child(dynamic({
            move || {
                let Some(snapshot) = state.with(|value| snapshot_for(value, 512)) else {
                    return card_panel(
                        body_labels.title.clone(),
                        None::<String>,
                        text(body_labels.no_file.clone())
                            .text_sm()
                            .text_color(colors::TEXT_MUTED),
                    )
                    .into_element();
                };
                let capability = snapshot.read_only_state();
                let capability_labels = editor_text.readonly_state_labels(&capability);
                let mut body = view()
                    .flex_col()
                    .gap(px(12.0))
                    .child(ui_readonly_state_with_localizer(
                        capability,
                        capability_labels,
                        Some(editor_text.readonly_state_localizer()),
                    ))
                    .child(
                        view()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                text(format!(
                                    "{}: {}",
                                    body_labels.path_label, snapshot.relative_path
                                ))
                                .text_sm()
                                .text_color(colors::TEXT_PRIMARY),
                            )
                            .child(
                                text(format!(
                                    "{}: {}",
                                    body_labels.bytes_label, snapshot.byte_len
                                ))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                            )
                            .child(
                                text(format!("SHA-256: {}", snapshot.sha256))
                                    .text_xs()
                                    .font_family("monospace")
                                    .text_color(colors::TEXT_MUTED),
                            ),
                    )
                    .child(
                        view()
                            .p(px(12.0))
                            .rounded_md()
                            .bg(colors::BG_CARD_SUBTLE)
                            .child(
                                text(snapshot.preview.clone())
                                    .text_xs()
                                    .font_family("monospace")
                                    .text_color(colors::TEXT_PRIMARY),
                            ),
                    );
                if matches!(snapshot.capability, FileCapability::Excluded) {
                    body = body.child(
                        text(body_labels.excluded_detail.clone())
                            .text_xs()
                            .text_color(colors::STATUS_WARNING),
                    );
                }
                let excluded_items = state.with(|value| {
                    value
                        .session
                        .as_ref()
                        .map(|sess| {
                            sess.coverage
                                .excluded_observations
                                .iter()
                                .map(|obs| {
                                    format!(
                                        "{} — {}",
                                        obs.path_key.display_path(),
                                        obs.policy_reason
                                    )
                                })
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default()
                });
                if !excluded_items.is_empty() {
                    body = body.child(
                        view()
                            .flex_col()
                            .gap(px(4.0))
                            .p(px(10.0))
                            .rounded_md()
                            .bg(colors::BG_CARD_SUBTLE)
                            .border(px(1.0))
                            .border_color(colors::BORDER_SUBTLE)
                            .child(
                                text(body_labels.excluded_detail.clone())
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors::TEXT_SECONDARY),
                            )
                            .children(excluded_items.into_iter().map(|line| {
                                text(line)
                                    .text_xs()
                                    .text_color(colors::TEXT_MUTED)
                                    .into_element()
                            })),
                    );
                }
                card_panel(
                    snapshot.display_label(),
                    Some(format!(
                        "{}: {}",
                        body_labels.capability_label,
                        snapshot.capability_name()
                    )),
                    body,
                )
                .into_element()
            }
        }))
}

/// Localized copy and a caller-owned close control for the details surface.
#[derive(Clone)]
pub struct FileDetailsLabels {
    pub title: String,
    pub no_file: String,
    pub path_label: String,
    pub bytes_label: String,
    pub capability_label: String,
    pub excluded_detail: String,
    pub close: String,
    pub read_only_state_labels: ReadOnlyStateLabels,
}

impl std::fmt::Debug for FileDetailsLabels {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FileDetailsLabels")
            .field("title", &self.title)
            .field("no_file", &self.no_file)
            .field("close", &self.close)
            .finish_non_exhaustive()
    }
}

impl PartialEq for FileDetailsLabels {
    fn eq(&self, other: &Self) -> bool {
        self.title == other.title
            && self.no_file == other.no_file
            && self.path_label == other.path_label
            && self.bytes_label == other.bytes_label
            && self.capability_label == other.capability_label
            && self.excluded_detail == other.excluded_detail
            && self.close == other.close
            && self.read_only_state_labels == other.read_only_state_labels
    }
}

impl FileDetailsSnapshot {
    fn capability_name(&self) -> &'static str {
        match self.capability {
            FileCapability::DomainEditable => "editable",
            FileCapability::ReadOnlyRaw => "raw read-only",
            FileCapability::ProtectedAuxiliary => "protected auxiliary",
            FileCapability::UnknownFormat => "unknown format",
            FileCapability::DecodingFailed(_) => "decode failed",
            FileCapability::Excluded => "excluded",
        }
    }
}

fn format_hex_dump(data: &[u8]) -> String {
    let mut out = String::new();
    for (index, chunk) in data.chunks(16).enumerate() {
        use std::fmt::Write;
        let _ = write!(&mut out, "{:08x}  ", index * 16);
        for byte in chunk {
            let _ = write!(&mut out, "{byte:02x} ");
        }
        if chunk.len() < 16 {
            for _ in chunk.len()..16 {
                out.push_str("   ");
            }
        }
        out.push_str(" | ");
        for byte in chunk {
            out.push(if byte.is_ascii_graphic() || *byte == b' ' {
                *byte as char
            } else {
                '.'
            });
        }
        out.push('|');
        out.push('\n');
    }
    if out.is_empty() {
        out.push_str("<empty file>\n");
    }
    out
}

fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
