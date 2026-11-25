//! Existing weapon and tactical mastery editor for the units inspector.
//!
//! Only existing mastery entries in the binary record are edited; missing disciplines stay absent
//! instead of fabricating zero entries.

use crate::application::workspace::{NumericField, OpaqueRecordId};
use fefw_assets::MasteryGrade;
use nsh_core::prelude::*;

use crate::state::{AppState, FeedbackStore, PreferencesStore};
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, NumberInputProps,
    confirm_dialog, form_section_with_action, ui_badge, ui_button, ui_number_input,
};
use crate::views::number_input_labels;
use crate::views::units::unit_draft;

const DISCIPLINE_KEYS: [&str; 13] = [
    "masteries.swords_short",
    "masteries.lances_short",
    "masteries.axes_short",
    "masteries.bows_short",
    "masteries.brawling_short",
    "masteries.reason_short",
    "masteries.faith_short",
    "masteries.authority_short",
    "masteries.armor_short",
    "masteries.riding_short",
    "masteries.flying_short",
    "masteries.infantry_short",
    "masteries.tactics_short",
];

const MASTERY_COLUMN_MIN_WIDTH: f32 = 214.0;
const MASTERY_COLUMN_GAP: f32 = 8.0;

/// Computes the rank label and badge variant for a given EXP amount using the catalog table.
fn mastery_rank(exp: u16) -> (&'static str, BadgeVariant) {
    let grade = MasteryGrade::from_exp(exp);
    let variant = match grade {
        MasteryGrade::S | MasteryGrade::SPlus => BadgeVariant::Success,
        MasteryGrade::A | MasteryGrade::APlus => BadgeVariant::Accent,
        MasteryGrade::B | MasteryGrade::BPlus => BadgeVariant::Info,
        _ => BadgeVariant::Default,
    };
    (grade.label(), variant)
}

/// Renders and edits existing mastery entries (never fabricating absent entries).
#[allow(clippy::too_many_arguments)]
pub fn render_unit_masteries(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    _inspector_rev: Signal<usize>,
    unit_idx: usize,
    _compact: bool,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let confirm_max_open = signal(false);
    let mastery_rev = signal(0u64);
    let number_labels = number_input_labels(state);
    let columns = signal(1u16);

    let has_entries = state.with(|app| {
        app.active_save()
            .and_then(|save| save.unit_at(unit_idx).ok())
            .is_some_and(|unit| !unit.masteries.is_empty())
    });

    let header_action = ui_button(
        move || preferences.text("units.masteries_max_all_2560"),
        ButtonVariant::Secondary,
        ButtonSize::Sm,
        move || confirm_max_open.set(true),
    )
    .disabled(move || !has_entries);

    let body = dynamic(move || {
        let _ = mastery_rev.get();
        let (record_id, entries) = state.with(|app| {
            let record_id = app.unit_record_id(unit_idx);
            let entries: Vec<(u8, u16)> = app
                .active_save()
                .and_then(|save| save.unit_at(unit_idx).ok())
                .map(|unit| {
                    unit.masteries
                        .iter()
                        .map(|m| (m.discipline, m.exp))
                        .collect()
                })
                .unwrap_or_default();
            (record_id, entries)
        });
        let number_labels = number_labels.clone();

        if entries.is_empty() {
            return text(move || preferences.text("units.masteries_empty"))
                .text_xs()
                .text_color(colors::TEXT_MUTED)
                .into_element();
        }

        let rows = entries.into_iter().map(|(discipline, exp)| {
            let exp_sig = signal(exp);
            let field_key = format!("unit.mastery.{discipline}");
            let draft = unit_draft(state, is_dirty, drafts_revision, record_id, &field_key);

            view()
                .test_id(&format!("unit-mastery-{discipline}"))
                .flex_row()
                .min_w(px(0.0))
                .items_center()
                .justify_between()
                .gap_2()
                .py_1()
                .border_b_1()
                .border_color(colors::BORDER_SUBTLE)
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            text(move || {
                                DISCIPLINE_KEYS
                                    .get(usize::from(discipline))
                                    .map(|key| preferences.text(key))
                                    .unwrap_or_else(|| discipline.to_string())
                            })
                            .flex_1()
                            .min_w(px(0.0))
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors::TEXT_PRIMARY),
                        )
                        .child(ui_badge(
                            move || mastery_rank(exp_sig.get()).0,
                            move || mastery_rank(exp_sig.get()).1,
                        )),
                )
                .child(
                    view().flex_none().child(ui_number_input(
                        NumberInputProps::new(
                            exp_sig,
                            0u16,
                            2560u16,
                            80u16,
                            number_labels.clone(),
                            move |new_exp: u16| {
                                commit_mastery_edits(
                                    state,
                                    feedback,
                                    is_dirty,
                                    record_id,
                                    &[(
                                        NumericField::UnitMastery(discipline.into()),
                                        i64::from(new_exp),
                                    )],
                                    "units.mastery_updated",
                                )
                            },
                        )
                        .accessibility_label(move || {
                            DISCIPLINE_KEYS
                                .get(usize::from(discipline))
                                .map(|key| preferences.text(key))
                                .unwrap_or_else(|| discipline.to_string())
                        })
                        .initial_draft(draft.0)
                        .on_draft(draft.1)
                        .compact()
                        .hide_range(),
                    )),
                )
                .into_element()
        });

        view()
            .test_id("unit-masteries-grid")
            .w_full()
            .grid()
            .grid_cols(move || columns.get())
            .gap_2()
            .on_layout(move |bounds: &Bounds<Points>| {
                let next = ((bounds.size.width.0 + MASTERY_COLUMN_GAP)
                    / (MASTERY_COLUMN_MIN_WIDTH + MASTERY_COLUMN_GAP))
                    .floor()
                    .clamp(1.0, 3.0) as u16;
                if columns.get_untracked() != next {
                    columns.set(next);
                }
            })
            .children(rows)
            .into_element()
    });

    view()
        .flex_col()
        .gap_2()
        .child(form_section_with_action(
            move || preferences.text("units.masteries_title"),
            move || preferences.text("units.masteries_desc"),
            header_action,
            body,
        ))
        .child(confirm_dialog(
            confirm_max_open,
            move || {
                let count = state.with(|app| {
                    app.active_save()
                        .and_then(|save| save.unit_at(unit_idx).ok())
                        .map_or(0, |unit| unit.masteries.len())
                });
                ConfirmDialogProps::localized(
                    preferences.text("units.masteries_max_dialog_title"),
                    preferences
                        .text("units.masteries_max_dialog_desc")
                        .replace("{count}", &count.to_string()),
                    DialogVariant::Warning,
                    preferences.text("action.confirm"),
                    |key| preferences.text(key),
                )
            },
            move || {
                let (record_id, disciplines) = state.with(|app| {
                    let record_id = app.unit_record_id(unit_idx);
                    let disciplines: Vec<u8> = app
                        .active_save()
                        .and_then(|save| save.unit_at(unit_idx).ok())
                        .map(|unit| unit.masteries.iter().map(|m| m.discipline).collect())
                        .unwrap_or_default();
                    (record_id, disciplines)
                });
                if disciplines.is_empty() {
                    return;
                }
                let edits: Vec<(NumericField, i64)> = disciplines
                    .iter()
                    .map(|&d| (NumericField::UnitMastery(d.into()), 2560))
                    .collect();
                if commit_mastery_edits(
                    state,
                    feedback,
                    is_dirty,
                    record_id,
                    &edits,
                    "units.masteries_all_max",
                ) {
                    state.with(|s| {
                        if let (Some(file_id), Some(record_id)) = (s.current_file_id, record_id) {
                            for d in &disciplines {
                                let key =
                                    format!("unit:{}:{}:unit.mastery.{d}", file_id.0, record_id.0);
                                s.drafts.remove(&key);
                            }
                        }
                    });
                    is_dirty.set(state.with(|s| s.is_dirty()));
                    drafts_revision.update(|r| *r = r.wrapping_add(1));
                    mastery_rev.update(|r| *r = r.wrapping_add(1));
                }
            },
            move || {},
        ))
}

fn commit_mastery_edits(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    record_id: Option<OpaqueRecordId>,
    edits: &[(NumericField, i64)],
    success_key: &str,
) -> bool {
    let Some(record_id) = record_id else {
        feedback.error(state.with(|s| s.t("units.mastery_edit_failed")));
        return false;
    };
    let result = state.with(|s| s.apply_record_numeric_edits(record_id, edits));
    is_dirty.set(state.with(|s| s.is_dirty()));
    match result {
        Ok(_) => {
            feedback.success(state.with(|s| s.t(success_key)));
            true
        }
        Err(error) => {
            tracing::warn!(%error, "mastery edit failed");
            feedback.error(state.with(|s| s.t("units.mastery_edit_failed")));
            false
        }
    }
}
