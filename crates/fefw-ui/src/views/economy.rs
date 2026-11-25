//! Player Treasury, Economy Currencies, and Campaign Settings domain view pane.
//!
//! Follows NSH Design Guides & i18n standards:
//! - Complete i18n localization loaded dynamically from YAML bundles
//! - Gold (0..9,999,999), Renown (0..999,999), Karma Shards (0..999,999) with direct numeric inputs
//! - Dynamic campaign settings: Difficulty (Normal/Hard/Maddening), Mode (Casual/Classic), Playthrough
//! - Numeric commits validate and publish through the active workspace session

use crate::application::workspace::NumericField;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, DraftCallback, NumberInputProps,
    card_panel, choice_chip, confirm_dialog, ui_button, ui_number_input,
};
use crate::views::number_input_labels;

#[path = "economy_projection.rs"]
pub mod projection;

use self::projection::{CampaignRules, EconomyProjection, EconomyValues, RuleValue};

pub fn economy_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let confirm_max_open = signal(false);
    let snapshot = state.with(|s| {
        let treasury = s
            .save_file
            .as_ref()
            .and_then(|f| f.economy().ok())
            .flatten()
            .map(|e| EconomyValues {
                gold: e.gold,
                renown: e.renown,
                karma_shards: e.karma_shards,
            });
        let rules = s
            .save_file
            .as_ref()
            .and_then(|f| f.settings())
            .map(|set| CampaignRules {
                difficulty: projection::classify_rule(
                    set.difficulty,
                    &projection::KNOWN_DIFFICULTIES,
                ),
                mode: projection::classify_rule(set.mode, &projection::KNOWN_MODES),
                playthrough: projection::classify_inclusive(set.playthrough, 1, 99),
            });
        EconomyProjection::new(treasury, rules)
    });
    let treasury = snapshot.treasury.value();
    let rules = snapshot.rules.value();
    let editable = state.with(|s| active_file_editable(s));
    let (cur_gold, cur_renown, cur_karma) =
        treasury.map_or((0, 0, 0), |e| (e.gold, e.renown, e.karma_shards));
    let (cur_diff, cur_mode, cur_playthrough) = rules.map_or((0, 0, 1), |r| {
        (r.difficulty.raw(), r.mode.raw(), r.playthrough.raw())
    });

    let gold_sig = signal(cur_gold);
    let renown_sig = signal(cur_renown);
    let karma_sig = signal(cur_karma);
    // Preset buttons must also reset a mounted field that still contains a local draft.
    let gold_reset = signal(0u64);
    let renown_reset = signal(0u64);
    let karma_reset = signal(0u64);
    let diff_sig = signal(cur_diff);
    let mode_sig = signal(cur_mode);
    let playthrough_sig = signal(cur_playthrough);

    let (
        treasury_title,
        treasury_desc,
        rules_title,
        rules_desc,
        gold_lbl,
        renown_lbl,
        karma_lbl,
        diff_lbl,
        mode_lbl,
        pt_lbl,
        gold_suffix,
        points_suffix,
        shards_suffix,
    ) = state.with(|s| {
        (
            s.t("economy.treasury_title"),
            s.t("economy.treasury_desc"),
            s.t("economy.rules_title"),
            s.t("economy.rules_desc"),
            s.t("economy.gold"),
            s.t("economy.renown"),
            s.t("economy.karma"),
            s.t("economy.difficulty"),
            s.t("economy.mode"),
            s.t("economy.playthrough"),
            s.t("economy.suffix_gold"),
            s.t("economy.suffix_points"),
            s.t("economy.suffix_shards"),
        )
    });

    view()
        .flex_col()
        .gap(px(14.0))
        // 1. Treasury & Currencies Card
        .child(card_panel(
            treasury_title,
            Some(treasury_desc),
            if treasury.is_some() {
                view()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        view()
                            .grid()
                            .grid_cols(3)
                            .gap(px(12.0))
                            .child(currency_control_row(
                                "gold",
                                NumericField::Gold,
                                gold_lbl,
                                gold_sig,
                                9_999_999,
                                1000,
                                gold_suffix,
                                gold_reset,
                                state,
                                status_text,
                                is_dirty,
                            ))
                            .child(currency_control_row(
                                "renown",
                                NumericField::Renown,
                                renown_lbl,
                                renown_sig,
                                999_999,
                                500,
                                points_suffix,
                                renown_reset,
                                state,
                                status_text,
                                is_dirty,
                            ))
                            .child(currency_control_row(
                                "karma",
                                NumericField::Karma,
                                karma_lbl,
                                karma_sig,
                                999_999,
                                100,
                                shards_suffix,
                                karma_reset,
                                state,
                                status_text,
                                is_dirty,
                            )),
                    )
                    .child(
                        view().flex_row().justify_end().pt(px(6.0)).child(
                            ui_button(
                                state.with(|s| s.t("economy.max_all_currencies")),
                                ButtonVariant::Primary,
                                ButtonSize::Sm,
                                move || confirm_max_open.set(true),
                            )
                            .disabled(!editable),
                        ),
                    )
                    .into_element()
            } else {
                missing_section(state, "Treasury values are unavailable for this save.")
            },
        ))
        // 2. Campaign Rules & Settings Card
        .child(card_panel(
            rules_title,
            Some(rules_desc),
            if let Some(values) = rules {
                let mut body = view().flex_col().gap(px(12.0));
                if !values.difficulty.is_known() {
                    body = body.child(unknown_rule_notice(
                        state,
                        diff_lbl.clone(),
                        values.difficulty,
                    ));
                }
                if !values.mode.is_known() {
                    body = body.child(unknown_rule_notice(state, mode_lbl.clone(), values.mode));
                }
                if !values.playthrough.is_known() {
                    body = body.child(unknown_rule_notice(
                        state,
                        pt_lbl.clone(),
                        values.playthrough,
                    ));
                }
                body.child(setting_row(
                    diff_lbl,
                    view()
                        .flex_row()
                        .gap(px(6.0))
                        .child(segmented_btn(
                            "economy.diff_normal",
                            0,
                            diff_sig,
                            state,
                            status_text,
                            is_dirty,
                        ))
                        .child(segmented_btn(
                            "economy.diff_hard",
                            1,
                            diff_sig,
                            state,
                            status_text,
                            is_dirty,
                        ))
                        .child(segmented_btn(
                            "economy.diff_maddening",
                            2,
                            diff_sig,
                            state,
                            status_text,
                            is_dirty,
                        )),
                ))
                .child(setting_row(
                    mode_lbl,
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(mode_toggle_btn(
                            "economy.mode_casual",
                            0,
                            mode_sig,
                            state,
                            status_text,
                            is_dirty,
                        ))
                        .child(mode_toggle_btn(
                            "economy.mode_classic",
                            1,
                            mode_sig,
                            state,
                            status_text,
                            is_dirty,
                        )),
                ))
                .child(setting_row(
                    pt_lbl.clone(),
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(playthrough_control(
                            playthrough_sig,
                            pt_lbl,
                            state,
                            status_text,
                            is_dirty,
                        )),
                ))
                .into_element()
            } else {
                missing_section(state, "Campaign rules are unavailable for this save.")
            },
        ))
        .child(confirm_dialog(
            confirm_max_open,
            move || {
                state.with(|s| {
                    let message = s
                        .t("economy.max_all_preview_desc")
                        .replace("{gold}", &gold_sig.get_untracked().to_string())
                        .replace("{renown}", &renown_sig.get_untracked().to_string())
                        .replace("{karma}", &karma_sig.get_untracked().to_string());
                    ConfirmDialogProps {
                        title: s.t("economy.max_all_currencies"),
                        message,
                        variant: DialogVariant::Warning,
                        badge_text: s.t("dialog.warning"),
                        confirm_text: s.t("action.confirm"),
                        cancel_text: s.t("action.cancel"),
                    }
                })
            },
            move || {
                let applied = publish_numeric_edits(
                    state,
                    status_text,
                    is_dirty,
                    &[
                        (NumericField::Gold, 9_999_999),
                        (NumericField::Renown, 999_999),
                        (NumericField::Karma, 999_999),
                    ],
                    &state.with(|s| s.t("status.command_succeeded")),
                );
                if applied {
                    clear_economy_drafts(
                        state,
                        &[
                            NumericField::Gold,
                            NumericField::Renown,
                            NumericField::Karma,
                        ],
                    );
                    is_dirty.set(state.with(|s| s.is_dirty()));
                    state.with(|s| s.refresh_toolbar_snapshot());
                    gold_sig.set(9_999_999);
                    renown_sig.set(999_999);
                    karma_sig.set(999_999);
                    for token in [gold_reset, renown_reset, karma_reset] {
                        token.update(|revision| {
                            *revision = revision.wrapping_add(1);
                        });
                    }
                }
            },
            move || {},
        ))
}

#[allow(clippy::too_many_arguments)]
fn currency_control_row(
    field_id_str: &'static str,
    field: NumericField,
    label: impl Into<String>,
    sig: Signal<u32>,
    max_val: u32,
    step: u32,
    suffix: String,
    reset_token: Signal<u64>,
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let setting_label = label.into();
    let input_label = setting_label.clone();
    let owner = state.with(|s| s.current_file_id);
    let draft_key = owner.map(|file_id| projection::draft_key(file_id, field_id_str));
    let draft_key_clone = draft_key.clone();
    let draft_field_id = field.field_id();
    let initial_draft = draft_key.as_ref().and_then(|key| {
        state.with(|s| {
            s.drafts
                .get(key)
                .map(|draft| SharedString::from(draft.raw_text.clone()))
        })
    });
    let on_draft: DraftCallback = Box::new(move |opt_text, is_invalid| {
        let dirty = state.with(|s| {
            if let Some(text) = opt_text {
                if let (Some(file_id), Some(key)) = (owner, draft_key_clone.as_ref()) {
                    s.drafts.set_file_text(
                        key,
                        file_id,
                        draft_field_id.clone(),
                        text.to_string(),
                        false,
                    );
                    let validation_error = is_invalid.then(|| s.t("economy.invalid_numeric"));
                    if let (true, Some(d)) = (is_invalid, s.drafts.drafts.get_mut(key)) {
                        d.validation_error = validation_error;
                    }
                }
            } else if let Some(key) = draft_key_clone.as_ref() {
                s.drafts.remove(key);
            }
            s.is_dirty()
        });
        is_dirty.set(dirty);
        state.with(|s| s.refresh_toolbar_snapshot());
    });

    // The treasury card uses the prototype's three-column layout: each currency is its own
    // stacked field with the label above and the range hint under the value.
    let row_view = view().w_full().flex_col().gap(px(6.0)).child(
        view().w_full().child(ui_number_input(
            NumberInputProps::new(
                sig,
                0u32,
                max_val,
                step,
                number_input_labels(state),
                move |val| {
                    let success_message = state.with(|s| s.t("status.command_succeeded"));
                    publish_numeric_edits(
                        state,
                        status_text,
                        is_dirty,
                        &[(field, i64::from(val))],
                        &success_message,
                    )
                },
            )
            .accessibility_label(input_label)
            .suffix(suffix.clone())
            .reset_token(reset_token)
            .initial_draft(initial_draft)
            .on_draft(on_draft),
        )),
    );

    view()
        .flex_col()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(10.0))
        .bg(colors::BG_CARD_SUBTLE)
        .rounded_md()
        .child(
            text(setting_label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::TEXT_PRIMARY),
        )
        .child(row_view)
}

fn playthrough_control(
    playthrough_sig: Signal<u8>,
    pt_lbl: String,
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let owner = state.with(|s| s.current_file_id);
    let draft_key = owner.map(|file_id| projection::draft_key(file_id, "playthrough"));
    let draft_key_clone = draft_key.clone();
    let initial_draft = draft_key.as_ref().and_then(|key| {
        state.with(|s| {
            s.drafts
                .get(key)
                .map(|draft| SharedString::from(draft.raw_text.clone()))
        })
    });
    let input_label = pt_lbl.clone();
    ui_number_input(
        NumberInputProps::new(
            playthrough_sig,
            1u8,
            99u8,
            1u8,
            number_input_labels(state),
            move |new_pt| {
                publish_numeric_edits(
                    state,
                    status_text,
                    is_dirty,
                    &[(NumericField::Playthrough, i64::from(new_pt))],
                    &state.with(|s| s.t("status.command_succeeded")),
                )
            },
        )
        .accessibility_label(input_label)
        .initial_draft(initial_draft)
        .on_draft(Box::new(move |opt_text, is_invalid| {
            let dirty = state.with(|s| {
                if let Some(text) = opt_text {
                    if let (Some(file_id), Some(key)) = (owner, draft_key_clone.as_ref()) {
                        s.drafts.set_file_text(
                            key,
                            file_id,
                            NumericField::Playthrough.field_id(),
                            text.to_string(),
                            false,
                        );
                        let validation_error =
                            is_invalid.then(|| s.t("economy.invalid_playthrough"));
                        if let (true, Some(draft)) = (is_invalid, s.drafts.drafts.get_mut(key)) {
                            draft.validation_error = validation_error;
                        }
                    }
                } else if let Some(key) = draft_key_clone.as_ref() {
                    s.drafts.remove(key);
                }
                s.is_dirty()
            });
            is_dirty.set(dirty);
            state.with(|s| s.refresh_toolbar_snapshot());
        })),
    )
}

fn clear_economy_drafts(state: Stored<AppState>, fields: &[NumericField]) {
    state.with(|s| {
        let Some(file_id) = s.current_file_id else {
            return;
        };
        for field in fields {
            s.drafts.remove_field(file_id, &field.field_id(), None);
        }
    });
}

fn unknown_rule_notice(
    state: Stored<AppState>,
    label: String,
    value: RuleValue,
) -> impl IntoElement {
    let unknown = state.with(|s| s.t("files.unknown"));
    view()
        .px(px(12.0))
        .py(px(6.0))
        .rounded_md()
        .bg(colors::BG_CARD_SUBTLE)
        .child(
            text(format!("{label}: {unknown} {}", value.raw()))
                .text_xs()
                .text_color(colors::STATUS_WARNING),
        )
}

fn missing_section(state: Stored<AppState>, fallback: &'static str) -> AnyElement {
    let message = state.with(|s| format!("{}: {fallback}", s.t("files.unknown")));
    view()
        .px(px(12.0))
        .py(px(10.0))
        .rounded_md()
        .bg(colors::BG_CARD_SUBTLE)
        .child(text(message).text_xs().text_color(colors::TEXT_MUTED))
        .into_element()
}

fn publish_numeric_edits(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    edits: &[(NumericField, i64)],
    success_message: &str,
) -> bool {
    if !state.with(|s| active_file_editable(s)) {
        let message = state.with(|s| {
            s.i18n
                .t_with_default("editor.readonly.read_only", "This file is read-only.")
                .to_string()
        });
        status_text.set(Some((message, true)));
        return false;
    }
    let (result, dirty) = state.with(|state| {
        (
            state.apply_numeric_edits(edits).map(|_| ()),
            state.is_dirty(),
        )
    });
    is_dirty.set(dirty);
    let succeeded = result.is_ok();
    status_text.set(Some(match result {
        Ok(()) => (success_message.to_string(), false),
        Err(error) => {
            tracing::warn!(%error, "numeric edit failed");
            (state.with(|state| state.t("status.command_failed")), true)
        }
    }));
    succeeded
}

fn active_file_editable(state: &AppState) -> bool {
    let Some(file_id) = state.current_file_id else {
        return false;
    };
    state
        .session
        .as_ref()
        .and_then(|session| session.get_document(file_id))
        .is_some_and(|document| document.is_domain_editable())
}

/// One labelled form row: the label keeps a stable width so fields align down the card,
/// while the control group starts immediately after it instead of floating at the window edge.
fn setting_row(label: impl Into<String>, controls: impl IntoElement) -> impl IntoElement {
    view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(12.0))
        .px(px(12.0))
        .py(px(8.0))
        .bg(colors::BG_CARD_SUBTLE)
        .rounded_md()
        .child(
            text(label.into())
                .w(px(150.0))
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::TEXT_PRIMARY),
        )
        .child(controls)
}

fn selectable_btn(
    label_fn: impl Fn() -> String + 'static + Copy,
    val: u8,
    active: Signal<u8>,
    active_bg: nsh_core::element::AdaptiveColor,
    on_select: impl Fn(u8) + 'static + Copy,
) -> impl IntoElement {
    choice_chip(
        label_fn,
        move || active.get() == val,
        active_bg,
        move || {
            active.set(val);
            on_select(val);
        },
    )
}

fn segmented_btn(
    label_key: &'static str,
    val: u8,
    active: Signal<u8>,
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let field = NumericField::Difficulty;
    selectable_btn(
        move || state.with(|s| s.t(label_key)),
        val,
        active,
        colors::BG_BTN_PRIMARY,
        move |v| {
            publish_numeric_edits(
                state,
                status_text,
                is_dirty,
                &[(field, i64::from(v))],
                &state.with(|s| s.t("status.command_succeeded")),
            );
        },
    )
}

fn mode_toggle_btn(
    label_key: &'static str,
    val: u8,
    active: Signal<u8>,
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let field = NumericField::Mode;
    let active_bg = if val == 1 {
        colors::BG_BTN_DANGER
    } else {
        colors::BG_BTN_PRIMARY
    };
    selectable_btn(
        move || state.with(|s| s.t(label_key)),
        val,
        active,
        active_bg,
        move |v| {
            publish_numeric_edits(
                state,
                status_text,
                is_dirty,
                &[(field, i64::from(v))],
                &state.with(|s| s.t("status.command_succeeded")),
            );
        },
    )
}
