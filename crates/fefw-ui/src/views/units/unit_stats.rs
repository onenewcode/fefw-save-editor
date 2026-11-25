//! Gained-stat editor for the units inspector (9 level-up gains, 0..=50 each).

use crate::application::workspace::{NumericField, OpaqueRecordId, UnitStat};
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, NumberInputProps,
    card_panel_with_action, confirm_dialog, ui_button, ui_number_input,
};
use crate::views::number_input_labels;
use crate::views::units::{unit_draft_callback, unit_draft_key};

const GAINED_STAT_FIELDS: [(UnitStat, &str, &str); 9] = [
    (UnitStat::HpGained, "stats.hp", "unit.stat.hp_gained"),
    (UnitStat::Strength, "stats.str", "unit.stat.str"),
    (UnitStat::Magic, "stats.mag", "unit.stat.mag"),
    (UnitStat::Dexterity, "stats.dex", "unit.stat.dex"),
    (UnitStat::Speed, "stats.spd", "unit.stat.spd"),
    (UnitStat::Luck, "stats.lck", "unit.stat.lck"),
    (UnitStat::Defense, "stats.def", "unit.stat.def"),
    (UnitStat::Resistance, "stats.res", "unit.stat.res"),
    (UnitStat::Charm, "stats.cha", "unit.stat.cha"),
];

/// Renders the nine gained statistics as an editable 0..=50 grid.
#[allow(clippy::too_many_arguments)]
pub fn render_unit_stats(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    _inspector_rev: Signal<usize>,
    unit_idx: usize,
    _compact: bool,
) -> impl IntoElement {
    render_growth_card(state, status_text, is_dirty, drafts_revision, unit_idx)
}

/// Renders the growth card for the merged overview-and-growth section.
pub(crate) fn render_growth_card(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    unit_idx: usize,
) -> impl IntoElement {
    let confirm_max_open = signal(false);
    let confirm_reset_open = signal(false);
    let stats_rev = signal(0u64);

    let (
        title,
        description,
        set_50_lbl,
        reset_lbl,
        field_help,
        max_dlg_title,
        max_dlg_desc,
        reset_dlg_title,
        reset_dlg_desc,
        confirm_lbl,
        cancel_lbl,
        warning_lbl,
    ) = state.with(|app| {
        (
            app.t("units.stats_title"),
            app.t("units.stats_desc"),
            app.t("units.stats_set_all_50"),
            app.t("units.stats_reset_gained"),
            app.t("units.growth_help_editable"),
            app.t("units.stats_max_dialog_title"),
            app.t("units.stats_max_dialog_desc"),
            app.t("units.stats_reset_dialog_title"),
            app.t("units.stats_reset_dialog_desc"),
            app.t("action.confirm"),
            app.t("action.cancel"),
            app.t("dialog.warning"),
        )
    });
    let number_labels = number_input_labels(state);

    let header_actions = view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(ui_button(
            set_50_lbl.clone(),
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || confirm_max_open.set(true),
        ))
        .child(ui_button(
            reset_lbl.clone(),
            ButtonVariant::Ghost,
            ButtonSize::Sm,
            move || confirm_reset_open.set(true),
        ));

    let body = dynamic(move || {
        let _ = stats_rev.get();
        let (record_id, values) = state.with(|app| {
            let record_id = app.unit_record_id(unit_idx);
            let values = app
                .save_file
                .as_ref()
                .and_then(|save| save.unit_at(unit_idx).ok())
                .map(|unit| unit.stats.to_array())
                .unwrap_or([0; 9]);
            (record_id, values)
        });
        let field_help = field_help.clone();
        let number_labels = number_labels.clone();

        view().grid().grid_cols(3).gap(px(12.0)).children(
            GAINED_STAT_FIELDS
                .iter()
                .enumerate()
                .map(|(index, (stat, label_key, field_key))| {
                    let label = state.with(|app| app.t(label_key));
                    let initial = values.get(index).copied().unwrap_or(0).clamp(0, 50) as u8;
                    let value_sig = signal(initial);
                    let draft_key = unit_draft_key(state, record_id, field_key);
                    let initial_draft = draft_key.as_ref().and_then(|key| {
                        state.with(|s| {
                            s.drafts
                                .get(key)
                                .map(|draft| SharedString::from(draft.raw_text.clone()))
                        })
                    });
                    let stat = *stat;
                    let help = field_help.clone();
                    view()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            text(label.clone())
                                .text_xs()
                                .text_color(colors::TEXT_SECONDARY),
                        )
                        .child(ui_number_input(
                            NumberInputProps::new(
                                value_sig,
                                0u8,
                                50u8,
                                1u8,
                                number_labels.clone(),
                                move |new_val: u8| {
                                    commit_gained_stats(
                                        state,
                                        status_text,
                                        is_dirty,
                                        record_id,
                                        &[(NumericField::UnitStat(stat), i64::from(new_val))],
                                        "units.stats_updated",
                                        "units.stats_edit_failed",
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
                                field_key,
                            ))
                            .hide_range(),
                        ))
                        .child(text(help).text_xs().text_color(colors::TEXT_MUTED))
                }),
        )
    });

    view()
        .flex_col()
        .gap(px(8.0))
        .child(card_panel_with_action(
            title,
            Some(description),
            header_actions,
            body,
        ))
        .child(confirm_dialog(
            confirm_max_open,
            {
                let max_dlg_title = max_dlg_title.clone();
                let max_dlg_desc = max_dlg_desc.clone();
                let warning_lbl = warning_lbl.clone();
                let confirm_lbl = confirm_lbl.clone();
                let cancel_lbl = cancel_lbl.clone();
                move || ConfirmDialogProps {
                    title: max_dlg_title.clone(),
                    message: max_dlg_desc.clone(),
                    variant: DialogVariant::Warning,
                    badge_text: warning_lbl.clone(),
                    confirm_text: confirm_lbl.clone(),
                    cancel_text: cancel_lbl.clone(),
                }
            },
            move || {
                apply_gained_preset(
                    state,
                    status_text,
                    is_dirty,
                    drafts_revision,
                    stats_rev,
                    unit_idx,
                    50,
                    "units.stats_all_max",
                );
            },
            move || {},
        ))
        .child(confirm_dialog(
            confirm_reset_open,
            move || ConfirmDialogProps {
                title: reset_dlg_title.clone(),
                message: reset_dlg_desc.clone(),
                variant: DialogVariant::Warning,
                badge_text: warning_lbl.clone(),
                confirm_text: confirm_lbl.clone(),
                cancel_text: cancel_lbl.clone(),
            },
            move || {
                apply_gained_preset(
                    state,
                    status_text,
                    is_dirty,
                    drafts_revision,
                    stats_rev,
                    unit_idx,
                    0,
                    "units.stats_reset",
                );
            },
            move || {},
        ))
}

fn commit_gained_stats(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    record_id: Option<OpaqueRecordId>,
    edits: &[(NumericField, i64)],
    success_key: &str,
    failure_key: &str,
) -> bool {
    let Some(record_id) = record_id else {
        status_text.set(Some((state.with(|s| s.t(failure_key)), true)));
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
            tracing::warn!(%error, "gained stat edit failed");
            status_text.set(Some((state.with(|s| s.t(failure_key)), true)));
            false
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_gained_preset(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    stats_rev: Signal<u64>,
    unit_idx: usize,
    target_value: i64,
    success_key: &str,
) {
    let record_id = state.with(|s| s.unit_record_id(unit_idx));
    let edits: Vec<(NumericField, i64)> = GAINED_STAT_FIELDS
        .iter()
        .map(|(stat, _, _)| (NumericField::UnitStat(*stat), target_value))
        .collect();
    if commit_gained_stats(
        state,
        status_text,
        is_dirty,
        record_id,
        &edits,
        success_key,
        "units.stats_edit_failed",
    ) {
        state.with(|s| {
            for &(_, _, field_key) in &GAINED_STAT_FIELDS {
                if let Some(record_id) = record_id
                    && let Some(file_id) = s.current_file_id
                {
                    let key = format!("unit:{}:{}:{field_key}", file_id.0, record_id.0);
                    s.drafts.remove(&key);
                }
            }
        });
        is_dirty.set(state.with(|s| s.is_dirty()));
        drafts_revision.update(|r| *r = r.wrapping_add(1));
        stats_rev.update(|r| *r = r.wrapping_add(1));
    }
}
