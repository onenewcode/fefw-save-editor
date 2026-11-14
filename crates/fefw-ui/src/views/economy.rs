//! Player Treasury, Economy Currencies, and Campaign Settings domain view pane.
//!
//! Follows NSH Design Guides & i18n standards:
//! - Complete i18n localization loaded dynamically from YAML bundles
//! - Gold (0..9,999,999), Renown (0..999,999), Karma Shards (0..999,999) with direct numeric inputs
//! - Dynamic campaign settings: Difficulty (Normal/Hard/Maddening), Mode (Casual/Classic), Playthrough
//! - All mutations dispatched through CQRS commands with full Undo/Redo integration

use fefw_core::app::workspace::identity::FieldId;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, DraftCallback, card_panel, ui_button, ui_number_input_with_draft,
};

pub fn economy_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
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
                    gold_lbl,
                    gold_sig,
                    9_999_999,
                    1000,
                    "G",
                    &[("+50,000 G", 50_000), ("+500,000 G", 500_000)],
                    state,
                    status_text,
                    |s, v| s.set_gold(v),
                    |s| s.current_gold(),
                ))
                // Renown
                .child(currency_control_row(
                    "renown",
                    renown_lbl,
                    renown_sig,
                    999_999,
                    500,
                    "pts",
                    &[("+10,000", 10_000)],
                    state,
                    status_text,
                    |s, v| s.set_renown(v),
                    |s| s.current_renown(),
                ))
                // Karma Shards
                .child(currency_control_row(
                    "karma",
                    karma_lbl,
                    karma_sig,
                    999_999,
                    100,
                    "shards",
                    &[("+5,000", 5_000)],
                    state,
                    status_text,
                    |s, v| s.set_karma(v),
                    |s| s.current_karma(),
                ))
                // Quick Max All Preset
                .child(view().flex_row().justify_end().pt(px(6.0)).child(ui_button(
                    "Max All Currencies",
                    ButtonVariant::Primary,
                    ButtonSize::Sm,
                    move || {
                        gold_sig.set(9_999_999);
                        renown_sig.set(999_999);
                        karma_sig.set(999_999);
                        state.with(|s| {
                            s.drafts.remove("economy:gold");
                            s.drafts.remove("economy:renown");
                            s.drafts.remove("economy:karma");
                            s.set_gold(9_999_999);
                            s.set_renown(999_999);
                            s.set_karma(999_999);
                            status_text.set(Some((
                                "Maxed all currencies (Gold, Renown, Karma)".to_string(),
                                false,
                            )));
                        });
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
                        ))
                        .child(segmented_btn(
                            "economy.diff_hard",
                            1,
                            diff_sig,
                            state,
                            status_text,
                        ))
                        .child(segmented_btn(
                            "economy.diff_maddening",
                            2,
                            diff_sig,
                            state,
                            status_text,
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
                        ))
                        .child(mode_toggle_btn(
                            "economy.mode_classic",
                            1,
                            mode_sig,
                            state,
                            status_text,
                        )),
                ))
                // Playthrough Count
                .child(setting_row(
                    pt_lbl,
                    view().flex_row().items_center().gap(px(8.0)).child(
                        ui_number_input_with_draft(
                            playthrough_sig,
                            1u8,
                            99u8,
                            1u8,
                            None,
                            None,
                            Some(Box::new(move |opt_text, is_invalid| {
                                state.with(|s| {
                                    if let Some(text) = opt_text {
                                        s.drafts.set_text(
                                            "economy:playthrough",
                                            FieldId::new("playthrough"),
                                            text.to_string(),
                                            false,
                                        );
                                        if let (true, Some(d)) = (
                                            is_invalid,
                                            s.drafts.drafts.get_mut("economy:playthrough"),
                                        ) {
                                            d.validation_error =
                                                Some("Invalid playthrough count".to_string());
                                        }
                                    } else {
                                        s.drafts.remove("economy:playthrough");
                                    }
                                });
                            })),
                            move |new_pt| {
                                state.with(|s| {
                                    s.set_playthrough(new_pt);
                                    status_text.set(s.status_message.clone());
                                });
                            },
                        ),
                    ),
                )),
        ))
}

#[allow(clippy::too_many_arguments)]
fn currency_control_row(
    field_id_str: &'static str,
    label: impl Into<String>,
    sig: Signal<u32>,
    max_val: u32,
    step: u32,
    suffix: &'static str,
    presets: &[(&'static str, u32)],
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    apply_fn: impl Fn(&mut AppState, u32) + Copy + 'static,
    query_fn: impl Fn(&AppState) -> u32 + Copy + 'static,
) -> impl IntoElement {
    let draft_key = format!("economy:{field_id_str}");
    let draft_key_clone = draft_key.clone();
    let on_draft: Option<DraftCallback> = Some(Box::new(move |opt_text, is_invalid| {
        state.with(|s| {
            if let Some(text) = opt_text {
                s.drafts.set_text(
                    &draft_key_clone,
                    FieldId::new(field_id_str),
                    text.to_string(),
                    false,
                );
                if let (true, Some(d)) = (is_invalid, s.drafts.drafts.get_mut(&draft_key_clone)) {
                    d.validation_error = Some("Invalid numeric value".to_string());
                }
            } else {
                s.drafts.remove(&draft_key_clone);
            }
        });
    }));

    let mut row_view =
        view()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .child(ui_number_input_with_draft(
                sig,
                0u32,
                max_val,
                step,
                None,
                Some(suffix),
                on_draft,
                move |val| {
                    state.with(|s| {
                        apply_fn(s, val);
                        status_text.set(s.status_message.clone());
                    });
                },
            ));

    for &(btn_label, add_amount) in presets {
        let draft_key_preset = draft_key.clone();
        row_view = row_view.child(ui_button(
            btn_label,
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || {
                state.with(|s| {
                    s.drafts.remove(&draft_key_preset);
                    let next = (query_fn(s) + add_amount).min(max_val);
                    apply_fn(s, next);
                    sig.set(next);
                    status_text.set(s.status_message.clone());
                });
            },
        ));
    }

    let draft_key_max = draft_key;
    row_view = row_view.child(ui_button(
        format!("= {max_val} {suffix} (MAX)"),
        ButtonVariant::Primary,
        ButtonSize::Sm,
        move || {
            state.with(|s| {
                s.drafts.remove(&draft_key_max);
                apply_fn(s, max_val);
                sig.set(max_val);
                status_text.set(s.status_message.clone());
            });
        },
    ));

    setting_row(label, row_view)
}

fn setting_row(label: impl Into<String>, controls: impl IntoElement) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(12.0))
        .py(px(8.0))
        .bg(colors::BG_CARD_SUBTLE)
        .rounded_md()
        .child(
            text(label.into())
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
    view()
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
) -> impl IntoElement {
    selectable_btn(
        move || state.with(|s| s.t(label_key)),
        val,
        active,
        colors::BG_BTN_PRIMARY,
        move |v| {
            state.with(|s| {
                s.set_difficulty(v);
                status_text.set(s.status_message.clone());
            });
        },
    )
}

fn mode_toggle_btn(
    label_key: &'static str,
    val: u8,
    active: Signal<u8>,
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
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
            state.with(|s| {
                s.set_mode(v);
                status_text.set(s.status_message.clone());
            });
        },
    )
}
