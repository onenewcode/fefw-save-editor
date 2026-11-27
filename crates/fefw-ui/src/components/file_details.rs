//! Bounded file metadata and raw preview shared by the details Sheet and raw-file route.

use crate::application::workspace::{FileCapability, FileId};
use crate::i18n::EditorLabels;
use nsh_core::prelude::*;

use crate::state::{AppState, PreferencesStore, WorkspaceStore};
use crate::theme::{colors, layout};
use crate::ui::{
    ButtonSize, ButtonVariant, ReadOnlyReason, ReadOnlyState, ReadOnlyStateLabels, ui_button,
    ui_readonly_state_with_localizer, ui_virtual_list,
};

/// Immutable details keyed by document identity, never by visible list position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDetailsSnapshot {
    pub file_id: FileId,
    pub relative_path: String,
    pub byte_len: u64,
    pub sha256: String,
    pub capability: FileCapability,
    pub preview: String,
    pub header_valid: Option<bool>,
    pub payload_valid: Option<bool>,
    pub blocks: Vec<FileBlockSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileBlockSnapshot {
    pub name: String,
    pub offset: usize,
    pub byte_len: usize,
}

impl FileDetailsSnapshot {
    /// A relative path keeps same-named files distinguishable.
    pub fn display_label(&self) -> String {
        self.relative_path.clone()
    }

    /// Converts the file capability into the shared read-only presentation state.
    pub fn read_only_state(&self) -> ReadOnlyState {
        capability_state(&self.capability, &self.relative_path)
    }
}

/// Captures current metadata and at most `preview_limit` working bytes.
pub fn snapshot_for(state: &AppState, preview_limit: usize) -> Option<FileDetailsSnapshot> {
    let session = state.workspace()?;
    let file_id = state.current_file_id?;
    let document = session.document(file_id)?;
    if document.entry().capability == FileCapability::Excluded {
        return None;
    }
    let preview_len = document.working_bytes().len().min(preview_limit);
    Some(FileDetailsSnapshot {
        file_id,
        relative_path: document.entry().display_path.clone(),
        byte_len: document.working_bytes().len() as u64,
        sha256: document
            .entry()
            .content_sha256
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        capability: document.entry().capability.clone(),
        preview: format_hex_dump(&document.working_bytes()[..preview_len]),
        header_valid: document
            .baseline_save()
            .map(|save| save.container().header_ok()),
        payload_valid: document
            .baseline_save()
            .map(|save| save.container().payload_ok()),
        blocks: document
            .working_save()
            .map(|save| {
                save.block_table()
                    .blocks
                    .iter()
                    .map(|block| FileBlockSnapshot {
                        name: block.name.clone(),
                        offset: block.start,
                        byte_len: block.end.saturating_sub(block.start),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

/// Maps capability to a typed, localized read-only explanation.
pub fn capability_state(capability: &FileCapability, subject: &str) -> ReadOnlyState {
    match capability {
        FileCapability::DomainEditable => ReadOnlyState::Editable,
        FileCapability::ReadOnlyRaw => ReadOnlyState::ReadOnly {
            reason: ReadOnlyReason::UnsupportedFormat {
                format: Some(subject.to_owned()),
            },
        },
        FileCapability::ProtectedAuxiliary | FileCapability::Excluded => ReadOnlyState::ReadOnly {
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
    }
}

/// Renders a narrow details body; the parent owns its Sheet and dismissal focus.
pub fn file_details_pane(
    state: Stored<AppState>,
    on_close: impl Fn() + 'static,
    labels: FileDetailsLabels,
) -> impl IntoElement {
    let workspace = use_context::<WorkspaceStore>();
    let preferences = PreferencesStore::for_state(state);
    let preview_open = signal(false);
    let snapshot = computed(move || {
        if let Some(workspace) = workspace {
            let _ = workspace.revision.get();
        }
        state.with(|state| snapshot_for(state, 512))
    });
    view()
        .test_id("file-details-content")
        .w_full()
        .min_w(px(0.0))
        .flex_col()
        .gap_3()
        .child(dynamic(move || {
            let _ = preferences.language.get();
            let Some(snapshot) = snapshot.get() else {
                return text(labels.no_file.clone())
                    .text_sm()
                    .text_color(colors::TEXT_MUTED)
                    .into_element();
            };
            let editor = state.with(|app| EditorLabels::new(&app.i18n));
            let read_only = snapshot.read_only_state();
            let read_only_labels = editor.readonly_labels();
            let capability = match snapshot.capability {
                FileCapability::DomainEditable => "files.badge_editable",
                FileCapability::ReadOnlyRaw => "files.badge_raw",
                FileCapability::ProtectedAuxiliary => "files.badge_auxiliary",
                FileCapability::UnknownFormat => "files.badge_unknown",
                FileCapability::DecodingFailed(_) => "files.badge_decode_failed",
                FileCapability::Excluded => "files.badge_excluded",
            };
            let digest = snapshot
                .sha256
                .as_bytes()
                .chunks(32)
                .map(|chunk| String::from_utf8_lossy(chunk))
                .collect::<Vec<_>>()
                .join("\n");
            let blocks = std::rc::Rc::new(snapshot.blocks);
            let block_rows = std::rc::Rc::clone(&blocks);
            let block_count = blocks.len();
            let integrity = [
                ("files.header_checksum", snapshot.header_valid),
                ("files.payload_checksum", snapshot.payload_valid),
            ];
            view()
                .w_full()
                .min_w(px(0.0))
                .flex_col()
                .gap_3()
                .child(
                    text(snapshot.relative_path)
                        .w_full()
                        .min_w(px(0.0))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(ui_readonly_state_with_localizer(
                    read_only,
                    read_only_labels,
                    Some(editor.localizer()),
                ))
                .child(
                    text(format!(
                        "{}: {}",
                        preferences.text("files.bytes_label"),
                        snapshot.byte_len
                    ))
                    .text_xs()
                    .font_family("monospace")
                    .text_color(colors::TEXT_MUTED),
                )
                .child(
                    text(format!(
                        "{}: {}",
                        preferences.text("files.capability_label"),
                        preferences.text(capability)
                    ))
                    .text_xs()
                    .text_color(colors::TEXT_MUTED),
                )
                .child(
                    text(format!(
                        "{}\n{digest}",
                        preferences.text("files.saved_digest")
                    ))
                    .text_xs()
                    .font_family("monospace")
                    .text_color(colors::TEXT_MUTED),
                )
                .child(
                    text(move || preferences.text("files.saved_integrity"))
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .children(integrity.into_iter().map(move |(label, valid)| {
                    text(move || {
                        format!(
                            "{}: {}",
                            preferences.text(label),
                            preferences.text(match valid {
                                Some(true) => "files.checksum_valid",
                                Some(false) => "files.checksum_invalid",
                                None => "files.checksum_unavailable",
                            })
                        )
                    })
                    .text_xs()
                    .text_color(match valid {
                        Some(true) => colors::STATUS_SUCCESS,
                        Some(false) => colors::STATUS_WARNING,
                        None => colors::TEXT_MUTED,
                    })
                }))
                .child(when(
                    move || block_count > 0,
                    move || {
                        let block_rows = std::rc::Rc::clone(&block_rows);
                        let keys = std::rc::Rc::clone(&blocks);
                        view()
                            .flex_col()
                            .gap_2()
                            .child(
                                text(move || preferences.text("files.payload_blocks"))
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD),
                            )
                            .child(
                                view().flex_none().h(px(layout::PREVIEW_LIST_HEIGHT)).child(
                                    ui_virtual_list(block_count, move |position| {
                                        let block_rows = std::rc::Rc::clone(&block_rows);
                                        dynamic(move || {
                                            let Some(block) = block_rows.get(position.index())
                                            else {
                                                return view();
                                            };
                                            view()
                                                .flex_col()
                                                .gap_1()
                                                .py_1()
                                                .child(
                                                    text(block.name.clone()).text_xs().truncate(),
                                                )
                                                .child(
                                                    text(format!(
                                                        "0x{:X} · {}",
                                                        block.offset, block.byte_len
                                                    ))
                                                    .text_xs()
                                                    .font_family("monospace")
                                                    .text_color(colors::TEXT_MUTED),
                                                )
                                        })
                                    })
                                    .keys(move || {
                                        keys.iter()
                                            .map(|block| (block.name.clone(), block.offset))
                                            .collect::<Vec<_>>()
                                    })
                                    .estimated_item_size(px(layout::RESTORE_ROW_HEIGHT))
                                    .test_id("file-details-blocks"),
                                ),
                            )
                    },
                ))
                .child(
                    view()
                        .test_id("file-details-preview-toggle")
                        .accessibility_state(move || AccessibilityState {
                            expanded: Some(preview_open.get()),
                            ..AccessibilityState::default()
                        })
                        .child(
                            ui_button(
                                move || preferences.text("files.binary_view"),
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                move || preview_open.set(!preview_open.get_untracked()),
                            )
                            .selected(preview_open),
                        ),
                )
                .child(when(
                    move || preview_open.get(),
                    move || {
                        text(snapshot.preview.clone())
                            .text_xs()
                            .font_family("monospace")
                            .text_color(colors::TEXT_PRIMARY)
                    },
                ))
                .into_element()
        }))
        .child(ui_button(
            move || preferences.text("files.details_close"),
            ButtonVariant::Ghost,
            ButtonSize::Sm,
            on_close,
        ))
}

/// Copy supplied by existing callers and the details composition root.
#[derive(Debug, Clone, PartialEq)]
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

fn format_hex_dump(data: &[u8]) -> String {
    data.chunks(8)
        .enumerate()
        .map(|(index, chunk)| {
            let hex = chunk
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<Vec<_>>()
                .join(" ");
            let ascii = chunk
                .iter()
                .map(|byte| {
                    if byte.is_ascii_graphic() || *byte == b' ' {
                        char::from(*byte)
                    } else {
                        '.'
                    }
                })
                .collect::<String>();
            format!("{:04X}  {hex:23}  {ascii}", index * 8)
        })
        .collect::<Vec<_>>()
        .join("\n")
}
