//! History version list model and disabled production surface.
//!
//! The production path renders only the typed WP02 port request. It does not
//! read `HistoryRepository`, list versions, prepare export/delete jobs, or run
//! any history I/O until the facade query/command port is registered.

use nsh_core::prelude::*;

use fefw_core::infra::history::version::{VersionId, VersionRecord, VersionSourceKind};

use crate::state::AppState;
use crate::state::history::HistorySubMode;
use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, card_panel, search_input_box_with_change, ui_button};

/// A visibly disabled action whose reason is the typed port request.
pub fn disabled_action(
    label: impl IntoReactive<SharedString> + 'static,
    variant: ButtonVariant,
    size: ButtonSize,
) -> impl IntoElement {
    ui_button(label, variant, size, || {}).disabled(true)
}

/// Identity of a history list request, independent of display number or list position.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HistoryListRequest {
    pub workspace_id: u64,
    pub generation: u64,
}

/// Cached list input accepted only from a facade response with the same identity.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct HistoryListSnapshot {
    pub request: Option<HistoryListRequest>,
    pub versions: Vec<VersionRecord>,
}

/// Replaces the visible list only when the callback still belongs to this request.
#[must_use]
pub fn apply_history_list_snapshot(
    expected: &HistoryListRequest,
    snapshot: HistoryListSnapshot,
) -> Option<HistoryListSnapshot> {
    let request = snapshot.request?;
    let binding = HistoryCallbackBinding {
        workspace_id: expected.workspace_id,
        generation: expected.generation,
    };
    accept_history_callback(&binding, &request, &snapshot.versions).then_some(snapshot)
}

/// Deletion scope shown to the user before confirmation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HistoryDeleteTarget {
    pub version_id: VersionId,
    pub display_number: u32,
}

/// Why a history action is unavailable in the current W1 facade.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HistoryPortMissing {
    List,
    Compare,
    Restore,
    Export,
    Delete,
}

impl HistoryPortMissing {
    pub fn request(self) -> &'static str {
        match self {
            Self::List => "WP02: expose WorkspaceApplication::list_versions()",
            Self::Compare => "WP02: expose WorkspaceApplication::compare_versions(left, right)",
            Self::Restore => {
                "WP02: expose WorkspaceApplication::restore_guard() and restore_preview(version_id)"
            }
            Self::Export => "WP02: expose WorkspaceApplication::export_preview(version_id)",
            Self::Delete => {
                "WP02: expose WorkspaceApplication::delete_guard(version_id) and delete_version(version_id)"
            }
        }
    }
}

/// Owning generation captured with an asynchronous history list callback.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HistoryCallbackBinding {
    pub workspace_id: u64,
    pub generation: u64,
}

/// Drops stale callbacks from a previously opened workspace or refreshed catalog.
#[must_use]
pub fn accept_history_callback(
    expected: &HistoryCallbackBinding,
    result: &HistoryListRequest,
    versions: &[VersionRecord],
) -> bool {
    expected.workspace_id == result.workspace_id
        && expected.generation == result.generation
        && versions
            .iter()
            .all(|version| version.workspace_id.0 == expected.workspace_id)
}

/// Builds a delete target from a concrete version identity, never a row index.
#[must_use]
pub fn delete_target(version: &VersionRecord) -> HistoryDeleteTarget {
    HistoryDeleteTarget {
        version_id: version.version_id,
        display_number: version.display_number,
    }
}

/// Confirms a delete only while its stable id and display number still match.
#[must_use]
pub fn delete_target_matches(target: &HistoryDeleteTarget, version: &VersionRecord) -> bool {
    target.version_id == version.version_id && target.display_number == version.display_number
}

/// Initial baseline and current version stay protected from history deletion.
#[must_use]
pub fn version_delete_protected(version: &VersionRecord, is_current: bool) -> bool {
    is_current || version.source_kind == VersionSourceKind::InitialBaseline
}

/// Chooses the pair of historical VersionIds for a compare request.
#[must_use]
pub fn historical_compare_pair(
    versions: &[VersionRecord],
    selected: VersionId,
) -> Option<(VersionId, VersionId)> {
    if versions.len() < 2 || !versions.iter().any(|v| v.version_id == selected) {
        return None;
    }
    let left = versions
        .iter()
        .find(|version| version.version_id != selected)?;
    Some((left.version_id, selected))
}

pub fn history_list_pane(
    state: Stored<AppState>,
    _status_text: Signal<Option<(String, bool)>>,
    _sub_mode: Signal<HistorySubMode>,
    search_text: Signal<String>,
    sort_desc: Signal<bool>,
) -> impl IntoElement {
    let revision = signal(state.with(|s| s.history_view.catalog_revision));
    let bump = move || revision.update(|value| *value = value.wrapping_add(1));
    let port_request = HistoryPortMissing::List.request();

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
                .child(disabled_action(
                    move || {
                        if sort_desc.get() {
                            state.with(|s| s.t("history.sort_newest"))
                        } else {
                            state.with(|s| s.t("history.sort_oldest"))
                        }
                    },
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                )),
        )
        .child(card_panel(
            state.with(|s| s.t("history.catalog_title")),
            Some(state.with(|s| s.t("history.action_failed"))),
            view()
                .flex_col()
                .gap(px(8.0))
                .p(px(8.0))
                .child(
                    text(port_request.to_string())
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .gap(px(6.0))
                        .child(disabled_action(
                            state.with(|s| s.t("history.compare")),
                            ButtonVariant::Ghost,
                            ButtonSize::Sm,
                        ))
                        .child(disabled_action(
                            state.with(|s| s.t("history.restore")),
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                        ))
                        .child(disabled_action(
                            state.with(|s| s.t("history.export")),
                            ButtonVariant::Ghost,
                            ButtonSize::Sm,
                        ))
                        .child(disabled_action(
                            state.with(|s| s.t("history.delete")),
                            ButtonVariant::DangerGhost,
                            ButtonSize::Sm,
                        )),
                ),
        ))
}
