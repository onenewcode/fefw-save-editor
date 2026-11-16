//! Player Treasury, Economy Currencies, and Campaign Settings domain view pane.
//!
//! Follows NSH Design Guides & i18n standards:
//! - Complete i18n localization loaded dynamically from YAML bundles
//! - Gold (0..9,999,999), Renown (0..999,999), Karma Shards (0..999,999) with direct numeric inputs
//! - Dynamic campaign settings: Difficulty (Normal/Hard/Maddening), Mode (Casual/Classic), Playthrough
//! - Numeric commits validate and publish through the active workspace session

use fefw_core::app::workspace::NumericField;
use nsh_base::button;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, DraftCallback, NumberInputProps, card_panel, format_integer,
    ui_button, ui_number_input,
};
use crate::views::number_input_labels;

pub fn economy_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let (cur_gold, cur_renown, cur_karma, cur_diff, cur_mode, cur_playthrough) = state.with(|s| {
        let (gold, renown, karma) = s
            .save_file
            .as_ref()
            .and_then(|f| f.economy().ok())
            .flatten()
            .map(|e| (e.gold, e.renown, e.karma_shards))
            .unwrap_or((0, 0, 0));

        let (diff, mode, pt) = s
            .save_file
            .as_ref()
            .and_then(|f| f.settings())
            .map(|set| (set.difficulty, set.mode, set.playthrough))
            .unwrap_or((0, 0, 1));

        (gold, renown, karma, diff, mode, pt)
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
            view()
                .flex_col()
                .gap(px(12.0))
                // Gold Treasury
                .child(currency_control_row(
                    "gold",
                    NumericField::Gold,
                    gold_lbl,
                    gold_sig,
                    9_999_999,
                    1000,
                    gold_suffix,
                    &[50_000, 500_000],
                    gold_reset,
                    state,
                    status_text,
                    is_dirty,
                    |s| s.current_gold(),
                ))
                // Renown
                .child(currency_control_row(
                    "renown",
                    NumericField::Renown,
                    renown_lbl,
                    renown_sig,
                    999_999,
                    500,
                    points_suffix,
                    &[10_000],
                    renown_reset,
                    state,
                    status_text,
                    is_dirty,
                    |s| s.current_renown(),
                ))
                // Karma Shards
                .child(currency_control_row(
                    "karma",
                    NumericField::Karma,
                    karma_lbl,
                    karma_sig,
                    999_999,
                    100,
                    shards_suffix,
                    &[5_000],
                    karma_reset,
                    state,
                    status_text,
                    is_dirty,
                    |s| s.current_karma(),
                ))
                // Quick Max All Preset
                .child(view().flex_row().justify_end().pt(px(6.0)).child(ui_button(
                    state.with(|s| s.t("economy.max_all_currencies")),
                    ButtonVariant::Primary,
                    ButtonSize::Sm,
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
                            state.with(|s| {
                                s.drafts.remove("economy:gold");
                                s.drafts.remove("economy:renown");
                                s.drafts.remove("economy:karma");
                            });
                            is_dirty.set(state.with(|s| s.is_dirty()));
                            state.with(|s| s.refresh_pending_change_count());
                            gold_sig.set(9_999_999);
                            renown_sig.set(999_999);
                            karma_sig.set(999_999);
                            for token in [gold_reset, renown_reset, karma_reset] {
                                token.update(|revision| *revision = revision.wrapping_add(1));
                            }
                        }
                    },
                ))),
        ))
        // 2. Campaign Rules & Settings Card
        .child(card_panel(
            rules_title,
            Some(rules_desc),
            view()
                .flex_col()
                .gap(px(12.0))
                // Difficulty Level
                .child(setting_row(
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
                // Permadeath Mode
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
                // Playthrough Count
                .child(setting_row(
                    pt_lbl.clone(),
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(ui_number_input(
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
                            .accessibility_label(pt_lbl)
                            .on_draft(Box::new(
                                move |opt_text, is_invalid| {
                                    let dirty = state.with(|s| {
                                        if let Some(text) = opt_text {
                                            s.drafts.set_text(
                                                "economy:playthrough",
                                                NumericField::Playthrough.field_id(),
                                                text.to_string(),
                                                false,
                                            );
                                            let validation_error = is_invalid
                                                .then(|| s.t("economy.invalid_playthrough"));
                                            if let (true, Some(d)) = (
                                                is_invalid,
                                                s.drafts.drafts.get_mut("economy:playthrough"),
                                            ) {
                                                d.validation_error = validation_error;
                                            }
                                        } else {
                                            s.drafts.remove("economy:playthrough");
                                        }
                                        s.is_dirty()
                                    });
                                    is_dirty.set(dirty);
                                    state.with(|s| s.refresh_pending_change_count());
                                },
                            )),
                        )),
                )),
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
    presets: &[u32],
    reset_token: Signal<u64>,
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    query_fn: impl Fn(&AppState) -> u32 + Copy + 'static,
) -> impl IntoElement {
    let setting_label = label.into();
    let input_label = setting_label.clone();
    let draft_key = format!("economy:{field_id_str}");
    let draft_key_clone = draft_key.clone();
    let draft_field_id = field.field_id();
    let on_draft: DraftCallback = Box::new(move |opt_text, is_invalid| {
        let dirty = state.with(|s| {
            if let Some(text) = opt_text {
                s.drafts.set_text(
                    &draft_key_clone,
                    draft_field_id.clone(),
                    text.to_string(),
                    false,
                );
                let validation_error = is_invalid.then(|| s.t("economy.invalid_numeric"));
                if let (true, Some(d)) = (is_invalid, s.drafts.drafts.get_mut(&draft_key_clone)) {
                    d.validation_error = validation_error;
                }
            } else {
                s.drafts.remove(&draft_key_clone);
            }
            s.is_dirty()
        });
        is_dirty.set(dirty);
        state.with(|s| s.refresh_pending_change_count());
    });

    let mut row_view = view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(ui_number_input(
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
            .on_draft(on_draft),
        ));

    for &add_amount in presets {
        let btn_label = format!("+{}", format_integer(i64::from(add_amount)));
        let draft_key_preset = draft_key.clone();
        row_view = row_view.child(ui_button(
            btn_label,
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || {
                let next = state.with(|s| (query_fn(s) + add_amount).min(max_val));
                let success_message = state.with(|s| s.t("status.command_succeeded"));
                if publish_numeric_edits(
                    state,
                    status_text,
                    is_dirty,
                    &[(field, i64::from(next))],
                    &success_message,
                ) {
                    state.with(|s| {
                        s.drafts.remove(&draft_key_preset);
                    });
                    is_dirty.set(state.with(|s| s.is_dirty()));
                    state.with(|s| s.refresh_pending_change_count());
                    sig.set(next);
                    reset_token.update(|revision| *revision = revision.wrapping_add(1));
                }
            },
        ));
    }

    let draft_key_max = draft_key;
    let max_label = state.with(|s| {
        s.t("economy.set_max")
            .replace("{max}", &format_integer(i64::from(max_val)))
            .replace("{suffix}", &suffix)
    });
    row_view = row_view.child(ui_button(
        max_label,
        ButtonVariant::Secondary,
        ButtonSize::Sm,
        move || {
            let success_message = state.with(|s| s.t("status.command_succeeded"));
            if publish_numeric_edits(
                state,
                status_text,
                is_dirty,
                &[(field, i64::from(max_val))],
                &success_message,
            ) {
                state.with(|s| {
                    s.drafts.remove(&draft_key_max);
                });
                is_dirty.set(state.with(|s| s.is_dirty()));
                state.with(|s| s.refresh_pending_change_count());
                sig.set(max_val);
                reset_token.update(|revision| *revision = revision.wrapping_add(1));
            }
        },
    ));

    setting_row(setting_label, row_view)
}

fn publish_numeric_edits(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    edits: &[(NumericField, i64)],
    success_message: &str,
) -> bool {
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
    label_fn: impl Fn() -> String + 'static,
    val: u8,
    active: Signal<u8>,
    active_bg: nsh_core::element::AdaptiveColor,
    on_select: impl Fn(u8) + 'static,
) -> impl IntoElement {
    button()
        .px(px(10.0))
        .py(px(4.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(move || {
            if active.get() == val {
                colors::BG_BTN_PRIMARY_HOVER
            } else {
                colors::BORDER_DEFAULT
            }
        })
        .bg(move || {
            if active.get() == val {
                active_bg
            } else {
                colors::BG_BTN_SECONDARY
            }
        })
        .active(|s| s.bg(colors::BG_BTN_PRIMARY_ACTIVE))
        .role(AccessibilityRole::Radio)
        .selected(move || active.get() == val)
        .focus_visible(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .child(
            text(label_fn)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if active.get() == val {
                        colors::TEXT_ON_PRIMARY
                    } else {
                        colors::TEXT_SECONDARY
                    }
                }),
        )
        .on_press(move |_: &()| {
            active.set(val);
            on_select(val);
        })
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
