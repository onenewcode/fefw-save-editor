//! Pending changes review and scoped discard view.

use nsh_core::prelude::*;

use crate::application::workspace::WorkspaceSession;
use crate::application::workspace::changes::{
    DiscardPreview, DiscardScope, PendingChangeSet, PendingDiff,
};
use crate::application::workspace::identity::{FieldId, OpaqueRecordId};
use crate::application::workspace::read_model::WorkspaceBinding;
use crate::application::workspace::{FileId, FolderGeneration, SessionId};

use crate::state::{ActiveView, AppState};
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, card_panel,
    confirm_dialog, ui_badge, ui_button,
};

const WHOLE_FILE_FIELD: &str = "document.content";

/// Stable identity for one pending-diff row, independent of locale or list position.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PendingRowKey {
    pub file_id: u64,
    pub record_id: Option<u64>,
    pub field_id: String,
}

/// Scope proposed for one pending-diff row.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PendingDiscardScope {
    Field(PendingRowKey),
    File(u64),
    Unsupported,
}

/// A pending diff grouped under its owning file, with a conservative discard scope.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PendingRow {
    pub key: PendingRowKey,
    pub diff: PendingDiff,
    pub scope: PendingDiscardScope,
    pub whole_file_fallback: bool,
}

/// One file group in the changes review, keeping duplicate record identities separate.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PendingFileGroup {
    pub file_id: u64,
    pub display_path: String,
    pub rows: Vec<PendingRow>,
}

/// Directory-wide review snapshot: settled diffs and unsettled drafts stay separate.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct PendingReview {
    pub files: Vec<PendingFileGroup>,
    pub draft_count: usize,
}

/// A draft row has its own identity and is never represented as a domain diff.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PendingDraftRow {
    pub key: String,
    pub label: String,
    pub raw_text: String,
    pub invalid: bool,
    pub owner: String,
    /// Owning document recorded by the draft, so the row can navigate to its field.
    pub file_id: Option<FileId>,
    /// Normalized field identity, kept so the row can locate the owning control.
    pub field_id: FieldId,
    /// Owning stable record identity for unit-scoped drafts.
    pub record_id: Option<OpaqueRecordId>,
}

/// Captures one directory-wide review from the app state without mutating it.
#[must_use]
pub fn project_pending_review(state: &AppState) -> PendingReview {
    let files = state
        .session
        .as_ref()
        .map(|session| group_pending_changes(&session.compute_pending_changes()))
        .unwrap_or_default();
    PendingReview {
        files,
        draft_count: state.drafts.drafts.len(),
    }
}

/// A discard confirmation bound to the exact session/revision that produced it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PendingDiscardConfirmation {
    pub session_id: SessionId,
    pub folder_generation: FolderGeneration,
    pub session_revision: u64,
    pub scope: DiscardScope,
    pub preview: DiscardPreview,
}

impl PendingRowKey {
    pub fn from_diff(diff: &PendingDiff) -> Self {
        Self {
            file_id: diff.file_id.0,
            record_id: diff.record_id.map(|record| record.0),
            field_id: diff.field_id.as_str().to_string(),
        }
    }
}

/// Groups a pending set without merging duplicate record identities.
///
/// Semantic field diffs expose a field scope; the whole-file fallback is tagged
/// explicitly and can only be discarded as a file. Unknown granular fields do
/// not expand to a larger scope.
#[must_use]
pub fn group_pending_changes(changes: &PendingChangeSet) -> Vec<PendingFileGroup> {
    let mut grouped: std::collections::BTreeMap<u64, PendingFileGroup> =
        std::collections::BTreeMap::new();
    for diff in &changes.diffs {
        let file_id = diff.file_id.0;
        let key = PendingRowKey::from_diff(diff);
        let whole_file_fallback = diff.field_id.as_str() == WHOLE_FILE_FIELD;
        let scope = match diff.field_id.as_str() {
            "document.content" => PendingDiscardScope::File(file_id),
            "economy.gold"
            | "economy.renown"
            | "economy.karma"
            | "settings.difficulty"
            | "settings.mode"
            | "settings.playthrough" => PendingDiscardScope::Field(key.clone()),
            field if field.starts_with("unit.") && diff.record_id.is_some() => {
                PendingDiscardScope::Field(key.clone())
            }
            field if field.starts_with("support.points.") => {
                PendingDiscardScope::Field(key.clone())
            }
            _ => PendingDiscardScope::Unsupported,
        };
        let group = grouped.entry(file_id).or_insert_with(|| PendingFileGroup {
            file_id,
            display_path: diff.path_key.display_path(),
            rows: Vec::new(),
        });
        group.rows.push(PendingRow {
            key,
            diff: diff.clone(),
            scope,
            whole_file_fallback,
        });
    }
    grouped.into_values().collect()
}

/// Returns true when a row did not yield an applicable minimal scope.
#[must_use]
pub fn discard_scope_unavailable(scope: &PendingDiscardScope) -> bool {
    matches!(scope, PendingDiscardScope::Unsupported)
}

/// Checks every identity component needed to accept a discard confirmation.
#[must_use]
pub fn preview_matches_binding(binding: &WorkspaceBinding, preview: &DiscardPreview) -> bool {
    binding.session_id() == preview.session_id
        && binding.folder_generation() == preview.folder_generation
        && binding.session_revision() == preview.session_revision
}

/// Captures the identities exposed by the current session.
///
/// The binding is constructed by the session itself so an adapter cannot forge or
/// partially copy the identity a guarded discard is checked against.
#[must_use]
pub fn preview_binding(session: &WorkspaceSession) -> WorkspaceBinding {
    session.binding()
}

/// Captures a confirmation only when the preview matches the current binding.
pub fn bind_discard_confirmation(
    binding: &WorkspaceBinding,
    preview: DiscardPreview,
) -> Result<PendingDiscardConfirmation, Box<DiscardPreview>> {
    if !preview_matches_binding(binding, &preview) {
        return Err(Box::new(preview));
    }
    Ok(PendingDiscardConfirmation {
        session_id: preview.session_id,
        folder_generation: preview.folder_generation,
        session_revision: preview.session_revision,
        scope: preview.scope.clone(),
        preview,
    })
}

/// Revalidates and applies a bound discard; stale previews are refused without mutation.
///
/// The confirmation is only accepted when the session identity, folder generation,
/// session revision and the fresh preview all still match the captured values.
pub fn confirm_bound_discard(
    current_binding: &WorkspaceBinding,
    confirmation: &PendingDiscardConfirmation,
    fresh_preview: &DiscardPreview,
) -> bool {
    current_binding.session_id() == confirmation.session_id
        && current_binding.folder_generation() == confirmation.folder_generation
        && current_binding.session_revision() == confirmation.session_revision
        && confirmation.scope == confirmation.preview.scope
        && *fresh_preview == confirmation.preview
}

/// Converts a field row scope back to the core discard scope, without widening it.
#[must_use]
pub fn field_scope(row: &PendingRow) -> Option<DiscardScope> {
    let PendingDiscardScope::Field(key) = &row.scope else {
        return None;
    };
    Some(DiscardScope::Field {
        file_id: FileId(key.file_id),
        field_id: FieldId::new(key.field_id.clone()),
        record_id: key.record_id.map(OpaqueRecordId),
    })
}

/// Localized field name for a draft row, falling back to the stable field id.
fn draft_field_label(state: &AppState, field_id: &str) -> String {
    /// Gained-stat suffixes as they appear in drafts and in domain diffs.
    const STAT_LABELS: [(&str, &str); 9] = [
        ("hp_gained", "stats.hp"),
        ("str", "stats.str"),
        ("mag", "stats.mag"),
        ("dex", "stats.dex"),
        ("spd", "stats.spd"),
        ("lck", "stats.lck"),
        ("def", "stats.def"),
        ("res", "stats.res"),
        ("cha", "stats.cha"),
    ];
    /// Mastery disciplines in their stable binary order.
    const DISCIPLINES: [(&str, &str); 13] = [
        ("swords", "masteries.swords"),
        ("lances", "masteries.lances"),
        ("axes", "masteries.axes"),
        ("bows", "masteries.bows"),
        ("brawling", "masteries.brawling"),
        ("reason", "masteries.reason"),
        ("faith", "masteries.faith"),
        ("authority", "masteries.authority"),
        ("armor", "masteries.armor"),
        ("riding", "masteries.riding"),
        ("flying", "masteries.flying"),
        ("infantry", "masteries.infantry"),
        ("tactics", "masteries.tactics"),
    ];
    for prefix in ["unit.stat.", "unit.stats."] {
        if let Some(rest) = field_id.strip_prefix(prefix)
            && let Some((_, key)) = STAT_LABELS.iter().find(|(suffix, _)| *suffix == rest)
        {
            return state.t(key);
        }
    }
    if let Some(rest) = field_id.strip_prefix("unit.mastery.") {
        let found = if let Ok(index) = rest.parse::<usize>() {
            DISCIPLINES.get(index).map(|(_, key)| *key)
        } else {
            DISCIPLINES
                .iter()
                .find(|(discipline, _)| *discipline == rest)
                .map(|(_, key)| *key)
        };
        if let Some(key) = found {
            return state.t(key);
        }
    }
    if field_id.starts_with("support.points.") {
        return state.t("supports.col_points");
    }
    if let Some(rest) = field_id.strip_prefix("convoy.")
        && rest.starts_with("slot.")
    {
        return state.t("convoy.col_qty");
    }
    if let Some(name) = field_id.strip_prefix("settings.") {
        return match name {
            "difficulty" => state.t("economy.difficulty"),
            "mode" => state.t("economy.mode"),
            "playthrough" => state.t("economy.playthrough"),
            _ => field_id.to_string(),
        };
    }
    match field_id {
        "economy.gold" => state.t("economy.gold"),
        "economy.renown" => state.t("economy.renown"),
        "economy.karma" => state.t("economy.karma"),
        "unit.level" => state.t("units.level"),
        "unit.exp" => state.t("units.mastery_exp"),
        "unit.hp" | "unit.hp.current" => state.t("units.current_hp"),
        "unit.person" => state.t("units.pid"),
        "unit.class" => state.t("units.active_class"),
        _ => field_id.to_string(),
    }
}

/// Identity for a draft row: unit roster location or support bond title.
fn draft_location(
    state: &AppState,
    field_id: &str,
    record_id: Option<OpaqueRecordId>,
) -> Option<String> {
    if let Some(hash) = field_id.strip_prefix("support.points.")
        && let Ok(hash) = u32::from_str_radix(hash, 16)
        && let Some(title) = crate::views::supports::support_pair_title(state, hash)
    {
        return Some(format!("{} · {title}", state.t("supports.title")));
    }
    if let Some(rest) = field_id.strip_prefix("convoy.")
        && let Some(rest) = rest.strip_prefix("slot.")
        && let Some(index) = rest.strip_suffix(".qty")
        && let Ok(index) = index.parse::<usize>()
        && let Some(name) = crate::views::convoy::convoy_slot_title(state, index)
    {
        return Some(format!(
            "{} #{} · {name}",
            state.t("convoy.col_slot"),
            index + 1
        ));
    }
    draft_unit_location(state, record_id)
}

/// Roster label for the record that owns a draft, so same-field drafts stay distinguishable.
fn draft_unit_location(state: &AppState, record_id: Option<OpaqueRecordId>) -> Option<String> {
    let record_id = record_id?;
    let save = state.save_file.as_ref()?;
    for index in 0..save.unit_count() {
        if state.unit_record_id(index) == Some(record_id) {
            let unit = save.unit_at(index).ok()?;
            let name = state.unit_name(unit.person_id, Some(index));
            return Some(format!("#{:02} {name}", index + 1));
        }
    }
    None
}

pub fn pending_changes_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    _active_view: Signal<ActiveView>,
    drafts_revision: Signal<u64>,
    file_revision: Signal<u64>,
) -> impl IntoElement {
    let changes_revision = signal(0usize);
    let locate_label = state.with(|s| s.t("pending.locate"));
    let confirm_discard_all = signal(false);
    let confirm_discard_file = signal(false);
    let discard_file_target = signal(None::<FileId>);
    let discard_all_dialog_title = state.with(|s| s.t("pending.discard_all_dialog_title"));
    let discard_all_dialog_desc = state.with(|s| s.t("pending.discard_all_dialog_desc"));
    let discard_file_dialog_title = state.with(|s| s.t("pending.discard_file_dialog_title"));
    let discard_file_dialog_desc = state.with(|s| s.t("pending.discard_file_dialog_desc"));
    let cancel_label = state.with(|s| s.t("action.cancel"));
    let warning_label = state.with(|s| s.t("dialog.warning"));
    let (
        title,
        no_workspace,
        discard_all,
        empty_title,
        empty_desc,
        summary_fields,
        summary_files,
        summary_drafts,
        baseline_label,
        modified_label,
        discard_field,
        modified_fields,
        discard_file,
        unsettled_title,
        unsettled_desc,
        draft_badge,
        draft_invalid_badge,
        discard_draft,
        draft_discarded,
    ) = state.with(|s| {
        (
            s.t("pending.title"),
            s.t("pending.no_workspace"),
            s.t("pending.discard_all"),
            s.t("pending.empty_title"),
            s.t("pending.empty_desc"),
            s.t("pending.summary_fields"),
            s.t("pending.summary_files"),
            s.t("pending.summary_drafts"),
            s.t("pending.baseline"),
            s.t("pending.modified"),
            s.t("pending.discard_field"),
            s.t("pending.modified_fields"),
            s.t("pending.discard_file"),
            s.t("pending.unsettled_title"),
            s.t("pending.unsettled_desc"),
            s.t("pending.draft_badge"),
            s.t("pending.draft_invalid_badge"),
            s.t("pending.discard_draft"),
            s.t("pending.draft_discarded"),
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
                                let _ = is_dirty.get();
                                let _ = drafts_revision.get();
                                let _ = file_revision.get();
                                state.with(|s| {
                                    if s.session.is_some() {
                                        let review = project_pending_review(s);
                                        let field_count: usize = review
                                            .files
                                            .iter()
                                            .flat_map(|file| file.rows.iter())
                                            .count();
                                        let file_count = review.files.len();
                                        format!(
                                            "{summary_fields}: {} · {summary_files}: {} · \
                                             {summary_drafts}: {}",
                                            field_count, file_count, review.draft_count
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
                .child(dynamic(move || {
                    let _ = changes_revision.get();
                    let _ = drafts_revision.get();
                    let _ = file_revision.get();
                    let workspace_has_pending = state.with(|s| {
                        let changes = s
                            .session
                            .as_ref()
                            .is_some_and(|session| !session.compute_pending_changes().is_empty());
                        let drafts = !s.drafts.drafts.is_empty();
                        changes || drafts
                    });
                    if !workspace_has_pending {
                        // Nothing to save or discard: the actions stay absent instead of
                        // offering an enabled destructive action for an empty state.
                        return view().flex_row();
                    }
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        // Discard All
                        .child(ui_button(
                            discard_all.clone(),
                            ButtonVariant::DangerGhost,
                            ButtonSize::Sm,
                            move || confirm_discard_all.set(true),
                        ))
                })),
        )
        .child(confirm_dialog(
            confirm_discard_all,
            {
                let title = discard_all_dialog_title.clone();
                let desc = discard_all_dialog_desc.clone();
                let confirm_text = state.with(|s| s.t("pending.discard_all_confirm"));
                let cancel_text = cancel_label.clone();
                let badge_text = warning_label.clone();
                move || {
                    let (fields, files, drafts) = state.with(|s| {
                        let review = project_pending_review(s);
                        let fields: usize = review.files.iter().map(|file| file.rows.len()).sum();
                        (fields, review.files.len(), review.draft_count)
                    });
                    ConfirmDialogProps {
                        title: title.clone(),
                        message: desc
                            .replace("{fields}", &fields.to_string())
                            .replace("{files}", &files.to_string())
                            .replace("{drafts}", &drafts.to_string()),
                        variant: DialogVariant::Danger,
                        badge_text: badge_text.clone(),
                        confirm_text: confirm_text.clone(),
                        cancel_text: cancel_text.clone(),
                    }
                }
            },
            move || {
                let (message, dirty) = state.with(|s| {
                    s.discard_scope(DiscardScope::Workspace);
                    (s.status_message.clone().unwrap_or_default(), s.is_dirty())
                });
                status_text.set(Some(message));
                is_dirty.set(dirty);
                changes_revision.update(|value| {
                    *value = value.wrapping_add(1);
                });
                drafts_revision.update(|value| {
                    *value = value.wrapping_add(1);
                });
            },
            move || confirm_discard_all.set(false),
        ))
        .child(confirm_dialog(
            confirm_discard_file,
            {
                let title = discard_file_dialog_title.clone();
                let desc = discard_file_dialog_desc.clone();
                let confirm_text = state.with(|s| s.t("pending.discard_file_confirm"));
                let cancel_text = cancel_label.clone();
                let badge_text = warning_label.clone();
                move || {
                    let target = discard_file_target.get();
                    let (fields, drafts, path) = state.with(|s| {
                        let review = project_pending_review(s);
                        let group = target.and_then(|file_id| {
                            review.files.iter().find(|file| file.file_id == file_id.0)
                        });
                        let drafts = s
                            .drafts
                            .drafts
                            .values()
                            .filter(|draft| draft.file_id == target)
                            .count();
                        (
                            group.map_or(0, |group| group.rows.len()),
                            drafts,
                            group
                                .map(|group| group.display_path.clone())
                                .unwrap_or_default(),
                        )
                    });
                    ConfirmDialogProps {
                        title: title.clone(),
                        message: desc
                            .replace("{fields}", &fields.to_string())
                            .replace("{drafts}", &drafts.to_string())
                            .replace("{path}", &path),
                        variant: DialogVariant::Danger,
                        badge_text: badge_text.clone(),
                        confirm_text: confirm_text.clone(),
                        cancel_text: cancel_text.clone(),
                    }
                }
            },
            move || {
                let Some(file_id) = discard_file_target.get_untracked() else {
                    return;
                };
                let (message, dirty) = state.with(|s| {
                    s.discard_scope(DiscardScope::Document { file_id });
                    let message = s
                        .status_message
                        .clone()
                        .unwrap_or_else(|| (String::new(), false));
                    (message, s.is_dirty())
                });
                status_text.set(Some(message));
                is_dirty.set(dirty);
                changes_revision.update(|value| {
                    *value = value.wrapping_add(1);
                });
                drafts_revision.update(|value| {
                    *value = value.wrapping_add(1);
                });
            },
            move || confirm_discard_file.set(false),
        ))
        // Grouped Pending Diffs
        .child(dynamic(move || {
            let _ = changes_revision.get();
            let _ = is_dirty.get();
            let _ = drafts_revision.get();
            let _ = file_revision.get();
            let (review, drafts, is_empty) = state.with(|s| {
                let review = project_pending_review(s);
                let drafts: Vec<PendingDraftRow> = s
                    .drafts
                    .drafts
                    .iter()
                    .map(|(key, draft)| {
                        let owner_file = draft
                            .file_id
                            .and_then(|id| {
                                s.session
                                    .as_ref()
                                    .and_then(|session| session.get_document(id))
                            })
                            .map(|doc| doc.entry.display_path.clone())
                            .unwrap_or_else(|| s.t("pending.draft_owner_unknown"));
                        let location =
                            if draft.file_id.is_none() || draft.file_id == s.current_file_id {
                                draft_location(s, draft.field_id.as_str(), draft.unit_record)
                            } else {
                                None
                            };
                        let owner = match location {
                            Some(location) => format!("{owner_file} · {location}"),
                            None => owner_file,
                        };
                        PendingDraftRow {
                            key: key.clone(),
                            label: draft_field_label(s, draft.field_id.as_str()),
                            raw_text: draft.raw_text.clone(),
                            invalid: draft.validation_error.is_some(),
                            owner,
                            file_id: draft.file_id,
                            field_id: draft.field_id.clone(),
                            record_id: draft.unit_record,
                        }
                    })
                    .collect();
                let empty =
                    review.files.iter().all(|file| file.rows.is_empty()) && drafts.is_empty();
                (review, drafts, empty)
            });

            if is_empty {
                // The card description already states that the file matches its baseline;
                // the body only adds what the description cannot say.
                return card_panel(empty_title.clone(), Some(empty_desc.clone()), view())
                    .into_element();
            }

            let mut col = view().flex_col().gap(px(12.0));

            // Drafts are not domain diffs yet, but they block save and are visible here so
            // they can be resolved or explicitly discarded in the same place.
            if !drafts.is_empty() {
                let mut rows = view().flex_col().gap(px(6.0));
                for draft_row in drafts {
                    let PendingDraftRow {
                        key,
                        label,
                        raw_text,
                        invalid,
                        owner,
                        file_id: draft_file_id,
                        field_id: draft_field_id,
                        record_id: draft_record_id,
                    } = draft_row;
                    let key_for_discard = key.clone();
                    let badge_text = if invalid {
                        draft_invalid_badge.clone()
                    } else {
                        draft_badge.clone()
                    };
                    let discard_message = draft_discarded.clone();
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
                                    .child(ui_badge(
                                        badge_text,
                                        if invalid {
                                            BadgeVariant::Warning
                                        } else {
                                            BadgeVariant::Default
                                        },
                                    ))
                                    .child(
                                        text(format!("{owner} · {label}"))
                                            .text_sm()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(colors::TEXT_PRIMARY),
                                    )
                                    .child(
                                        text(raw_text)
                                            .text_xs()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(if invalid {
                                                colors::STATUS_WARNING
                                            } else {
                                                colors::TEXT_PRIMARY
                                            }),
                                    ),
                            )
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(ui_button(
                                        locate_label.clone(),
                                        ButtonVariant::Secondary,
                                        ButtonSize::Sm,
                                        move || {
                                            state.with(|s| {
                                                s.locate_field(
                                                    draft_file_id,
                                                    Some(&draft_field_id),
                                                    draft_record_id,
                                                );
                                            });
                                            file_revision.update(|value| {
                                                *value = value.wrapping_add(1);
                                            });
                                        },
                                    ))
                                    .child(ui_button(
                                        discard_draft.clone(),
                                        ButtonVariant::Ghost,
                                        ButtonSize::Sm,
                                        move || {
                                            let (message, dirty) = state.with(|s| {
                                                s.drafts.remove(&key_for_discard);
                                                (discard_message.clone(), s.is_dirty())
                                            });
                                            status_text.set(Some((message, false)));
                                            is_dirty.set(dirty);
                                            changes_revision.update(|value| {
                                                *value = value.wrapping_add(1);
                                            });
                                            drafts_revision.update(|value| {
                                                *value = value.wrapping_add(1);
                                            });
                                        },
                                    )),
                            ),
                    );
                }
                col = col.child(card_panel(
                    unsettled_title.clone(),
                    Some(unsettled_desc.clone()),
                    rows,
                ));
            }

            for file in review.files {
                let PendingFileGroup {
                    file_id: fid_raw,
                    display_path: path_str,
                    rows: file_rows,
                } = file;
                let fid = FileId(fid_raw);
                let p_str = path_str.clone();
                let count = file_rows.len();

                let mut rows = view().flex_col().gap(px(6.0));

                for row in file_rows {
                    let PendingRow {
                        key,
                        diff: d,
                        scope,
                        whole_file_fallback,
                    } = row;
                    let cat = d.category.clone();
                    let ent = d.entity_name.clone();
                    let fld = if whole_file_fallback {
                        state.with(|s| s.t("pending.whole_file_fallback"))
                    } else {
                        d.field_name.clone()
                    };
                    let base_val = d.baseline_display.clone();
                    let curr_val = d.current_display.clone();
                    let row_scope = scope.clone();
                    let row_key = key;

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
                                    .child(if whole_file_fallback {
                                        ui_badge(
                                            state.with(|s| s.t("pending.whole_file_badge")),
                                            BadgeVariant::Warning,
                                        )
                                        .into_element()
                                    } else {
                                        view().into_element()
                                    })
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
                            .child({
                                let locate_file = row_key.file_id;
                                let locate_field_id = FieldId::new(row_key.field_id.clone());
                                let locate_record = row_key.record_id.map(OpaqueRecordId);
                                let discard_slot = if discard_scope_unavailable(&row_scope) {
                                    text(state.with(|s| s.t("pending.discard_unavailable")))
                                        .text_xs()
                                        .text_color(colors::TEXT_MUTED)
                                        .into_element()
                                } else {
                                    let scope = match &row_scope {
                                        PendingDiscardScope::Field(_) => DiscardScope::Field {
                                            file_id: FileId(row_key.file_id),
                                            field_id: FieldId::new(row_key.field_id.clone()),
                                            record_id: row_key.record_id.map(OpaqueRecordId),
                                        },
                                        PendingDiscardScope::File(file_id) => {
                                            DiscardScope::Document {
                                                file_id: FileId(*file_id),
                                            }
                                        }
                                        PendingDiscardScope::Unsupported => unreachable!(),
                                    };
                                    ui_button(
                                        discard_field.clone(),
                                        ButtonVariant::Ghost,
                                        ButtonSize::Sm,
                                        move || {
                                            let (message, dirty) = state.with(|s| {
                                                let Some(session) = s.session.as_ref() else {
                                                    return (
                                                        s.t("pending.no_workspace"),
                                                        s.is_dirty(),
                                                    );
                                                };
                                                let binding = preview_binding(session);
                                                let preview =
                                                    session.preview_discard(scope.clone());
                                                let Ok(confirmation) =
                                                    bind_discard_confirmation(&binding, preview)
                                                else {
                                                    let message = s.t("pending.discard_stale");
                                                    s.status_message =
                                                        Some((message.clone(), true));
                                                    return (message, s.is_dirty());
                                                };
                                                let current_preview =
                                                    session.preview_discard(scope.clone());
                                                if !confirm_bound_discard(
                                                    &binding,
                                                    &confirmation,
                                                    &current_preview,
                                                ) {
                                                    let message = s.t("pending.discard_stale");
                                                    s.status_message =
                                                        Some((message.clone(), true));
                                                    return (message, s.is_dirty());
                                                }
                                                s.discard_scope(scope.clone());
                                                s.sync_active_save_file();
                                                s.refresh_toolbar_snapshot();
                                                s.status_message.clone().unwrap_or_default()
                                            });
                                            status_text.set(Some((message, dirty)));
                                            is_dirty.set(dirty);
                                            changes_revision.update(|value| {
                                                *value = value.wrapping_add(1);
                                            });
                                            drafts_revision.update(|value| {
                                                *value = value.wrapping_add(1);
                                            });
                                        },
                                    )
                                    .into_element()
                                };
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.0))
                                    .child(ui_button(
                                        locate_label.clone(),
                                        ButtonVariant::Secondary,
                                        ButtonSize::Sm,
                                        move || {
                                            state.with(|s| {
                                                s.locate_field(
                                                    Some(FileId(locate_file)),
                                                    Some(&locate_field_id),
                                                    locate_record,
                                                );
                                            });
                                            file_revision.update(|value| {
                                                *value = value.wrapping_add(1);
                                            });
                                        },
                                    ))
                                    .child(discard_slot)
                            }),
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
                                discard_file_target.set(Some(fid));
                                confirm_discard_file.set(true);
                            },
                        )))
                        .child(rows),
                );

                col = col.child(file_card);
            }

            col.into_element()
        }))
}
