//! Right Detail: Top Unit Overview Strip with identity, class, level, EXP, and HP controls.
//!
//! Follows NSH Design Guides:
//! - Concentric layout grouping identity and baseline battlefield status
//! - Stable-record numeric inputs for Level, EXP, and HP through the workspace session
//! - Dynamic catalog resolution for character names and class designations

use fefw_core::app::workspace::{NumericField, OpaqueRecordId};
use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, NumberInputProps, icon_swords, ui_badge, ui_button,
    ui_number_input,
};
use crate::views::number_input_labels;
use crate::views::units::{unit_draft_callback, unit_draft_key};

/// Renders the overview strip for the unit at `unit_idx`.
pub fn render_unit_overview(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    unit_idx: usize,
    roster_modal_open: Signal<bool>,
    advanced_open: Signal<bool>,
) -> impl IntoElement {
    // The identity strip names the record in the user's language. Raw PID/JID values stay out of
    // the default surface: they are implementation identifiers, not player-facing information, and
    // they compete with the fields that are actually edited here.
    let (record_id, name, class_name, l, e, h, mh, summary_template) = state.with(|s| {
        let record_id = s.unit_record_id(unit_idx);
        let summary_template = s.t("units.record_summary");
        s.save_file
            .as_ref()
            .and_then(|f| f.unit_at(unit_idx).ok())
            .map(|u| {
                let name = s.unit_name(u.person_id, Some(unit_idx));
                let class_name = s.job_name(u.active_class);
                (
                    record_id,
                    name,
                    class_name,
                    u.level,
                    u.exp,
                    u.hp,
                    u.max_hp,
                    summary_template.clone(),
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
                    summary_template,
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
    let (advanced_label, advanced_title, advanced_desc, advanced_read_only, advanced_close) = state
        .with(|s| {
            (
                s.t("units.advanced_info"),
                s.t("units.advanced_title"),
                s.t("units.advanced_desc"),
                s.t("units.advanced_read_only"),
                s.t("action.dismiss"),
            )
        });
    let advanced_trigger = element_ref();
    let advanced_close_button = element_ref();
    let advanced_was_open = signal(false);
    effect(move || {
        let open = advanced_open.get();
        if advanced_was_open.get() && !open {
            advanced_trigger.focus();
        }
        advanced_was_open.set(open);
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
                                        .child(ui_badge(class_name.clone(), BadgeVariant::Accent)),
                                )
                                // Raw PID/JID values stay out of the default surface: they are
                                // implementation identifiers, not information a player needs to
                                // read or edit. The localized name and class already identify the
                                // record.
                                .child(
                                    text({
                                        let summary_template = summary_template.clone();
                                        let class_name = class_name.clone();
                                        move || {
                                            summary_template
                                                .replace("{level}", &level_sig.get().to_string())
                                                .replace("{class}", &class_name)
                                        }
                                    })
                                    .text_xs()
                                    .text_color(colors::TEXT_MUTED),
                                )
                                .child(
                                    // Keep this background control out of the roster dialogs'
                                    // Tab loops: while one is open it becomes unfocusable.
                                    view()
                                        // Exclude the trigger from every modal Tab loop,
                                        // including its own dialog's.
                                        .focusable(move || {
                                            !roster_modal_open.get() && !advanced_open.get()
                                        })
                                        .role(AccessibilityRole::Button)
                                        .label(advanced_label.clone())
                                        .px(px(8.0))
                                        .py(px(3.0))
                                        .rounded_md()
                                        .border(px(1.0))
                                        .border_color(colors::TRANSPARENT)
                                        .bg(colors::BG_HEADER)
                                        .hover(|style| style.bg(colors::BG_BTN_GHOST_HOVER))
                                        .active(|style| style.bg(colors::BG_BTN_GHOST_HOVER))
                                        .element_ref(&advanced_trigger)
                                        .on_press(move |_: &()| advanced_open.set(true))
                                        .child(
                                            text(advanced_label)
                                                .text_xs()
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(colors::TEXT_SECONDARY),
                                        ),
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
                        .when(mh > 0, |col| {
                            let max_hp_key = max_hp_key.clone();
                            col.child(ui_number_input(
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
                                .on_draft(unit_draft_callback(
                                    state,
                                    is_dirty,
                                    drafts_revision,
                                    max_hp_key.clone(),
                                    record_id,
                                    "unit.max_hp",
                                )),
                            ))
                        })
                        .when(mh == 0, |col| {
                            col.child(ui_badge(
                                move || state.with(|s| s.t("units.health_cap_unavailable")),
                                BadgeVariant::Warning,
                            ))
                        }),
                ),
        )
        .child(when(
            move || advanced_open.get(),
            move || {
                // The app-level Escape hook owns numeric drafts and consumes Escape, so the
                // dialog binds its own newer, consuming Escape and disables the native default.
                on_key_with(
                    "escape",
                    KeyOptions {
                        when: When::Always,
                        pass_through: false,
                        ..KeyOptions::default()
                    },
                    move |_| advanced_open.set(false),
                );
                for keys in ["tab", "shift+tab"] {
                    on_key_with(
                        keys,
                        KeyOptions {
                            when: When::Always,
                            pass_through: false,
                            ..KeyOptions::default()
                        },
                        move |_| advanced_close_button.focus(),
                    );
                }
                let rows = state.with(|s| {
                    let mut rows = Vec::new();
                    if let Some(unit) = s
                        .save_file
                        .as_ref()
                        .and_then(|file| file.unit_at(unit_idx).ok())
                    {
                        rows.push((s.t("units.pid"), format!("0x{:08X}", unit.person_id)));
                        rows.push((
                            s.t("units.active_class"),
                            format!("0x{:08X}", unit.active_class),
                        ));
                        rows.push((
                            s.t("units.advanced_range"),
                            format!("0x{:04X}..0x{:04X}", unit.start, unit.end),
                        ));
                        rows.push((s.t("units.advanced_flags"), format!("0x{:04X}", unit.flags)));
                        rows.push((
                            s.t("units.advanced_progress"),
                            unit.progress
                                .iter()
                                .map(|byte| format!("{byte:02X}"))
                                .collect::<Vec<_>>()
                                .join(" "),
                        ));
                        rows.push((
                            s.t("units.advanced_class_entries"),
                            unit.classes.len().to_string(),
                        ));
                        rows.push((
                            s.t("units.advanced_masteries"),
                            unit.masteries.len().to_string(),
                        ));
                        rows.push((s.t("units.advanced_items"), unit.items.len().to_string()));
                        rows.push((
                            s.t("units.advanced_skill_lists"),
                            unit.skill_lists
                                .iter()
                                .map(|list| list.len().to_string())
                                .collect::<Vec<_>>()
                                .join(" / "),
                        ));
                        if !unit.skill_list_ranges.is_empty() {
                            rows.push((
                                s.t("units.advanced_skill_ranges"),
                                unit.skill_list_ranges
                                    .iter()
                                    .map(|(start, end, _)| format!("0x{start:04X}..0x{end:04X}"))
                                    .collect::<Vec<_>>()
                                    .join(" · "),
                            ));
                        }
                    }
                    rows
                });
                let title = advanced_title.clone();
                let desc = advanced_desc.clone();
                let read_only = advanced_read_only.clone();
                let close_label = advanced_close.clone();
                nsh_base::dialog()
                    .label(title.clone())
                    .close_on_escape(false)
                    .close_on_backdrop_press(false)
                    .close_on_swipe(false)
                    .animation(|| {
                        if reduce_motion() {
                            ModalAnimation::None
                        } else {
                            ModalAnimation::Fade
                        }
                    })
                    .on_open(move |_: &()| advanced_close_button.focus())
                    .flex_1()
                    .bg(colors::BACKDROP.opacity(0.65))
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .p(px(16.0))
                    .child(
                        view()
                            .flex_col()
                            .w(px(540.0))
                            .max_h(relative(0.88))
                            .p(px(20.0))
                            .gap(px(12.0))
                            .bg(colors::BG_CARD)
                            .rounded_lg()
                            .border(px(1.0))
                            .border_color(colors::BORDER_DEFAULT)
                            .child(
                                text(title)
                                    .text_lg()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(colors::TEXT_HEADING),
                            )
                            .child(text(desc).text_xs().text_color(colors::TEXT_MUTED))
                            .child(
                                scroll().max_h(px(320.0)).flex_col().gap(px(6.0)).children(
                                    rows.into_iter()
                                        .map(|(label, value)| advanced_row(label, value)),
                                ),
                            )
                            .child(text(read_only).text_xs().text_color(colors::TEXT_MUTED))
                            .child(
                                view().flex_row().justify_end().w_full().child(
                                    ui_button(
                                        close_label,
                                        ButtonVariant::Secondary,
                                        ButtonSize::Sm,
                                        move || advanced_open.set(false),
                                    )
                                    .element_ref(&advanced_close_button),
                                ),
                            ),
                    )
            },
        ))
}

fn advanced_row(label: String, value: String) -> impl IntoElement {
    view()
        .flex_row()
        .items_start()
        .justify_between()
        .w_full()
        .gap(px(16.0))
        .child(text(label).text_xs().text_color(colors::TEXT_MUTED))
        .child(text(value).text_xs().text_color(colors::TEXT_PRIMARY))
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
