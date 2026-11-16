//! Right Detail: Top Unit Overview Strip with identity, class, level, EXP, and HP controls.
//!
//! Follows NSH Design Guides:
//! - Concentric layout grouping identity and baseline battlefield status
//! - Stable-record numeric inputs for Level, EXP, and HP through the workspace session
//! - Dynamic catalog resolution for character names and class designations

use fefw_core::app::workspace::{NumericField, OpaqueRecordId};
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{BadgeVariant, NumberInputProps, icon_swords, ui_badge, ui_number_input};
use crate::views::number_input_labels;
use crate::views::units::{unit_draft_callback, unit_draft_key};

/// Renders the overview strip for the unit at `unit_idx`.
pub fn render_unit_overview(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    unit_idx: usize,
) -> impl IntoElement {
    // The identity strip names the record in the user's language. Raw PID/JID values stay out of
    // the default surface: they are implementation identifiers, not player-facing information, and
    // they compete with the fields that are actually edited here.
    let (record_id, name, class_name, l, e, h, mh, record_summary) = state.with(|s| {
        let record_id = s.unit_record_id(unit_idx);
        let summary_template = s.t("units.record_summary");
        s.save_file
            .as_ref()
            .and_then(|f| f.unit_at(unit_idx).ok())
            .map(|u| {
                let name = s.unit_name(u.person_id, Some(unit_idx));
                let class_name = s.job_name(u.active_class);
                let summary = summary_template
                    .replace("{level}", &u.level.to_string())
                    .replace("{class}", &class_name);
                (
                    record_id, name, class_name, u.level, u.exp, u.hp, u.max_hp, summary,
                )
            })
            .unwrap_or_else(|| {
                (
                    record_id,
                    s.t("catalog.unit_number")
                        .replace("{number}", &(unit_idx + 1).to_string()),
                    s.t("files.unknown"),
                    1,
                    0,
                    20,
                    20,
                    String::new(),
                )
            })
    });

    let level_sig = signal(l);
    let exp_sig = signal(e);
    let hp_sig = signal(h);
    let max_hp_sig = signal(mh);
    let number_labels = number_input_labels(state);
    let level_key = unit_draft_key(state, record_id, "level");
    let exp_key = unit_draft_key(state, record_id, "exp");
    let hp_key = unit_draft_key(state, record_id, "hp");
    let max_hp_key = unit_draft_key(state, record_id, "max_hp");
    let level_draft = level_key.as_ref().and_then(|key| {
        state.with(|s| {
            s.drafts
                .get(key)
                .map(|draft| SharedString::from(draft.raw_text.clone()))
        })
    });
    let exp_draft = exp_key.as_ref().and_then(|key| {
        state.with(|s| {
            s.drafts
                .get(key)
                .map(|draft| SharedString::from(draft.raw_text.clone()))
        })
    });
    let hp_draft = hp_key.as_ref().and_then(|key| {
        state.with(|s| {
            s.drafts
                .get(key)
                .map(|draft| SharedString::from(draft.raw_text.clone()))
        })
    });
    let max_hp_draft = max_hp_key.as_ref().and_then(|key| {
        state.with(|s| {
            s.drafts
                .get(key)
                .map(|draft| SharedString::from(draft.raw_text.clone()))
        })
    });
    let (level_label, exp_label, hp_label, max_hp_label) = state.with(|s| {
        (
            s.t("units.level"),
            s.t("units.mastery_exp"),
            s.t("stats.hp"),
            s.t("units.label_max"),
        )
    });

    view()
        .flex_col()
        .w_full()
        .px(px(14.0))
        .py(px(10.0))
        .bg(colors::BG_CARD)
        .rounded_lg()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .w_full()
                .gap(px(12.0))
                // Left Hero Identity
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .min_w(px(0.0))
                        .gap(px(12.0))
                        .child(
                            view()
                                .w(px(36.0))
                                .h(px(36.0))
                                .rounded_md()
                                .bg(colors::BG_CARD_SUBTLE)
                                .border(px(1.0))
                                .border_color(colors::BORDER_DEFAULT)
                                .flex_col()
                                .items_center()
                                .justify_center()
                                .child(icon_swords(20.0)),
                        )
                        .child(
                            view()
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            text(name)
                                                .text_lg()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(colors::TEXT_HEADING)
                                                .truncate(),
                                        )
                                        .child(ui_badge(class_name, BadgeVariant::Accent)),
                                )
                                // Raw PID/JID values stay out of the default surface: they are
                                // implementation identifiers, not information a player needs to
                                // read or edit. The localized name and class already identify the
                                // record.
                                .child(
                                    text(record_summary)
                                        .text_xs()
                                        .text_color(colors::TEXT_MUTED),
                                ),
                        ),
                )
                // Right Stats Micro-Controls (Level, EXP, HP). The cluster takes the remaining
                // width so its fields wrap inside the window instead of running past the edge.
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .flex_1()
                        .min_w(px(0.0))
                        .justify_end()
                        .gap(px(12.0))
                        // Level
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
                                        status_text,
                                        is_dirty,
                                        record_id,
                                        NumericField::UnitLevel,
                                        i64::from(new_lvl),
                                    )
                                },
                            )
                            .display_label(level_label)
                            .initial_draft(level_draft)
                            .on_draft(unit_draft_callback(
                                state,
                                is_dirty,
                                drafts_revision,
                                level_key,
                                record_id,
                                "unit.level",
                            )),
                        ))
                        // EXP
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
                                        status_text,
                                        is_dirty,
                                        record_id,
                                        NumericField::UnitExp,
                                        i64::from(new_exp),
                                    )
                                },
                            )
                            .display_label(exp_label.clone())
                            .initial_draft(exp_draft)
                            .on_draft(unit_draft_callback(
                                state,
                                is_dirty,
                                drafts_revision,
                                exp_key,
                                record_id,
                                "unit.exp",
                            ))
                            .suffix("/99")
                            // The suffix already states the per-level cap; a second range
                            // would repeat it beside the same field.
                            .hide_range(),
                        ))
                        // Current HP
                        .child(ui_number_input(
                            NumberInputProps::new(
                                hp_sig,
                                0u32,
                                999u32,
                                5u32,
                                number_labels.clone(),
                                move |new_hp: u32| {
                                    commit_unit_numeric_edit(
                                        state,
                                        status_text,
                                        is_dirty,
                                        record_id,
                                        NumericField::UnitHpCurrent,
                                        i64::from(new_hp),
                                    )
                                },
                            )
                            .display_label(hp_label)
                            .initial_draft(hp_draft)
                            .on_draft(unit_draft_callback(
                                state,
                                is_dirty,
                                drafts_revision,
                                hp_key,
                                record_id,
                                "unit.hp",
                            )),
                        ))
                        // Some real saves use zero in the encoded cap field. Do not
                        // present an editable "0" cap or imply that zero is healthy.
                        .child(when(move || mh > 0, {
                            let max_hp_key = max_hp_key.clone();
                            move || {
                                ui_number_input(
                                    NumberInputProps::new(
                                        max_hp_sig,
                                        1u32,
                                        999u32,
                                        5u32,
                                        number_labels.clone(),
                                        move |new_max: u32| {
                                            commit_unit_numeric_edit(
                                                state,
                                                status_text,
                                                is_dirty,
                                                record_id,
                                                NumericField::UnitHpMax,
                                                i64::from(new_max),
                                            )
                                        },
                                    )
                                    // "Max" already scopes the field to HP; a second "HP"
                                    // suffix only repeats the name beside the same value.
                                    .display_label(max_hp_label.clone())
                                    .initial_draft(max_hp_draft.clone())
                                    .on_draft(
                                        unit_draft_callback(
                                            state,
                                            is_dirty,
                                            drafts_revision,
                                            max_hp_key.clone(),
                                            record_id,
                                            "unit.max_hp",
                                        ),
                                    ),
                                )
                            }
                        }))
                        .child(when(
                            move || mh == 0,
                            move || {
                                ui_badge(
                                    move || state.with(|s| s.t("units.health_cap_unavailable")),
                                    BadgeVariant::Warning,
                                )
                            },
                        )),
                ),
        )
}

fn commit_unit_numeric_edit(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    record_id: Option<OpaqueRecordId>,
    field: NumericField,
    value: i64,
) -> bool {
    let result = state.with(|s| apply_unit_numeric_edit(s, record_id, field, value));
    is_dirty.set(state.with(|s| s.is_dirty()));
    let succeeded = result.is_ok();
    status_text.set(Some(match result {
        Ok(()) => (state.with(|s| s.t("status.command_succeeded")), false),
        Err(error) => {
            tracing::warn!(?field, value, %error, "unit field edit failed");
            (state.with(|s| s.t("status.command_failed")), true)
        }
    }));
    succeeded
}

fn apply_unit_numeric_edit(
    state: &mut AppState,
    record_id: Option<OpaqueRecordId>,
    field: NumericField,
    value: i64,
) -> Result<(), String> {
    let Some(record_id) = record_id else {
        return Err("Unit record is unavailable.".to_string());
    };
    state
        .apply_record_numeric_edits(record_id, &[(field, value)])
        .map(|_| ())
        .map_err(|error| error.to_string())
}
