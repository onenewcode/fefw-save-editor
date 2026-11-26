//! Pending changes review and scoped discard view.

use nsh_core::prelude::*;

use crate::application::workspace::{
    DiscardPreview, DiscardScope, FieldId, FileId, OpaqueRecordId, PendingChangeSet, PendingDiff,
    WorkspaceBinding,
};

use crate::state::{AppState, FeedbackStore, PreferencesStore};
use crate::theme::{colors, layout};
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, icon_chevron_down,
    icon_chevron_right, ui_alert_dialog, ui_badge, ui_button, ui_virtual_list,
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
    pub file_id: FileId,
    /// Normalized field identity, kept so the row can locate the owning control.
    pub field_id: FieldId,
    /// Owning stable record identity for unit-scoped drafts.
    pub record_id: Option<OpaqueRecordId>,
}

/// Captures one directory-wide review from the app state without mutating it.
#[must_use]
pub fn project_pending_review(state: &AppState) -> PendingReview {
    let files = state
        .workspace()
        .map(|session| group_pending_changes(&session.compute_pending_changes()))
        .unwrap_or_default();
    PendingReview {
        files,
        draft_count: state.drafts.len(),
    }
}

/// A discard confirmation bound to the exact session/revision that produced it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PendingDiscardConfirmation {
    pub preview: DiscardPreview,
    pub draft_revision: u64,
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

/// Captures a confirmation only when the preview matches the current binding.
pub fn bind_discard_confirmation(
    binding: &WorkspaceBinding,
    preview: DiscardPreview,
    draft_revision: u64,
) -> Result<PendingDiscardConfirmation, Box<DiscardPreview>> {
    if !preview_matches_binding(binding, &preview) {
        return Err(Box::new(preview));
    }
    Ok(PendingDiscardConfirmation {
        preview,
        draft_revision,
    })
}

/// Checks a bound discard against the current session, drafts and preview.
///
/// The confirmation is only accepted when the session identity, folder generation,
/// session revision, draft revision and fresh preview still match the captured values.
pub fn confirm_bound_discard(
    current_binding: &WorkspaceBinding,
    current_draft_revision: u64,
    confirmation: &PendingDiscardConfirmation,
    fresh_preview: &DiscardPreview,
) -> bool {
    preview_matches_binding(current_binding, &confirmation.preview)
        && current_draft_revision == confirmation.draft_revision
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

fn discard_request_is_current(state: &AppState, confirmation: &PendingDiscardConfirmation) -> bool {
    let Some(session) = state.workspace() else {
        return false;
    };
    confirm_bound_discard(
        &session.binding(),
        state.drafts.revision(),
        confirmation,
        &session.preview_discard(confirmation.preview.scope.clone()),
    )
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
        if field_id.strip_prefix(prefix) == Some("hp") {
            return state.t("stats.hp");
        }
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
    if field_id.starts_with("support.") {
        return state.t("supports.col_points");
    }
    if field_id.starts_with("flags.") {
        return state.t("nav.flags");
    }
    if let Some(rest) = field_id.strip_prefix("convoy.slot.") {
        let mut parts = rest.split('.');
        let index = parts.next().and_then(|index| index.parse::<usize>().ok());
        let field = state.t(if parts.next() == Some("item") {
            "convoy.col_name"
        } else {
            "convoy.col_qty"
        });
        return index.map_or(field.clone(), |index| {
            format!("{} #{} · {field}", state.t("convoy.col_slot"), index + 1)
        });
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
        "unit.items" => state.t("units.inventory_title"),
        "unit.skills" => state.t("units.skills_title"),
        "unit.classes" => state.t("pending.unlocked_classes"),
        "unit.flags" => state.t("nav.flags"),
        "unit.progress" => state.t("pending.record_progress"),
        "unit.presence" => state.t("pending.record_presence"),
        "unit.record" => state.t("pending.record_structure"),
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
    let save = state.active_save()?;
    for index in 0..save.unit_count() {
        if state.unit_record_id(index) == Some(record_id) {
            let unit = save.unit_at(index).ok()?;
            let name = state.unit_name(unit.person_id, Some(index));
            return Some(format!("#{:02} {name}", index + 1));
        }
    }
    None
}

fn pending_entity_label(state: &AppState, diff: &PendingDiff) -> String {
    let Some(record) = diff.record_id else {
        return diff.path_key.display_path();
    };
    let Some(document) = state
        .workspace()
        .and_then(|session| session.document(diff.file_id))
    else {
        return state.t("catalog.unknown_unit");
    };
    let unit = document
        .record_position(record)
        .and_then(|index| {
            document
                .working_save()?
                .unit_at(index)
                .ok()
                .map(|unit| (index, unit))
        })
        .or_else(|| {
            document.baseline_record_position(record).and_then(|index| {
                document
                    .baseline_save()?
                    .unit_at(index)
                    .ok()
                    .map(|unit| (index, unit))
            })
        });
    unit.map(|(index, unit)| {
        format!(
            "#{:02} {}",
            index + 1,
            state.unit_name(unit.person_id, Some(index))
        )
    })
    .unwrap_or_else(|| state.t("catalog.unknown_unit"))
}

/// Resolves a pending value to player-facing names while retaining non-identity state details.
pub fn pending_value_label(state: &AppState, diff: &PendingDiff, baseline: bool) -> String {
    let raw = if baseline {
        &diff.baseline_display
    } else {
        &diff.current_display
    };
    let field = diff.field_id.as_str();
    if matches!(field, "unit.person" | "unit.class") {
        return u32::from_str_radix(raw, 16)
            .ok()
            .map(|identity| {
                if field == "unit.person" {
                    state.unit_name(identity, None)
                } else {
                    state.job_name(identity)
                }
            })
            .unwrap_or_else(|| state.t("files.unknown"));
    }
    let document = state
        .workspace()
        .and_then(|session| session.document(diff.file_id));
    let save = document.and_then(|document| {
        if baseline {
            document.baseline_save()
        } else {
            document.working_save()
        }
    });
    if matches!(field, "unit.items" | "unit.skills" | "unit.classes") {
        let unit = document.zip(save).and_then(|(document, save)| {
            let record = diff.record_id?;
            let index = if baseline {
                document.baseline_record_position(record)
            } else {
                document.record_position(record)
            }?;
            save.unit_at(index).ok()
        });
        let Some(unit) = unit else {
            return state.t("pending.absent");
        };
        let names = match field {
            "unit.items" => unit
                .items
                .iter()
                .enumerate()
                .map(|(index, item)| format!("{}: {}", index + 1, pending_item_label(state, item)))
                .collect::<Vec<_>>(),
            "unit.skills" => unit
                .skill_lists
                .iter()
                .enumerate()
                .filter(|(_, list)| !list.is_empty())
                .map(|(index, list)| {
                    format!(
                        "{}: {}",
                        state.t(&format!("skill_lists.list_{index}")),
                        list.iter()
                            .map(|identity| state.skill_name(*identity))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                })
                .collect::<Vec<_>>(),
            _ => unit
                .classes
                .iter()
                .map(|class| {
                    format!(
                        "{} · {} {} · {} {}",
                        state.job_name(class.class_id),
                        state.t("flags.col_exact_value"),
                        class.value,
                        state.t("nav.flags"),
                        class.flags
                    )
                })
                .collect::<Vec<_>>(),
        };
        return if names.is_empty() {
            state.t("pending.absent")
        } else {
            names.join(" · ")
        };
    }
    if let Some(index) = field
        .strip_prefix("convoy.slot.")
        .and_then(|field| field.strip_suffix(".item"))
        .and_then(|index| index.parse::<usize>().ok())
    {
        return save
            .and_then(|save| save.convoy().ok().flatten())
            .and_then(|convoy| convoy.slots.get(index).cloned())
            .and_then(|slot| {
                slot.item
                    .map(|item| format!("{} × {}", pending_item_label(state, &item), slot.qty))
            })
            .unwrap_or_else(|| state.t("pending.absent"));
    }
    match raw.as_str() {
        "Absent" => state.t("pending.absent"),
        "Present" => state.t("pending.present"),
        _ => raw.clone(),
    }
}

fn pending_item_label(state: &AppState, item: &fefw_core::domain::unit::CarriedItem) -> String {
    let name = state.item_name(item.id);
    if item.tag == 0x61 {
        format!(
            "{name} · {} [{}]",
            state.t("units.inventory_extra_state"),
            item.extra
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        )
    } else {
        name
    }
}

pub fn pending_changes_pane(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    file_revision: Signal<u64>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let changes_revision = signal(0usize);
    let confirm_discard = signal(false);
    let field_description = signal(String::new());
    let collapsed_files = signal(std::collections::BTreeSet::<u64>::new());
    let discard_confirmation = signal(None::<PendingDiscardConfirmation>);
    let request_discard = move |scope: DiscardScope, description: String| {
        let confirmation = state.with(|app| {
            let session = app.workspace()?;
            bind_discard_confirmation(
                &session.binding(),
                session.preview_discard(scope),
                app.drafts.revision(),
            )
            .ok()
        });
        batch(|| {
            field_description.set(description);
            confirm_discard.set(confirmation.is_some());
            discard_confirmation.set(confirmation);
        });
    };
    view()
        .flex_1()
        .min_h(px(0.0))
        .flex_col()
        .gap_4()
        // Header & Actions
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    view()
                        .flex_col()
                        .gap_1()
                        .child(
                            text(move || preferences.text("pending.title"))
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(move || {
                                let summary_fields = preferences.text("pending.summary_fields");
                                let summary_files = preferences.text("pending.summary_files");
                                let summary_drafts = preferences.text("pending.summary_drafts");
                                let _ = changes_revision.get();
                                let _ = is_dirty.get();
                                let _ = drafts_revision.get();
                                let _ = file_revision.get();
                                state.with(|s| {
                                    if s.workspace().is_some() {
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
                                        preferences.text("pending.no_workspace")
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
                            .workspace()
                            .is_some_and(|session| !session.compute_pending_changes().is_empty());
                        let drafts = !s.drafts.is_empty();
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
                        .gap_2()
                        // Discard All
                        .child(ui_button(
                            move || preferences.text("pending.discard_all"),
                            ButtonVariant::DangerGhost,
                            ButtonSize::Sm,
                            move || {
                                request_discard(DiscardScope::Workspace, String::new());
                            },
                        ))
                })),
        )
        .child(ui_alert_dialog(
            confirm_discard,
            move || {
                let confirmation = discard_confirmation.get();
                let scope = confirmation.as_ref().map(|confirmation| &confirmation.preview.scope);
                let (title, message, confirm) = match scope {
                    Some(DiscardScope::Workspace) => {
                        let (fields, files, drafts) = state.with(|app| {
                            let review = project_pending_review(app);
                            let fields: usize = review.files.iter().map(|file| file.rows.len()).sum();
                            (fields, review.files.len(), review.draft_count)
                        });
                        ("pending.discard_all_dialog_title",
                            preferences.text("pending.discard_all_dialog_desc")
                                .replace("{fields}", &fields.to_string())
                                .replace("{files}", &files.to_string())
                                .replace("{drafts}", &drafts.to_string()),
                            "pending.discard_all_confirm")
                    }
                    Some(DiscardScope::Document { file_id }) => {
                        let (fields, drafts, path) = state.with(|app| {
                            let review = project_pending_review(app);
                            let group = review.files.iter().find(|file| file.file_id == file_id.0);
                            (group.map_or(0, |group| group.rows.len()),
                                app.drafts.len_for(*file_id),
                                group.map(|group| group.display_path.clone()).unwrap_or_default())
                        });
                        ("pending.discard_file_dialog_title",
                            preferences.text("pending.discard_file_dialog_desc")
                                .replace("{fields}", &fields.to_string())
                                .replace("{drafts}", &drafts.to_string())
                                .replace("{path}", &path),
                            "pending.discard_file_confirm")
                    }
                    _ => ("pending.discard_field_dialog_title",
                        preferences.text("pending.discard_field_dialog_desc")
                            .replace("{field}", &field_description.get()),
                        "pending.discard_field"),
                };
                ConfirmDialogProps::localized(preferences.text(title), message,
                    DialogVariant::Danger, preferences.text(confirm), |key| preferences.text(key))
            },
            move || {
                let (result, message, dirty) = state.with(|app| {
                    let Some(confirmation) = discard_confirmation.get_untracked()
                        .filter(|confirmation| discard_request_is_current(app, confirmation)) else {
                        return (Err(()), app.t("pending.discard_stale"), app.is_dirty());
                    };
                    let result = app.discard_scope(confirmation.preview.scope);
                    let message = result.as_ref().map_or_else(
                        |_| app.t("status.discard_failed"),
                        |()| app.t("status.pending_discarded"),
                    );
                    (result.map_err(drop), message, app.is_dirty())
                });
                batch(|| {
                    match result {
                        Ok(()) => feedback.success(message),
                        Err(()) => feedback.error(message),
                    }
                    is_dirty.set(dirty);
                    changes_revision.update(|revision| *revision = revision.wrapping_add(1));
                    drafts_revision.update(|revision| *revision = revision.wrapping_add(1));
                    discard_confirmation.set(None);
                });
            },
            move || discard_confirmation.set(None),
        ))
        // Grouped Pending Diffs
        .child({
            type RowRender = std::rc::Rc<dyn Fn() -> AnyElement>;
            let rendered = stored(Vec::<RowRender>::new());
            let keys = signal(Vec::<String>::new());
            let rows_revision = signal(0_u64);
            effect(move || {
                let collapsed = collapsed_files.get();
                let _ = preferences.language.get();
                let locate_label = preferences.text("pending.locate");
                let baseline_label = preferences.text("pending.baseline");
                let modified_label = preferences.text("pending.modified");
                let discard_field = preferences.text("pending.discard_field");
                let modified_fields = preferences.text("pending.modified_fields");
                let discard_file = preferences.text("pending.discard_file");
                let unsettled_title = preferences.text("pending.unsettled_title");
                let unsettled_desc = preferences.text("pending.unsettled_desc");
                let draft_badge = preferences.text("pending.draft_badge");
                let draft_invalid_badge = preferences.text("pending.draft_invalid_badge");
                let discard_draft = preferences.text("pending.discard_draft");
                let draft_discarded = preferences.text("pending.draft_discarded");
                let _ = changes_revision.get();
                let _ = is_dirty.get();
                let _ = drafts_revision.get();
                let _ = file_revision.get();
                let (review, drafts, _) = state.with(|s| {
                    let review = project_pending_review(s);
                    let drafts: Vec<PendingDraftRow> = s
                        .drafts
                        .iter()
                        .map(|(key, draft)| {
                            let owner_file = s.workspace()
                                .and_then(|session| session.document(draft.file_id()))
                                .map(|doc| doc.entry().display_path.clone())
                                .unwrap_or_else(|| s.t("pending.draft_owner_unknown"));
                            let location =
                                if Some(draft.file_id()) == s.current_file_id {
                                    draft_location(s, draft.field_id().as_str(), draft.unit_record())
                                } else {
                                    None
                                };
                            let owner = match location {
                                Some(location) => format!("{owner_file} · {location}"),
                                None => owner_file,
                            };
                            PendingDraftRow {
                                key: key.to_owned(),
                                label: draft_field_label(s, draft.field_id().as_str()),
                                raw_text: draft.raw_text().to_owned(),
                                invalid: draft.has_validation_error(),
                                owner,
                                file_id: draft.file_id(),
                                field_id: draft.field_id().clone(),
                                record_id: draft.unit_record(),
                            }
                        })
                        .collect();
                    let empty =
                        review.files.iter().all(|file| file.rows.is_empty()) && drafts.is_empty();
                    (review, drafts, empty)
                });

                let mut rows: Vec<std::rc::Rc<dyn Fn() -> AnyElement>> = Vec::new();
                let mut row_keys = Vec::new();

                // Drafts are not domain diffs yet, but they block save and are visible here so
                // they can be resolved or explicitly discarded in the same place.
                if !drafts.is_empty() {
                    row_keys.push("drafts".to_owned());
                    let title = unsettled_title.clone();
                    let description = unsettled_desc.clone();
                    rows.push(std::rc::Rc::new(move || {
                        view()
                            .flex_col()
                            .gap_1()
                            .py_2()
                            .child(
                                text(title.clone())
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD),
                            )
                            .child(
                                text(description.clone())
                                    .text_xs()
                                    .text_color(colors::TEXT_MUTED),
                            )
                            .into_element()
                    }));
                    for draft_row in drafts {
                        row_keys.push(format!("draft:{}", draft_row.key));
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
                        let locate_label = locate_label.clone();
                        let discard_draft = discard_draft.clone();
                        rows.push(std::rc::Rc::new(move || {
                            let key_for_discard = key_for_discard.clone();
                            let discard_message = discard_message.clone();
                            let draft_field_id = draft_field_id.clone();
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .p_2()
                                .rounded_md()
                                .bg(colors::BG_CARD_SUBTLE)
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .items_center()
                                        .gap_3()
                                        .child(ui_badge(
                                            badge_text.clone(),
                                            if invalid {
                                                BadgeVariant::Warning
                                            } else {
                                                BadgeVariant::Default
                                            },
                                        ))
                                        .child(
                                            text(format!("{owner} · {label}"))
                                                .min_w(px(0.0))
                                                .flex_shrink(1.0)
                                                .truncate()
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(colors::TEXT_PRIMARY),
                                        )
                                        .child(
                                            text(raw_text.clone())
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
                                        .gap_2()
                                        .child(ui_button(
                                            locate_label.clone(),
                                            ButtonVariant::Secondary,
                                            ButtonSize::Sm,
                                            move || {
                                                state.with(|s| {
                                                    s.locate_field(
                                                        Some(draft_file_id),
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
                                                let dirty = state.with(|s| {
                                                    s.drafts.remove(&key_for_discard);
                                                    s.is_dirty()
                                                });
                                                feedback.success(discard_message.clone());
                                                is_dirty.set(dirty);
                                                changes_revision.update(|value| {
                                                    *value = value.wrapping_add(1);
                                                });
                                                drafts_revision.update(|value| {
                                                    *value = value.wrapping_add(1);
                                                });
                                            },
                                        )),
                                )
                                .into_element()
                        }));
                    }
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

                    let discard_file = discard_file.clone();
                    let modified_fields = modified_fields.clone();
                    row_keys.push(format!("file:{fid_raw}"));
                    rows.push(std::rc::Rc::new(move || {
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_3()
                            .py_3()
                            .child(
                                view()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .flex_col()
                                    .gap_1()
                                    .child(
                                        view().test_id(&format!("pending-file-{fid_raw}"))
                                        .accessibility_state(move || AccessibilityState {
                                            expanded: Some(!collapsed_files.with(|files| files.contains(&fid_raw))),
                                            ..AccessibilityState::default()
                                        }).child(ui_button(
                                            "",
                                            ButtonVariant::Ghost,
                                            ButtonSize::Sm,
                                            move || collapsed_files.update(|files| {
                                                if !files.remove(&fid_raw) {
                                                    files.insert(fid_raw);
                                                }
                                            }),
                                        ).w_full().min_w(px(0.0)).accessibility_label(path_str.clone())
                                        .child(view().w_full().min_w(px(0.0)).flex_row().gap_2().items_center()
                                            .child(when(move || collapsed_files.with(|files| files.contains(&fid_raw)), || icon_chevron_right(14.0))
                                                .otherwise(|| icon_chevron_down(14.0)))
                                            .child(text(path_str.clone()).flex_1().min_w(px(0.0)).truncate().text_sm().font_weight(FontWeight::SEMIBOLD))
                                        ).selected(move || !collapsed_files.with(|files| files.contains(&fid_raw)))),
                                    )
                                    .child(
                                        text(format!("{count} {modified_fields}"))
                                            .text_xs()
                                            .text_color(colors::TEXT_MUTED),
                                    ),
                            )
                            .child(ui_button(
                                move || preferences.text("pending.discard_file_confirm"),
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                move || {
                                    request_discard(DiscardScope::Document { file_id: fid }, String::new());
                                },
                            ).accessibility_label(format!("{discard_file} {p_str}")))
                            .into_element()
                    }));

                    if collapsed.contains(&fid_raw) {
                        continue;
                    }
                    for row in file_rows {
                        row_keys.push(format!(
                            "field:{}:{:?}:{}",
                            row.key.file_id, row.key.record_id, row.key.field_id
                        ));
                        let PendingRow {
                            key,
                            diff: d,
                            scope,
                            whole_file_fallback,
                        } = row;
                        let cat = preferences.text(match d.category.as_str() {
                            "unit" => "nav.units",
                            "economy" | "settings" => "nav.economy",
                            "convoy" => "nav.convoy",
                            "support" => "nav.supports",
                            "flags" => "nav.flags",
                            _ => "action.files",
                        });
                        let ent = state.with(|app| pending_entity_label(app, &d));
                        let fld = if whole_file_fallback {
                            state.with(|s| s.t("pending.whole_file_fallback"))
                        } else if let Some(index) = d.field_id.as_str().strip_prefix("unit.mastery.").and_then(|index| index.parse::<usize>().ok()) {
                            preferences.text("pending.mastery_entry").replace("{index}", &(index + 1).to_string())
                        } else {
                            state.with(|app| draft_field_label(app, d.field_id.as_str()))
                        };
                        let base_val = state.with(|app| pending_value_label(app, &d, true));
                        let curr_val = state.with(|app| pending_value_label(app, &d, false));
                        let row_scope = scope.clone();
                        let row_key = key;
                        let baseline_label = baseline_label.clone();
                        let modified_label = modified_label.clone();
                        let discard_field = discard_field.clone();
                        let locate_label = locate_label.clone();
                        rows.push(std::rc::Rc::new(move || {
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .gap_3()
                                .p_2()
                                .rounded_md()
                                .bg(colors::BG_CARD_SUBTLE)
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .items_center()
                                        .gap_3()
                                        .child(ui_badge(cat.clone(), BadgeVariant::Default))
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
                                                .min_w(px(0.0))
                                                .flex_shrink(1.0)
                                                .truncate()
                                                .text_sm()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(colors::TEXT_PRIMARY),
                                        )
                                        .child(
                                            text(format!("{baseline_label}: {base_val}"))
                                                .text_xs()
                                                .font_family("monospace")
                                                .text_color(colors::TEXT_MUTED),
                                        )
                                        .child(
                                            view()
                                                .text_color(colors::TEXT_MUTED)
                                                .child(icon_chevron_right(14.0)),
                                        )
                                        .child(
                                            text(format!("{modified_label}: {curr_val}"))
                                                .text_xs()
                                                .font_family("monospace")
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(colors::BG_BTN_PRIMARY),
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
                                        let discard_label = if matches!(scope, DiscardScope::Document { .. }) {
                                            preferences.text("pending.discard_file_confirm")
                                        } else {
                                            discard_field.clone()
                                        };
                                        ui_button(
                                            discard_label,
                                            ButtonVariant::DangerGhost,
                                            ButtonSize::Sm,
                                            {
                                                let description = format!("{ent} · {fld}\n{modified_label}: {curr_val}\n{baseline_label}: {base_val}");
                                                move || {
                                                    request_discard(scope.clone(), description.clone());
                                                }
                                            },
                                        )
                                        .into_element()
                                    };
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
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
                                })
                                .into_element()
                        }));
                    }
                }
                rendered.replace(rows);
                keys.set(row_keys);
                rows_revision.update(|revision| *revision = revision.wrapping_add(1));
            });
            ui_virtual_list(
                move || keys.with(Vec::len),
                move |position| {
                    dynamic(move || {
                        let _ = rows_revision.get();
                        rendered
                            .with(|rows| rows.get(position.index()).cloned())
                            .map_or_else(|| view().into_element(), |row| row())
                    })
                },
            )
            .keys(move || keys.get())
            .estimated_item_size(px(layout::DIFF_ROW_HEIGHT))
            .empty(
                view()
                    .flex_col()
                    .gap_2()
                    .child(text(move || preferences.text("pending.empty_title")).text_sm())
                    .child(
                        text(move || preferences.text("pending.empty_desc"))
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                    ),
            )
        })
}
