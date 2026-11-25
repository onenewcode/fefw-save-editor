//! Existing weapon and tactical mastery editor for the units inspector.
//!
//! Only existing mastery entries in the binary record are edited; missing disciplines stay absent
//! instead of fabricating zero entries.

use crate::application::workspace::{NumericField, OpaqueRecordId};
use fefw_assets::MasteryGrade;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, NumberInputProps,
    card_panel_with_action, confirm_dialog, ui_badge, ui_button, ui_number_input,
};
use crate::views::number_input_labels;
use crate::views::units::{unit_draft_callback, unit_draft_key};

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
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    _inspector_rev: Signal<usize>,
    unit_idx: usize,
    _compact: bool,
) -> impl IntoElement {
    let confirm_max_open = signal(false);
    let mastery_rev = signal(0u64);
    let number_labels = number_input_labels(state);

    let (
        title,
        description,
        max_all_lbl,
        max_dlg_title,
        max_dlg_desc,
        confirm_lbl,
        cancel_lbl,
        warn_lbl,
    ) = state.with(|app| {
        (
            app.t("units.masteries_title"),
            app.t("units.masteries_desc"),
            app.t("units.masteries_max_all_2560"),
            app.t("units.masteries_max_dialog_title"),
            app.t("units.masteries_max_dialog_desc"),
            app.t("action.confirm"),
            app.t("action.cancel"),
            app.t("dialog.warning"),
        )
    });

    let has_entries = state.with(|app| {
        app.save_file
            .as_ref()
            .and_then(|save| save.unit_at(unit_idx).ok())
            .is_some_and(|unit| !unit.masteries.is_empty())
    });

    let header_action = ui_button(
        max_all_lbl,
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
                .save_file
                .as_ref()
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
            return text(state.with(|app| app.t("units.masteries_empty")))
                .text_xs()
                .text_color(colors::TEXT_MUTED)
                .into_element();
        }

        let rows = entries.into_iter().map(|(discipline, exp)| {
            let label = state.with(|app| {
                DISCIPLINE_KEYS
                    .get(usize::from(discipline))
                    .map(|key| app.t(key))
                    .unwrap_or_else(|| format!("Mastery #{discipline}"))
            });
            let exp_sig = signal(exp);
            let field_key = format!("unit.mastery.{discipline}");
            let draft_key = unit_draft_key(state, record_id, &field_key);
            let initial_draft = draft_key.as_ref().and_then(|key| {
                state.with(|s| {
                    s.drafts
                        .get(key)
                        .map(|draft| SharedString::from(draft.raw_text.clone()))
                })
            });

            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(6.0))
                .px(px(8.0))
                .py(px(6.0))
                .rounded_md()
                .bg(colors::BG_CARD_SUBTLE)
                .border(px(1.0))
                .border_color(colors::BORDER_SUBTLE)
                // One row per mastery: the discipline, its grade, and the editable EXP field share
                // a line, matching the prototype table's name/exp/target columns.
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            text(label.clone())
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .text_xs()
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
                                    status_text,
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
                        .accessibility_label(label)
                        .initial_draft(initial_draft)
                        .on_draft(unit_draft_callback(
                            state,
                            is_dirty,
                            drafts_revision,
                            draft_key,
                            record_id,
                            &field_key,
                        ))
                        .suffix("/2560")
                        .hide_range(),
                    )),
                )
                .into_element()
        });

        // A single column of rows: the prototype renders masteries as a table, and one row per
        // line keeps the discipline, grade and EXP field on one baseline at every window width.
        view().flex_col().gap(px(6.0)).children(rows).into_element()
    });

    view()
        .flex_col()
        .gap(px(8.0))
        .child(card_panel_with_action(
            title,
            Some(description),
            header_action,
            body,
        ))
        .child(confirm_dialog(
            confirm_max_open,
            move || {
                let count = state.with(|app| {
                    app.save_file
                        .as_ref()
                        .and_then(|save| save.unit_at(unit_idx).ok())
                        .map_or(0, |unit| unit.masteries.len())
                });
                ConfirmDialogProps {
                    title: max_dlg_title.clone(),
                    message: max_dlg_desc.replace("{count}", &count.to_string()),
                    variant: DialogVariant::Warning,
                    badge_text: warn_lbl.clone(),
                    confirm_text: confirm_lbl.clone(),
                    cancel_text: cancel_lbl.clone(),
                }
            },
            move || {
                let (record_id, disciplines) = state.with(|app| {
                    let record_id = app.unit_record_id(unit_idx);
                    let disciplines: Vec<u8> = app
                        .save_file
                        .as_ref()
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
                    status_text,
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
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    record_id: Option<OpaqueRecordId>,
    edits: &[(NumericField, i64)],
    success_key: &str,
) -> bool {
    let Some(record_id) = record_id else {
        status_text.set(Some((
            state.with(|s| s.t("units.mastery_edit_failed")),
            true,
        )));
        return false;
    };
    let result = state.with(|s| s.apply_record_numeric_edits(record_id, edits));
    is_dirty.set(state.with(|s| s.is_dirty()));
    match result {
        Ok(_) => {
            status_text.set(Some((state.with(|s| s.t(success_key)), false)));
            true
        }
        Err(error) => {
            tracing::warn!(%error, "mastery edit failed");
            status_text.set(Some((
                state.with(|s| s.t("units.mastery_edit_failed")),
                true,
            )));
            false
        }
    }
}
