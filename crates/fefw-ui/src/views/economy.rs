//! Player Treasury, Economy Currencies, and Campaign Settings domain view pane.
//!
//! Follows NSH Design Guides & i18n standards:
//! - Complete i18n localization loaded dynamically from YAML bundles
//! - Gold (0..9,999,999), Renown (0..999,999), Karma Shards (0..999,999) with direct numeric inputs
//! - Dynamic campaign settings: Difficulty (Normal/Hard/Maddening), Mode (Casual/Classic), Playthrough
//! - Numeric commits validate and publish through the active workspace application

use crate::application::workspace::NumericField;
use crate::i18n::EditorLabels;
use nsh_core::prelude::*;

use crate::state::{AppState, FeedbackStore, PreferencesStore, WorkspaceStatus, WorkspaceStore};
use crate::theme::{colors, layout};
use crate::ui::{
    ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, NumberInputProps, ReadOnlyState,
    UnknownReason, segmented_radio, segmented_radio_group, ui_alert_dialog, ui_button,
    ui_number_input,
};
use crate::views::{number_input_labels, numeric_draft};

#[path = "economy_projection.rs"]
pub mod projection;

use self::projection::{CampaignRules, EconomyProjection, EconomyValues, RuleValue};

const SETTING_LABEL_MAX_WIDTH: f32 = 160.0;

pub fn economy_pane(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let confirm_max_open = signal(false);
    let snapshot = state.with(|s| {
        let treasury = s
            .active_save()
            .and_then(|f| f.economy().ok())
            .flatten()
            .map(|e| EconomyValues {
                gold: e.gold,
                renown: e.renown,
                karma_shards: e.karma_shards,
            });
        let rules = s
            .active_save()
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
    let editable = state.with(|app| app.active_file_editable());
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

    view()
        .test_id("economy-form")
        .flex_col()
        .w_full()
        .max_w(px(layout::FORM_MAX_WIDTH))
        .gap_6()
        // 1. Treasury & Currencies Card
        .child(economy_section(
            move || preferences.text("economy.treasury_title"),
            move || preferences.text("economy.treasury_desc"),
            if treasury.is_some() {
                view()
                    .flex_col()
                    .gap_3()
                    .child(
                        view()
                            .flex_col()
                            .gap_3()
                            .child(currency_control_row(
                                "gold",
                                NumericField::Gold,
                                "economy.gold",
                                gold_sig,
                                9_999_999,
                                1000,
                                "economy.suffix_gold",
                                gold_reset,
                                state,
                                feedback,
                                is_dirty,
                            ))
                            .child(currency_control_row(
                                "renown",
                                NumericField::Renown,
                                "economy.renown",
                                renown_sig,
                                999_999,
                                500,
                                "economy.suffix_points",
                                renown_reset,
                                state,
                                feedback,
                                is_dirty,
                            ))
                            .child(currency_control_row(
                                "karma",
                                NumericField::Karma,
                                "economy.karma",
                                karma_sig,
                                999_999,
                                100,
                                "economy.suffix_shards",
                                karma_reset,
                                state,
                                feedback,
                                is_dirty,
                            )),
                    )
                    .child(
                        view().flex_row().justify_end().pt_2().child(
                            ui_button(
                                move || preferences.text("economy.max_all_currencies"),
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                move || confirm_max_open.set(true),
                            )
                            .disabled(!editable),
                        ),
                    )
                    .into_element()
            } else {
                missing_section(state, "economy.treasury_unavailable")
            },
        ))
        // 2. Campaign Rules & Settings Card
        .child(economy_section(
            move || preferences.text("economy.rules_title"),
            move || preferences.text("economy.rules_desc"),
            if let Some(values) = rules {
                let mut body = view().flex_col().gap_3();
                if !values.difficulty.is_known() {
                    body = body.child(unknown_rule_notice(
                        state,
                        preferences.text("economy.difficulty"),
                        values.difficulty,
                    ));
                }
                if !values.mode.is_known() {
                    body = body.child(unknown_rule_notice(
                        state,
                        preferences.text("economy.mode"),
                        values.mode,
                    ));
                }
                if !values.playthrough.is_known() {
                    body = body.child(unknown_rule_notice(
                        state,
                        preferences.text("economy.playthrough"),
                        values.playthrough,
                    ));
                }
                body.child(setting_row(
                    move || preferences.text("economy.difficulty"),
                    segmented_radio_group()
                        .child(segmented_btn(
                            "economy.diff_normal",
                            0,
                            diff_sig,
                            state,
                            feedback,
                            is_dirty,
                        ))
                        .child(segmented_btn(
                            "economy.diff_hard",
                            1,
                            diff_sig,
                            state,
                            feedback,
                            is_dirty,
                        ))
                        .child(segmented_btn(
                            "economy.diff_maddening",
                            2,
                            diff_sig,
                            state,
                            feedback,
                            is_dirty,
                        )),
                ))
                .child(setting_row(
                    move || preferences.text("economy.mode"),
                    segmented_radio_group()
                        .child(mode_toggle_btn(
                            "economy.mode_casual",
                            0,
                            mode_sig,
                            state,
                            feedback,
                            is_dirty,
                        ))
                        .child(mode_toggle_btn(
                            "economy.mode_classic",
                            1,
                            mode_sig,
                            state,
                            feedback,
                            is_dirty,
                        )),
                ))
                .child(setting_row(
                    move || preferences.text("economy.playthrough"),
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(playthrough_control(
                            playthrough_sig,
                            state,
                            feedback,
                            is_dirty,
                        )),
                ))
                .into_element()
            } else {
                missing_section(state, "economy.rules_unavailable")
            },
        ))
        .child(ui_alert_dialog(
            confirm_max_open,
            move || {
                state.with(|s| {
                    let message = s
                        .t("economy.max_all_preview_desc")
                        .replace("{gold}", &gold_sig.get_untracked().to_string())
                        .replace("{renown}", &renown_sig.get_untracked().to_string())
                        .replace("{karma}", &karma_sig.get_untracked().to_string());
                    ConfirmDialogProps::localized(
                        s.t("economy.max_all_currencies"),
                        message,
                        DialogVariant::Warning,
                        s.t("action.confirm"),
                        |key| s.t(key),
                    )
                })
            },
            move || {
                let applied = publish_numeric_edits(
                    state,
                    feedback,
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
                    WorkspaceStore::get()
                        .snapshot
                        .set(state.with(|s| WorkspaceStatus::capture(s)));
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

fn economy_section(
    title: impl IntoReactive<SharedString> + 'static,
    description: impl IntoReactive<SharedString> + 'static,
    content: impl IntoElement,
) -> impl IntoElement {
    view()
        .flex_col()
        .w_full()
        .gap_3()
        .child(
            view()
                .flex_col()
                .gap_1()
                .child(text(title).text_base().font_weight(FontWeight::SEMIBOLD))
                .child(text(description).text_xs().text_color(colors::TEXT_MUTED)),
        )
        .child(content)
}

#[allow(clippy::too_many_arguments)]
fn currency_control_row(
    field_id_str: &'static str,
    field: NumericField,
    label: &'static str,
    sig: Signal<u32>,
    max_val: u32,
    step: u32,
    suffix: &'static str,
    reset_token: Signal<u64>,
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let owner = state.with(|s| s.current_file_id);
    let draft_key = owner.map(|file_id| projection::draft_key(file_id, field_id_str));
    let draft = numeric_draft(
        state,
        is_dirty,
        None,
        draft_key,
        None,
        field.field_id(),
        "economy.invalid_numeric",
    );

    let row_view = view().flex_1().min_w(px(0.0)).child(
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
                        feedback,
                        is_dirty,
                        &[(field, i64::from(val))],
                        &success_message,
                    )
                },
            )
            .accessibility_label(move || preferences.text(label))
            .suffix(move || preferences.text(suffix))
            .reset_token(reset_token)
            .initial_draft(draft.0)
            .on_draft(draft.1),
        )),
    );

    view()
        .flex_row()
        .items_center()
        .gap_4()
        .py_2()
        .border_b_1()
        .border_color(colors::BORDER_SUBTLE)
        .child(
            text(move || preferences.text(label))
                .flex_1()
                .min_w(px(0.0))
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::TEXT_PRIMARY),
        )
        .child(row_view)
}

fn playthrough_control(
    playthrough_sig: Signal<u8>,
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let owner = state.with(|s| s.current_file_id);
    let draft_key = owner.map(|file_id| projection::draft_key(file_id, "playthrough"));
    let draft = numeric_draft(
        state,
        is_dirty,
        None,
        draft_key,
        None,
        NumericField::Playthrough.field_id(),
        "economy.invalid_playthrough",
    );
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
                    feedback,
                    is_dirty,
                    &[(NumericField::Playthrough, i64::from(new_pt))],
                    &state.with(|s| s.t("status.command_succeeded")),
                )
            },
        )
        .accessibility_label(move || preferences.text("economy.playthrough"))
        .initial_draft(draft.0)
        .on_draft(draft.1),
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
    let readonly = ReadOnlyState::Unknown {
        reason: UnknownReason::UnknownValue {
            subject: format!("{label}: {}", value.raw()),
        },
    };
    state.with(|app| EditorLabels::new(&app.i18n).readonly_row(readonly))
}

fn missing_section(state: Stored<AppState>, key: &'static str) -> AnyElement {
    let preferences = PreferencesStore::for_state(state);
    dynamic(move || {
        let readonly = ReadOnlyState::Unknown {
            reason: UnknownReason::MissingMetadata {
                subject: preferences.text(key),
            },
        };
        state.with(|app| EditorLabels::new(&app.i18n).readonly_row(readonly))
    })
    .into_element()
}

fn publish_numeric_edits(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    edits: &[(NumericField, i64)],
    success_message: &str,
) -> bool {
    if !state.with(|app| app.active_file_editable()) {
        let message = state.with(|s| s.t("editor.readonly.read_only"));
        feedback.error(message);
        return false;
    }
    let (result, dirty, status) = state.with(|state| {
        let result = state.apply_numeric_edits(edits).map(|_| ());
        (result, state.is_dirty(), WorkspaceStatus::capture(state))
    });
    WorkspaceStore::get().snapshot.set(status);
    is_dirty.set(dirty);
    let succeeded = result.is_ok();
    match result {
        Ok(()) => feedback.success(success_message.to_owned()),
        Err(error) => {
            tracing::warn!(%error, "numeric edit failed");
            feedback.error(state.with(|state| state.t("status.command_failed")));
        }
    }
    succeeded
}

/// A flexible label and bounded control group aligned with the currency rows.
fn setting_row(
    label: impl IntoReactive<SharedString> + 'static,
    controls: impl IntoElement,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap_4()
        .py_2()
        .border_b_1()
        .border_color(colors::BORDER_SUBTLE)
        .child(
            text(label)
                .flex_1()
                .max_w(px(SETTING_LABEL_MAX_WIDTH))
                .min_w(px(0.0))
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::TEXT_PRIMARY),
        )
        .child(view().flex_1().min_w(px(0.0)).child(controls))
}

fn selectable_btn(
    label_fn: impl Fn() -> String + 'static + Copy,
    val: u8,
    active: Signal<u8>,
    on_select: impl Fn(u8) -> bool + 'static + Copy,
) -> impl IntoElement {
    segmented_radio(
        move || active.get() == val,
        text(label_fn)
            .w_full()
            .min_w(px(0.0))
            .text_sm()
            .text_center()
            .text_color(move || {
                if active.get() == val {
                    colors::TEXT_ON_PRIMARY
                } else {
                    colors::TEXT_SECONDARY
                }
            }),
        move || {
            if on_select(val) {
                active.set(val);
            }
        },
    )
}

fn segmented_btn(
    label_key: &'static str,
    val: u8,
    active: Signal<u8>,
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let field = NumericField::Difficulty;
    let preferences = PreferencesStore::for_state(state);
    selectable_btn(
        move || preferences.text(label_key),
        val,
        active,
        move |v| {
            publish_numeric_edits(
                state,
                feedback,
                is_dirty,
                &[(field, i64::from(v))],
                &state.with(|s| s.t("status.command_succeeded")),
            )
        },
    )
}

fn mode_toggle_btn(
    label_key: &'static str,
    val: u8,
    active: Signal<u8>,
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let field = NumericField::Mode;
    let preferences = PreferencesStore::for_state(state);
    selectable_btn(
        move || preferences.text(label_key),
        val,
        active,
        move |v| {
            publish_numeric_edits(
                state,
                feedback,
                is_dirty,
                &[(field, i64::from(v))],
                &state.with(|s| s.t("status.command_succeeded")),
            )
        },
    )
}
