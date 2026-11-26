//! History restore guards and restore preview/confirmation pane.
//!
//! Restore replaces every managed file of the workspace with an immutable
//! historical snapshot and publishes a new restore version. Anything pending —
//! drafts in any file or semantic differences — blocks the action; the pane
//! points at Pending Changes instead of silently saving or discarding.

use nsh_core::prelude::*;

use crate::application::history::{VersionId, VersionRecord};

use crate::state::history::HistorySubMode;
use crate::state::{ActiveView, AppState, FeedbackStore, PreferencesStore};
use crate::theme::{colors, layout};
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, card_panel,
    icon_alert_triangle, ui_alert_dialog, ui_badge, ui_button, ui_virtual_list,
};

use super::list::{short_hex, source_locale_key};

/// Preconditions collected before a full-directory restore is allowed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RestoreGuard {
    pub workspace_dirty: bool,
    pub draft_count: usize,
    pub pending_count: usize,
    pub busy: bool,
}

impl RestoreGuard {
    /// A draft in any file blocks restore, even when the selected file is clean.
    #[must_use]
    pub fn blocks_restore(&self) -> bool {
        self.workspace_dirty || self.draft_count > 0 || self.pending_count > 0 || self.busy
    }

    pub fn rejection_reason(&self) -> Option<RestoreBlockedReason> {
        if self.busy {
            Some(RestoreBlockedReason::Busy)
        } else if self.draft_count > 0 {
            Some(RestoreBlockedReason::Drafts)
        } else if self.pending_count > 0 || self.workspace_dirty {
            Some(RestoreBlockedReason::PendingChanges)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RestoreBlockedReason {
    Busy,
    Drafts,
    PendingChanges,
}

/// Stable identity of the version a restore confirmation would affect.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RestoreTarget {
    pub version_id: VersionId,
    pub display_number: u32,
    pub file_count: usize,
}

/// How one current file relates to the target version.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RestoreFileAction {
    Create,
    Replace,
    Preserve,
    Remove,
}

impl RestoreFileAction {
    /// Locale key naming this action in the preview.
    #[must_use]
    pub fn locale_key(self) -> &'static str {
        match self {
            Self::Create => "history.restore_action_create",
            Self::Replace => "history.restore_action_replace",
            Self::Preserve => "history.restore_action_preserve",
            Self::Remove => "history.restore_action_remove",
        }
    }

    /// Badge tone for this action.
    #[must_use]
    pub fn badge_variant(self) -> BadgeVariant {
        match self {
            Self::Create => BadgeVariant::Success,
            Self::Replace => BadgeVariant::Warning,
            Self::Preserve => BadgeVariant::Default,
            Self::Remove => BadgeVariant::Danger,
        }
    }
}

/// One file row of the restore preview.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RestoreFilePreview {
    pub display_path: String,
    pub action: RestoreFileAction,
}

/// Full preview of the directory-wide effect of restoring one version.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RestorePreviewModel {
    pub target: RestoreTarget,
    pub files: Vec<RestoreFilePreview>,
}

impl RestorePreviewModel {
    /// Number of files this restore would create, replace, preserve or remove.
    #[must_use]
    pub fn count(&self, action: RestoreFileAction) -> usize {
        self.files
            .iter()
            .filter(|file| file.action == action)
            .count()
    }
}

/// Computes the restore preview from the target version and the current documents.
///
/// Files the version records replace or preserve; current files absent from the
/// version are removed. Excluded entries never appear in a version, so they are
/// untouched by the preview.
#[must_use]
pub fn restore_preview(state: &AppState, version: &VersionRecord) -> RestorePreviewModel {
    let mut files = Vec::new();
    for entry in &version.files {
        let current = state.workspace().and_then(|session| {
            session
                .documents()
                .iter()
                .find(|document| document.entry().path_key == entry.path_key)
        });
        let action = match current {
            Some(document) if document.entry().content_sha256 == entry.content_sha256 => {
                RestoreFileAction::Preserve
            }
            Some(_) => RestoreFileAction::Replace,
            None => RestoreFileAction::Create,
        };
        files.push(RestoreFilePreview {
            display_path: entry.display_path.clone(),
            action,
        });
    }
    if let Some(session) = state.workspace() {
        for document in session.documents() {
            if !version
                .files
                .iter()
                .any(|entry| entry.path_key == document.entry().path_key)
            {
                files.push(RestoreFilePreview {
                    display_path: document.entry().display_path.clone(),
                    action: RestoreFileAction::Remove,
                });
            }
        }
    }
    RestorePreviewModel {
        target: RestoreTarget {
            version_id: version.version_id,
            display_number: version.display_number,
            file_count: version.files.len(),
        },
        files,
    }
}

pub fn history_restore_pane(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    sub_mode: Signal<HistorySubMode>,
    active_view: Signal<ActiveView>,
    is_dirty: Signal<bool>,
    file_revision: Signal<u64>,
    drafts_revision: Signal<u64>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let revision = signal(0u64);
    let busy = signal(false);
    let confirm_open = signal(false);
    let restore_target = signal(None::<RestoreTarget>);

    let header = view()
        .flex_row()
        .items_center()
        .justify_between()
        .child(
            view()
                .flex_col()
                .gap_1()
                .child(
                    text(move || preferences.text("history.restore_title"))
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors::TEXT_HEADING),
                )
                .child(
                    text(move || preferences.text("history.restore_desc"))
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                ),
        )
        .child(view().flex_row().items_center().gap_2().child(ui_button(
            move || preferences.text("action.cancel"),
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || {
                sub_mode.set(HistorySubMode::List);
            },
        )));

    let warning_banner = view()
        .flex_row()
        .items_center()
        .gap_2()
        .p_3()
        .rounded_md()
        .bg(colors::BG_CARD_SUBTLE)
        .border_1()
        .border_color(colors::BORDER_DEFAULT)
        .text_color(colors::STATUS_WARNING)
        .child(icon_alert_triangle(16.0))
        .child(
            text(move || preferences.text("history.restore_warning"))
                .text_xs()
                .text_color(colors::STATUS_WARNING),
        );

    view()
        .flex_1()
        .min_h(px(0.0))
        .flex_col()
        .gap_4()
        .child(header)
        .child(warning_banner)
        .child(ui_alert_dialog(
            confirm_open,
            move || {
                let target = restore_target.get();
                ConfirmDialogProps::localized(
                    state.with(|app| app.t("history.restore_title")),
                    state.with(|app| app.t("history.restore_warning")),
                    DialogVariant::Danger,
                    state
                        .with(|app| app.t("history.restore_to_version"))
                        .replace(
                            "{version}",
                            &target.map_or(0, |target| target.display_number).to_string(),
                        ),
                    |key| state.with(|app| app.t(key)),
                )
            },
            move || {
                let Some(target) = restore_target.get_untracked() else {
                    return;
                };
                busy.set(true);
                let result = state.with(|app| app.restore_version(target.version_id));
                busy.set(false);
                match result {
                    Ok(record) => {
                        let message = state
                            .with(|app| app.t("history.restore_succeeded"))
                            .replace("{version}", &record.display_number.to_string());
                        state.with(|app| {
                            app.history_view.selected_version_id = Some(record.version_id)
                        });
                        feedback.success(message);
                        is_dirty.set(state.with(|app| app.is_dirty()));
                        file_revision.update(|revision| *revision = revision.wrapping_add(1));
                        drafts_revision.update(|revision| *revision = revision.wrapping_add(1));
                        sub_mode.set(HistorySubMode::List);
                    }
                    Err(error) => {
                        tracing::warn!(%error, "restore history version failed");
                        feedback.error(state.with(|app| app.t("history.restore_failed")));
                    }
                }
            },
            || {},
        ))
        .child(dynamic(move || {
            preferences.language.get();
            let _ = revision.get();
            let _ = is_dirty.get();
            let _ = file_revision.get();
            let _ = drafts_revision.get();

            let guard = state.with(|s| {
                let session = s.workspace();
                RestoreGuard {
                    workspace_dirty: s.is_dirty(),
                    draft_count: s.drafts.len(),
                    pending_count: session
                        .map(|session| session.compute_pending_changes().len())
                        .unwrap_or(0),
                    busy: s.busy_operation.get().is_some() || busy.get(),
                }
            });

            let (versions, selected) = state.with(|s| {
                (
                    s.history_view.versions.clone(),
                    s.history_view.selected_version_id,
                )
            });
            let target_version = selected.and_then(|selected| {
                versions
                    .iter()
                    .find(|version| version.version_id == selected)
                    .cloned()
            });

            if let Some(reason) = guard.rejection_reason() {
                let (title, desc) = match reason {
                    RestoreBlockedReason::Busy => (
                        state.with(|s| s.t("history.restore_title")),
                        state.with(|s| s.t("status.operation_busy")),
                    ),
                    RestoreBlockedReason::Drafts | RestoreBlockedReason::PendingChanges => (
                        state.with(|s| s.t("history.restore_blocked_title")),
                        state.with(|s| s.t("history.restore_blocked_dirty")),
                    ),
                };
                let mut body = view().flex_col().gap_2().p_2().child(
                    view()
                        .flex_row()
                        .gap_3()
                        .child(ui_badge(
                            format!(
                                "{} {}",
                                state.with(|s| s.t("pending.summary_drafts")),
                                guard.draft_count
                            ),
                            BadgeVariant::Warning,
                        ))
                        .child(ui_badge(
                            format!(
                                "{} {}",
                                state.with(|s| s.t("pending.summary_fields")),
                                guard.pending_count
                            ),
                            BadgeVariant::Warning,
                        )),
                );
                if !matches!(reason, RestoreBlockedReason::Busy) {
                    body = body.child(ui_button(
                        state.with(|s| s.t("history.go_to_pending")),
                        ButtonVariant::Secondary,
                        ButtonSize::Sm,
                        move || {
                            active_view.set(ActiveView::PendingChanges);
                        },
                    ));
                }
                return card_panel(title, Some(desc), body).into_element();
            }

            let Some(version) = target_version else {
                return card_panel(
                    state.with(|s| s.t("history.no_version_selected")),
                    Some(state.with(|s| s.t("history.select_version"))),
                    view().flex_col().gap_2().p_2().child(ui_button(
                        state.with(|app| app.t("history.select_version")),
                        ButtonVariant::Secondary,
                        ButtonSize::Sm,
                        move || sub_mode.set(HistorySubMode::List),
                    )),
                )
                .into_element();
            };

            let preview = state.with(|s| restore_preview(s, &version));
            let path_of = |action: RestoreFileAction| {
                preview
                    .files
                    .iter()
                    .filter(|file| file.action == action)
                    .map(|file| file.display_path.clone())
                    .collect::<Vec<_>>()
            };
            let preview_files = std::rc::Rc::new(preview.files.clone());
            let row_files = std::rc::Rc::clone(&preview_files);
            let preview_rows = ui_virtual_list(preview_files.len(), move |position| {
                let row_files = std::rc::Rc::clone(&row_files);
                dynamic(move || {
                    let Some(file) = row_files.get(position.index()) else {
                        return view().into_element();
                    };
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            text(file.display_path.clone())
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .text_xs()
                                .text_color(colors::TEXT_PRIMARY),
                        )
                        .child(ui_badge(
                            state.with(|s| s.t(file.action.locale_key())),
                            file.action.badge_variant(),
                        ))
                        .into_element()
                })
            })
            .keys(move || {
                preview_files
                    .iter()
                    .map(|file| file.display_path.clone())
                    .collect::<Vec<_>>()
            })
            .estimated_item_size(px(layout::RESTORE_ROW_HEIGHT))
            .test_id("history-restore-rows");

            let summary = state.with(|s| {
                format!(
                    "{} {} · {} {} · {} {} · {} {}",
                    s.t("history.restore_action_create"),
                    preview.count(RestoreFileAction::Create),
                    s.t("history.restore_action_replace"),
                    preview.count(RestoreFileAction::Replace),
                    s.t("history.restore_action_preserve"),
                    preview.count(RestoreFileAction::Preserve),
                    s.t("history.restore_action_remove"),
                    preview.count(RestoreFileAction::Remove),
                )
            });

            let target_label = format!(
                "{} #{} · {} · {}",
                state.with(|s| s.t("history.target")),
                version.display_number,
                state.with(|s| s.t(source_locale_key(version.source_kind))),
                state.with(|s| s
                    .t("history.file_count")
                    .replace("{count}", &version.files.len().to_string()))
            );

            let version_id = version.version_id;
            let display_number = version.display_number;

            card_panel(
                target_label,
                None::<String>,
                view()
                    .flex_col()
                    .gap_3()
                    .p_2()
                    .child(text(summary).text_xs().text_color(colors::TEXT_SECONDARY))
                    .child(summary_rows(
                        preview_rows,
                        path_of(RestoreFileAction::Remove),
                    ))
                    .child(
                        text(move || preferences.text("history.restore_creates_version"))
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                    )
                    .child(
                        text(format!(
                            "{}: #{} · {}…",
                            state.with(|s| s.t("history.manifest_label")),
                            display_number,
                            short_hex(&version.manifest_hash)
                        ))
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                    )
                    .child(
                        view().flex_row().justify_end().child(
                            ui_button(
                                move || {
                                    preferences
                                        .text("history.restore_to_version")
                                        .replace("{version}", &display_number.to_string())
                                },
                                ButtonVariant::Danger,
                                ButtonSize::Sm,
                                move || {
                                    restore_target.set(Some(RestoreTarget {
                                        version_id,
                                        display_number,
                                        file_count: preview.target.file_count,
                                    }));
                                    confirm_open.set(true);
                                },
                            )
                            .disabled(move || busy.get()),
                        ),
                    ),
            )
            .into_element()
        }))
}

/// Renders the preview rows plus the removable-file notice.
fn summary_rows(rows: impl IntoElement + 'static, removed: Vec<String>) -> impl IntoElement {
    let mut col = view().flex_col().gap_2().child(
        view()
            .flex_none()
            .h(px(layout::PREVIEW_LIST_HEIGHT))
            .child(rows),
    );
    if !removed.is_empty() {
        col = col.child(
            text(removed.join(" · "))
                .text_xs()
                .text_color(colors::STATUS_WARNING),
        );
    }
    col
}
