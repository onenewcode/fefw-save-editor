//! Right Detail: merged overview strip and gained-growth section.
//!
//! Follows NSH Design Guides:
//! - Concentric layout grouping identity and baseline battlefield status
//! - Stable-record numeric inputs for Level, EXP, and HP through the workspace application
//! - Dynamic catalog resolution for character names and class designations

use crate::application::workspace::{NumericField, OpaqueRecordId};
use nsh_core::prelude::*;

use crate::state::{AppState, FeedbackStore, PreferencesStore};
use crate::theme::colors;
use crate::ui::{NumberInputProps, ui_number_input};
use crate::views::number_input_labels;
use crate::views::units::unit_draft;
use crate::views::units::unit_stats::render_growth_card;

/// Renders the overview strip for the unit at `unit_idx`.
pub fn render_unit_overview(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    unit_idx: usize,
    _roster_modal_open: Signal<bool>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    // The identity strip names the record in the user's language. Raw PID/JID values stay out of
    // the default surface: they are implementation identifiers, not player-facing information, and
    // they compete with the fields that are actually edited here.
    let (record_id, level, exp, hp) = state.with(|s| {
        let record_id = s.unit_record_id(unit_idx);
        s.active_save()
            .and_then(|f| f.unit_at(unit_idx).ok())
            .map(|unit| (record_id, unit.level, unit.exp, unit.hp))
            .unwrap_or((record_id, 1, 0, 20))
    });

    let level_sig = signal(level);
    let exp_sig = signal(exp);
    let hp_sig = signal(hp);
    let class_name = move || {
        preferences.language.get();
        state.with(|app| {
            app.active_save()
                .and_then(|save| save.unit_at(unit_idx).ok())
                .map(|unit| app.job_name(unit.active_class))
                .unwrap_or_default()
        })
    };
    let number_labels = number_input_labels(state);
    let level_draft = unit_draft(state, is_dirty, drafts_revision, record_id, "unit.level");
    let exp_draft = unit_draft(state, is_dirty, drafts_revision, record_id, "unit.exp");
    let hp_draft = unit_draft(
        state,
        is_dirty,
        drafts_revision,
        record_id,
        "unit.hp_current",
    );
    view()
        .flex_col()
        .w_full()
        .gap_3()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_start()
                .justify_between()
                .w_full()
                .gap_3()
                // Identity heading: the prototype names the record before its fields.
                .child(
                    view()
                        .flex_col()
                        .items_start()
                        .min_w(px(0.0))
                        .gap_1()
                        .child(
                            text(move || {
                                preferences.language.get();
                                state.with(|app| {
                                    app.active_save()
                                        .and_then(|save| save.unit_at(unit_idx).ok())
                                        .map(|unit| app.unit_name(unit.person_id, Some(unit_idx)))
                                        .unwrap_or_default()
                                })
                            })
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(colors::TEXT_HEADING)
                            .truncate(),
                        )
                        .child(
                            text({
                                move || {
                                    preferences
                                        .text("units.record_summary")
                                        .replace("{level}", &level_sig.get().to_string())
                                        .replace("{class}", &class_name())
                                }
                            })
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                        ),
                ),
        )
        .child(
            view()
                .grid()
                .grid_cols(3)
                .gap_3()
                .w_full()
                .child(
                    view()
                        .flex_col()
                        .gap_1()
                        .child(
                            text(move || preferences.text("units.level"))
                                .text_sm()
                                .text_color(colors::TEXT_SECONDARY),
                        )
                        .child(ui_number_input(
                            NumberInputProps::new(
                                level_sig,
                                1u8,
                                99u8,
                                1u8,
                                number_labels.clone(),
                                move |new_lvl: u8| {
                                    commit_unit_numeric_edit(
                                        state,
                                        feedback,
                                        is_dirty,
                                        record_id,
                                        NumericField::UnitLevel,
                                        i64::from(new_lvl),
                                    )
                                },
                            )
                            .accessibility_label(move || preferences.text("units.level"))
                            .compact()
                            .show_range()
                            .initial_draft(level_draft.0)
                            .on_draft(level_draft.1),
                        )),
                )
                .child(
                    view()
                        .flex_col()
                        .gap_1()
                        .child(
                            text(move || preferences.text("units.mastery_exp"))
                                .text_sm()
                                .text_color(colors::TEXT_SECONDARY),
                        )
                        .child(ui_number_input(
                            NumberInputProps::new(
                                exp_sig,
                                0u8,
                                99u8,
                                10u8,
                                number_labels.clone(),
                                move |new_exp: u8| {
                                    commit_unit_numeric_edit(
                                        state,
                                        feedback,
                                        is_dirty,
                                        record_id,
                                        NumericField::UnitExp,
                                        i64::from(new_exp),
                                    )
                                },
                            )
                            .accessibility_label(move || preferences.text("units.mastery_exp"))
                            .initial_draft(exp_draft.0)
                            .on_draft(exp_draft.1)
                            .suffix("/99")
                            .compact()
                            .hide_range(),
                        )),
                )
                // Current HP (+64 u8, 0..=255) edited independently of gained stats and pending stock bytes.
                .child(
                    view()
                        .flex_col()
                        .gap_1()
                        .child(
                            text(move || preferences.text("units.current_hp"))
                                .text_sm()
                                .text_color(colors::TEXT_SECONDARY),
                        )
                        .child(ui_number_input(
                            NumberInputProps::new(
                                hp_sig,
                                0u8,
                                255u8,
                                1u8,
                                number_labels.clone(),
                                move |new_hp: u8| {
                                    commit_unit_numeric_edit(
                                        state,
                                        feedback,
                                        is_dirty,
                                        record_id,
                                        NumericField::UnitHpCurrent,
                                        i64::from(new_hp),
                                    )
                                },
                            )
                            .accessibility_label(move || preferences.text("units.current_hp"))
                            .initial_draft(hp_draft.0)
                            .on_draft(hp_draft.1)
                            .suffix("/255")
                            .compact()
                            .hide_range(),
                        )),
                ),
        )
        .child(render_growth_card(
            state,
            feedback,
            is_dirty,
            drafts_revision,
            unit_idx,
        ))
}

fn commit_unit_numeric_edit(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    record_id: Option<OpaqueRecordId>,
    field: NumericField,
    value: i64,
) -> bool {
    let result = state.with(|s| apply_unit_numeric_edit(s, record_id, field, value));
    is_dirty.set(state.with(|s| s.is_dirty()));
    let succeeded = result.is_ok();
    match result {
        Ok(()) => feedback.success(state.with(|s| s.t("status.command_succeeded"))),
        Err(error) => {
            tracing::warn!(?field, value, %error, "unit field edit failed");
            feedback.error(state.with(|s| s.t("status.command_failed")));
        }
    }
    succeeded
}

fn apply_unit_numeric_edit(
    state: &mut AppState,
    record_id: Option<OpaqueRecordId>,
    field: NumericField,
    value: i64,
) -> Result<(), String> {
    let Some(record_id) = record_id else {
        return Err(state.t("units.units_mutation_failed"));
    };
    state
        .apply_record_numeric_edits(record_id, &[(field, value)])
        .map(|_| ())
        .map_err(|error| error.to_string())
}
