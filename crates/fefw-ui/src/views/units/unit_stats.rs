//! Gained-stat editor for the units inspector (9 level-up gains, 0..=50 each).

use crate::application::workspace::{NumericField, OpaqueRecordId, UnitStat};
use nsh_core::prelude::*;

use crate::state::{AppState, FeedbackStore, PreferencesStore};
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, NumberInputProps, confirm_dialog,
    form_section_with_action, ui_button, ui_number_input,
};
use crate::views::number_input_labels;
use crate::views::units::unit_draft;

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

const STAT_COLUMN_MIN_WIDTH: f32 = 210.0;

/// Renders the nine gained statistics as an editable 0..=50 grid.
#[allow(clippy::too_many_arguments)]
pub fn render_unit_stats(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    _inspector_rev: Signal<usize>,
    unit_idx: usize,
    _compact: bool,
) -> impl IntoElement {
    render_growth_card(state, feedback, is_dirty, drafts_revision, unit_idx)
}

/// Renders the growth card for the merged overview-and-growth section.
pub(crate) fn render_growth_card(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    unit_idx: usize,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let confirm_max_open = signal(false);
    let confirm_reset_open = signal(false);
    let stats_rev = signal(0u64);
    let columns = signal(3u16);

    let number_labels = number_input_labels(state);

    let header_actions = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(ui_button(
            move || preferences.text("units.stats_set_all_50"),
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || confirm_max_open.set(true),
        ))
        .child(ui_button(
            move || preferences.text("units.stats_reset_gained"),
            ButtonVariant::Ghost,
            ButtonSize::Sm,
            move || confirm_reset_open.set(true),
        ));

    let body = dynamic(move || {
        let _ = stats_rev.get();
        let (record_id, values) = state.with(|app| {
            let record_id = app.unit_record_id(unit_idx);
            let values = app
                .active_save()
                .and_then(|save| save.unit_at(unit_idx).ok())
                .map(|unit| unit.stats.to_array())
                .unwrap_or([0; 9]);
            (record_id, values)
        });
        let number_labels = number_labels.clone();

        view()
            .grid()
            .test_id("unit-gained-stats-grid")
            .w_full()
            .grid_cols(move || columns.get())
            .gap_2()
            .on_layout(move |bounds: &Bounds<Points>| {
                let next = (bounds.size.width.0 / STAT_COLUMN_MIN_WIDTH)
                    .floor()
                    .clamp(1.0, 3.0) as u16;
                if columns.get_untracked() != next {
                    columns.set(next);
                }
            })
            .children(GAINED_STAT_FIELDS.iter().enumerate().map(
                |(index, (stat, label_key, field_key))| {
                    let initial = values.get(index).copied().unwrap_or(0).clamp(0, 50) as u8;
                    let value_sig = signal(initial);
                    let draft = unit_draft(state, is_dirty, drafts_revision, record_id, field_key);
                    let stat = *stat;
                    view()
                        .min_w(px(0.0))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            text(move || preferences.text(label_key))
                                .flex_1()
                                .min_w(px(0.0))
                                .text_sm()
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
                                        feedback,
                                        is_dirty,
                                        record_id,
                                        &[(NumericField::UnitStat(stat), i64::from(new_val))],
                                        "units.stats_updated",
                                        "units.stats_edit_failed",
                                    )
                                },
                            )
                            .accessibility_label(move || preferences.text(label_key))
                            .compact()
                            .initial_draft(draft.0)
                            .on_draft(draft.1)
                            .hide_range(),
                        ))
                },
            ))
    });

    view()
        .flex_col()
        .gap_2()
        .child(form_section_with_action(
            move || preferences.text("units.stats_title"),
            move || preferences.text("units.stats_desc"),
            header_actions,
            body,
        ))
        .child(confirm_dialog(
            confirm_max_open,
            move || {
                ConfirmDialogProps::localized(
                    preferences.text("units.stats_max_dialog_title"),
                    preferences.text("units.stats_max_dialog_desc"),
                    DialogVariant::Warning,
                    preferences.text("action.confirm"),
                    |key| preferences.text(key),
                )
            },
            move || {
                apply_gained_preset(
                    state,
                    feedback,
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
            move || {
                ConfirmDialogProps::localized(
                    preferences.text("units.stats_reset_dialog_title"),
                    preferences.text("units.stats_reset_dialog_desc"),
                    DialogVariant::Warning,
                    preferences.text("action.confirm"),
                    |key| preferences.text(key),
                )
            },
            move || {
                apply_gained_preset(
                    state,
                    feedback,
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
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    record_id: Option<OpaqueRecordId>,
    edits: &[(NumericField, i64)],
    success_key: &str,
    failure_key: &str,
) -> bool {
    let Some(record_id) = record_id else {
        feedback.error(state.with(|s| s.t(failure_key)));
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
            tracing::warn!(%error, "gained stat edit failed");
            feedback.error(state.with(|s| s.t(failure_key)));
            false
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_gained_preset(
    state: Stored<AppState>,
    feedback: FeedbackStore,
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
        feedback,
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
