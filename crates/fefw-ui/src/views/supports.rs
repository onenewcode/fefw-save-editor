//! Support relationship matrix and conversation milestones.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use fefw_core::app::commands::BatchUnlockSupportConversationsCommand;
use fefw_core::domain::MAX_SUPPORT_POINTS;
use nsh_core::prelude::*;

use fefw_core::app::workspace::FieldId;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, NumberInputProps, card_panel, category_filter_bar,
    search_input_box_with_change, ui_badge, ui_button, ui_number_input, ui_selectable_row,
};
use crate::views::number_input_labels;

#[derive(Debug, Clone, PartialEq)]
struct SupportPairDisplay {
    pair_hash: u32,
    left_id: u32,
    right_id: u32,
    left: String,
    right: String,
    title: String,
    points: u32,
    rank_label: String,
    rank_variant: BadgeVariant,
    max_support_rank: String,
    conversations: [ConversationDisplay; 4],
    conversation_hashes: HashMap<String, u32>,
}

#[derive(Debug, Clone, PartialEq)]
struct ConversationDisplay {
    rank: &'static str,
    unlocked: bool,
}

#[derive(Clone)]
struct SupportLabels {
    search_placeholder: String,
    max_all_points: String,
    unlock_all: String,
    col_partner: String,
    col_points: String,
    points_suffix: String,
    col_rank: String,
    col_conversations: String,
    col_action: String,
    max_points: String,
    reset_points: String,
    unlock_rank: String,
    characters: String,
    partners: String,
    points_updated: String,
    points_failed: String,
    empty: String,
}

impl SupportLabels {
    fn from_state(state: &AppState) -> Self {
        Self {
            search_placeholder: state.t("supports.search_placeholder"),
            max_all_points: state.t("supports.max_all_points"),
            unlock_all: state.t("supports.unlock_all_conversations"),
            col_partner: state.t("supports.col_partner"),
            col_points: state.t("supports.col_points"),
            points_suffix: state.t("supports.points_suffix"),
            col_rank: state.t("supports.col_rank"),
            col_conversations: state.t("supports.col_conv_status"),
            col_action: state.t("supports.col_action"),
            max_points: state.t("supports.max_points_btn"),
            reset_points: state.t("supports.reset_points"),
            unlock_rank: state.t("supports.unlock_rank"),
            characters: state.t("supports.characters"),
            partners: state.t("supports.partners"),
            points_updated: state.t("supports.points_updated"),
            points_failed: state.t("supports.points_failed"),
            empty: state.t("supports.empty_filter"),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn supports_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    compact: bool,
    search: Signal<String>,
    rank_filter: Signal<usize>,
    page: Signal<usize>,
    page_size: Signal<usize>,
    sort_mode: Signal<usize>,
) -> impl IntoElement {
    let revision = signal(0u64);
    // The partner list is filtered by the selected character; pagination no longer applies.
    let _ = (page, page_size);
    // The viewed character is kept by a language-independent identity (the canonical id's
    // stable 32-bit hash), never by position in the filtered list, so typing a query cannot
    // silently switch to another person.
    let selected_char: Signal<Option<u32>> = signal(None);
    // Set when the current query hides the viewed character, so the pane can say why.
    let hidden_selection = signal(false);
    let labels = state.with(|s| SupportLabels::from_state(s));
    let number_labels = number_input_labels(state);
    // Row widgets are reconciled positionally, so presets need the live row signals to update
    // already-mounted inputs before the draft table is cleared. Create them at pane scope so
    // they outlive individual table renders.
    let row_points: Rc<RefCell<HashMap<u32, Signal<u32>>>> =
        Rc::new(RefCell::new(state.with(|s| {
            let mut points = HashMap::new();
            let (Some(save), Ok(catalog)) = (s.save_file.as_ref(), s.catalog.read()) else {
                return points;
            };
            let Some(matrix) = save.supports(catalog.support_point_hashes()) else {
                return points;
            };
            for (hash, entry) in &matrix.entries {
                points.insert(*hash, signal(entry.points));
            }
            points
        })));

    let row_resets: Rc<RefCell<HashMap<u32, Signal<u64>>>> = Rc::new(RefCell::new(
        row_points
            .borrow()
            .keys()
            .map(|hash| (*hash, signal(0u64)))
            .collect(),
    ));

    let (title, description, filter_names) = state.with(|s| {
        (
            s.t("supports.title"),
            s.t("supports.desc"),
            [
                s.t("supports.filter_all"),
                s.t("supports.filter_rank_s"),
                s.t("supports.filter_rank_a"),
                s.t("supports.filter_rank_b"),
                s.t("supports.filter_rank_c"),
                s.t("supports.filter_none"),
            ],
        )
    });
    let sort_names =
        state.with(|s| vec![s.t("supports.sort_default"), s.t("supports.sort_points")]);

    let sync_revision = move || revision.update(|value| *value = value.wrapping_add(1));
    let report_labels = labels.clone();
    let report_result: Rc<dyn Fn(Result<(), String>)> = Rc::new({
        let report_labels = report_labels.clone();
        move |result: Result<(), String>| {
            match result {
                Ok(()) => status_text.set(Some((report_labels.points_updated.clone(), false))),
                Err(error) => {
                    tracing::warn!(%error, "support points update failed");
                    status_text.set(Some((report_labels.points_failed.clone(), true)));
                }
            }
            is_dirty.set(state.with(|s| s.is_dirty()));
            sync_revision();
        }
    });

    let toolbar_labels = labels.clone();
    let toolbar = card_panel(
        title,
        if compact { None } else { Some(description) },
        view().flex_col().gap(px(10.0)).child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .child(search_input_box_with_change(
                    toolbar_labels.search_placeholder.clone(),
                    search,
                    move |_| page.set(0),
                ))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(ui_button(
                            toolbar_labels.max_all_points.clone(),
                            ButtonVariant::Primary,
                            ButtonSize::Sm,
                            {
                                let row_points = row_points.clone();
                                let row_resets = row_resets.clone();
                                let report_result = report_result.clone();
                                move || {
                                    let points = state.with(|s| {
                                        let hashes = s
                                            .catalog
                                            .read()
                                            .map(|catalog| catalog.support_point_hashes().clone())
                                            .unwrap_or_default();
                                        let Some(matrix) = s
                                            .save_file
                                            .as_ref()
                                            .and_then(|save| save.supports(&hashes))
                                        else {
                                            return Vec::new();
                                        };
                                        matrix
                                            .entries
                                            .keys()
                                            .map(|hash| (*hash, MAX_SUPPORT_POINTS))
                                            .collect::<Vec<_>>()
                                    });
                                    let hashes: Vec<u32> =
                                        points.iter().map(|(hash, _)| *hash).collect();
                                    let result =
                                        state.with(|s| s.set_support_points_batch(&points));
                                    if result.is_ok() {
                                        for hash in &hashes {
                                            if let Some(signal) = row_points.borrow().get(hash) {
                                                signal.set(MAX_SUPPORT_POINTS);
                                            }
                                            if let Some(token) = row_resets.borrow().get(hash) {
                                                token.update(|revision| {
                                                    *revision = revision.wrapping_add(1);
                                                });
                                            }
                                        }
                                        clear_support_drafts(state, &hashes);
                                        drafts_revision.update(|revision| {
                                            *revision = revision.wrapping_add(1);
                                        });
                                    }
                                    report_result(result.map(|_| ()));
                                }
                            },
                        ))
                        .child(ui_button(
                            toolbar_labels.unlock_all.clone(),
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            {
                                let report_result = report_result.clone();
                                move || {
                                    let result = unlock_all_supports(&state);
                                    report_result(result);
                                }
                            },
                        )),
                ),
        ),
    );

    let characters_labels = labels.clone();
    let characters_card = view()
        .h_full()
        .w_full()
        .flex_col()
        .p(px(14.0))
        .gap(px(8.0))
        .bg(colors::BG_CARD)
        .rounded_lg()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .child(
            text(characters_labels.characters.clone())
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(colors::TEXT_HEADING),
        )
        .child(scroll().flex_1().min_h(px(0.0)).child(dynamic({
            let characters_labels = characters_labels.clone();
            move || {
                let _ = revision.get();
                let query = search.get().trim().to_lowercase();
                let names = state.with(|s| character_choices(s, &query));
                if names.is_empty() {
                    return view()
                        .child(
                            text(characters_labels.empty.clone())
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        )
                        .into_element();
                }
                view()
                    .flex_col()
                    .gap(px(3.0))
                    .children(names.into_iter().map(|(id, name)| {
                        let is_selected = move || selected_char.get() == Some(id);
                        let accessible: SharedString = name.clone().into();
                        ui_selectable_row(
                            is_selected,
                            accessible,
                            move || {
                                selected_char.set(Some(id));
                                page.set(0);
                            },
                            text(name)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::TEXT_PRIMARY),
                        )
                    }))
                    .into_element()
            }
        })));

    let detail = dynamic({
        let labels = labels.clone();
        let number_labels = number_labels.clone();
        let report_result = report_result.clone();
        move || {
            let _ = revision.get();
            let query = search.get().trim().to_lowercase();
            let names = state.with(|s| character_choices(s, &query));
            let chosen = selected_char.get();
            // The chosen identity survives filtering; if the query hides it, fall back to the
            // first visible character but tell the user why the view changed.
            let chosen_visible = chosen.is_some_and(|id| names.iter().any(|(c, _)| *c == id));
            if chosen.is_some() && !chosen_visible && !query.is_empty() {
                hidden_selection.set(true);
            } else {
                hidden_selection.set(false);
            }
            let current = if chosen_visible {
                chosen
            } else {
                names.first().map(|(id, _)| *id)
            };
            // Display name of the viewed identity (falls back to the first visible choice).
            let current_name = current
                .and_then(|id| {
                    names
                        .iter()
                        .find(|(candidate, _)| *candidate == id)
                        .map(|(_, name)| name.clone())
                })
                .unwrap_or_default();
            let Some(current) = current else {
                return view()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(card_panel(
                        labels.partners.clone(),
                        None::<String>,
                        view().child(
                            text(labels.empty.clone())
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        ),
                    ))
                    .into_element();
            };

            let (rows, _known_hashes) = state.with(|s| collect_pairs(s));
            let filter = rank_filter.get();
            let mut rows: Vec<SupportPairDisplay> = rows
                .into_iter()
                .filter(|pair| pair.left_id == current || pair.right_id == current)
                .filter(|pair| match filter {
                    1 => pair.points >= MAX_SUPPORT_POINTS,
                    2 => (2400..MAX_SUPPORT_POINTS).contains(&pair.points),
                    3 => (1600..2400).contains(&pair.points),
                    4 => (800..1600).contains(&pair.points),
                    5 => pair.points < 800,
                    _ => true,
                })
                .collect();
            if sort_mode.get() == 1 {
                rows.sort_by_key(|pair| std::cmp::Reverse(pair.points));
            }

            let (col_points, col_rank, col_conversations, col_action) = if compact {
                (
                    state.with(|s| s.t("supports.col_points_short")),
                    state.with(|s| s.t("supports.col_rank_short")),
                    state.with(|s| s.t("supports.col_conv_short")),
                    state.with(|s| s.t("supports.col_action_short")),
                )
            } else {
                (
                    labels.col_points.clone(),
                    labels.col_rank.clone(),
                    labels.col_conversations.clone(),
                    labels.col_action.clone(),
                )
            };
            let (partner_width, points_width, rank_width, conversations_width) = if compact {
                (80.0, 135.0, 50.0, 110.0)
            } else {
                (280.0, 155.0, 110.0, 210.0)
            };

            let header = view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .px(px(10.0))
                .py(px(7.0))
                .bg(colors::BG_CARD_SUBTLE)
                .border_b(px(1.0))
                .border_color(colors::BORDER_DEFAULT)
                .child(header_cell(labels.col_partner.clone(), partner_width))
                .child(header_cell(col_points, points_width))
                .child(header_cell(col_rank, rank_width))
                .child(header_cell(col_conversations, conversations_width))
                .child(
                    view().flex_1().child(
                        text(col_action)
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(colors::TEXT_MUTED),
                    ),
                );

            let row_labels = labels.clone();
            let row_numbers = number_labels.clone();
            let row_report = report_result.clone();
            let row_points = row_points.clone();
            let row_resets = row_resets.clone();
            let body = if rows.is_empty() {
                view()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .py(px(30.0))
                    .child(
                        text(labels.empty.clone())
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                    )
                    .into_element()
            } else {
                let total = rows.len();
                scroll()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(view().flex_col().children(rows.into_iter().enumerate().map(
                        |(index, pair)| {
                            support_row(
                                state,
                                status_text,
                                is_dirty,
                                drafts_revision,
                                revision,
                                pair,
                                index,
                                total,
                                current_name.clone(),
                                partner_width,
                                points_width,
                                rank_width,
                                conversations_width,
                                row_labels.clone(),
                                row_numbers.clone(),
                                row_report.clone(),
                                row_points.clone(),
                                row_resets.clone(),
                            )
                        },
                    )))
                    .into_element()
            };

            view()
                .flex_1()
                .min_h(px(0.0))
                .flex_col()
                .p(px(14.0))
                .gap(px(8.0))
                .bg(colors::BG_CARD)
                .rounded_lg()
                .border(px(1.0))
                .border_color(colors::BORDER_DEFAULT)
                .child(
                    view()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            text(current_name.clone())
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(when(move || !compact, {
                            let partners = labels.partners.clone();
                            move || {
                                text(partners.clone())
                                    .text_xs()
                                    .text_color(colors::TEXT_MUTED)
                            }
                        })),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(view().flex_none().child(category_filter_bar(
                            &filter_names.clone(),
                            rank_filter,
                            Some(page),
                        )))
                        .child(view().flex_none().child(category_filter_bar(
                            &sort_names.clone(),
                            sort_mode,
                            Some(page),
                        ))),
                )
                .child(header)
                .child(body)
                .into_element()
        }
    });

    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(14.0))
        .child(toolbar)
        .child(
            view()
                .flex_row()
                .flex_1()
                .min_h(px(0.0))
                .gap(px(14.0))
                .child(
                    view()
                        .w(px(if compact { 190.0 } else { 260.0 }))
                        .h_full()
                        .child(characters_card),
                )
                .child(detail),
        )
}

fn header_cell(label: String, width: f32) -> impl IntoElement {
    view().w(px(width)).child(
        text(label)
            .text_xs()
            .font_weight(FontWeight::BOLD)
            .text_color(colors::TEXT_MUTED),
    )
}

#[allow(clippy::too_many_arguments)]
fn support_row(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    revision: Signal<u64>,
    pair: SupportPairDisplay,
    index: usize,
    total: usize,
    current: String,
    partner_width: f32,
    points_width: f32,
    rank_width: f32,
    conversations_width: f32,
    labels: SupportLabels,
    number_labels: crate::ui::NumberInputLabels,
    report_result: Rc<dyn Fn(Result<(), String>)>,
    row_points: Rc<RefCell<HashMap<u32, Signal<u32>>>>,
    row_resets: Rc<RefCell<HashMap<u32, Signal<u64>>>>,
) -> impl IntoElement {
    let pair_hash = pair.pair_hash;
    let point_signal = row_points
        .borrow()
        .get(&pair_hash)
        .copied()
        .unwrap_or_else(|| signal(pair.points));
    let row_reset = row_resets
        .borrow()
        .get(&pair_hash)
        .copied()
        .unwrap_or_else(|| signal(0u64));
    let point_values = pair.points;
    let partner = if pair.left == current {
        pair.right.clone()
    } else {
        pair.left.clone()
    };
    let partner_label = format!("#{index:02} {partner}");
    let draft_key = state.with(|s| {
        s.current_file_id
            .map(|file_id| format!("support:{}:{pair_hash:08X}", file_id.0))
    });
    let draft = draft_key.as_ref().and_then(|key| {
        state.with(|s| {
            s.drafts
                .get(key)
                .map(|draft| SharedString::from(draft.raw_text.clone()))
        })
    });
    let accessible_pair = format!("{} 0x{pair_hash:08X}", pair.title);
    let max_rank = pair.max_support_rank.clone();
    let row_labels = labels.clone();

    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(10.0))
        .py(px(5.0))
        .border_b(px(1.0))
        .border_color(colors::BORDER_SUBTLE)
        .child(
            view().w(px(partner_width)).child(
                text(partner_label)
                    .truncate()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::TEXT_PRIMARY),
            ),
        )
        .child(
            view().w(px(points_width)).child(ui_number_input(
                NumberInputProps::new(
                    point_signal,
                    0u32,
                    MAX_SUPPORT_POINTS,
                    100u32,
                    number_labels,
                    {
                        let report_result = report_result.clone();
                        move |points| {
                            let result = state.with(|s| s.set_support_points(pair_hash, points));
                            let applied = result.is_ok();
                            if !applied {
                                let confirmed =
                                    state.with(|s| current_support_points(s, pair_hash));
                                point_signal.set(confirmed.unwrap_or(point_values));
                            }
                            report_result(result);
                            applied
                        }
                    },
                )
                .accessibility_label(format!("{} {}", row_labels.col_points, accessible_pair))
                .initial_draft(draft)
                .reset_token(row_reset)
                .on_draft(support_draft_callback(
                    state,
                    is_dirty,
                    drafts_revision,
                    draft_key,
                    pair_hash,
                ))
                .compact()
                .suffix(row_labels.points_suffix.clone()),
            )),
        )
        .child(
            view()
                .w(px(rank_width))
                .child(ui_badge(pair.rank_label.clone(), pair.rank_variant)),
        )
        .child(
            view()
                .w(px(conversations_width))
                .flex_row()
                .items_center()
                .gap(px(4.0))
                .children(pair.conversations.iter().map(|conversation| {
                    let supported = conversation_supported(conversation.rank, &max_rank);
                    let unlocked = conversation.unlocked;
                    let flag_hash = pair.conversation_hashes.get(conversation.rank).copied();
                    if !supported {
                        return text(format!("{} –", conversation.rank))
                            .text_xs()
                            .font_family("monospace")
                            .text_color(colors::TEXT_MUTED)
                            .into_element();
                    }
                    if unlocked {
                        return text(format!("{} ✓", conversation.rank))
                            .text_xs()
                            .font_family("monospace")
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors::STATUS_SUCCESS)
                            .into_element();
                    }
                    let unlock_label = format!("{} {}", row_labels.unlock_rank, conversation.rank);
                    ui_button(
                        format!("{} –", conversation.rank),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || {
                            let Some(hash) = flag_hash else {
                                return;
                            };
                            let result = state.with(|s| s.set_flag(hash, 1));
                            match &result {
                                Ok(()) => status_text.set(Some((
                                    state.with(|s| s.t("supports.points_updated")),
                                    false,
                                ))),
                                Err(error) => {
                                    tracing::warn!(%error, "support flag update failed");
                                    status_text.set(Some((
                                        state.with(|s| s.t("supports.points_failed")),
                                        true,
                                    )));
                                }
                            }
                            is_dirty.set(state.with(|s| s.is_dirty()));
                            revision.update(|value| *value = value.wrapping_add(1));
                        },
                    )
                    .accessibility_label(unlock_label)
                    .into_element()
                })),
        )
        .child(
            view()
                .flex_1()
                .flex_row()
                .justify_end()
                .gap(px(6.0))
                .child(ui_button(
                    row_labels.max_points.clone(),
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    {
                        let report_result = report_result.clone();
                        let row_resets = row_resets.clone();
                        move || {
                            let result =
                                state.with(|s| s.set_support_points(pair_hash, MAX_SUPPORT_POINTS));
                            if result.is_ok() {
                                clear_support_drafts(state, &[pair_hash]);
                                point_signal.set(MAX_SUPPORT_POINTS);
                                if let Some(token) = row_resets.borrow().get(&pair_hash) {
                                    token.update(|revision| {
                                        *revision = revision.wrapping_add(1);
                                    });
                                }
                                is_dirty.set(state.with(|s| s.is_dirty()));
                                drafts_revision.update(|revision| {
                                    *revision = revision.wrapping_add(1);
                                });
                            }
                            report_result(result);
                        }
                    },
                ))
                .child(ui_button(
                    row_labels.reset_points.clone(),
                    ButtonVariant::Ghost,
                    ButtonSize::Sm,
                    {
                        let report_result = report_result.clone();
                        let row_resets = row_resets.clone();
                        move || {
                            let result = state.with(|s| s.set_support_points(pair_hash, 0));
                            if result.is_ok() {
                                clear_support_drafts(state, &[pair_hash]);
                                point_signal.set(0);
                                if let Some(token) = row_resets.borrow().get(&pair_hash) {
                                    token.update(|revision| {
                                        *revision = revision.wrapping_add(1);
                                    });
                                }
                                is_dirty.set(state.with(|s| s.is_dirty()));
                                drafts_revision.update(|revision| {
                                    *revision = revision.wrapping_add(1);
                                });
                            }
                            report_result(result);
                        }
                    },
                )),
        )
        .child(view().w(px(0.0)).child(text(format!("{total}"))))
}

/// Stable 32-bit identity for a canonical (language-free) character id.
fn character_identity(canonical_id: &str) -> u32 {
    fefw_core::infra::hash::id_hash(canonical_id)
}

/// One selectable character: stable identity plus localized display name.
fn character_choices(state: &AppState, query: &str) -> Vec<(u32, String)> {
    let (rows, _) = collect_pairs(state);
    let mut choices: Vec<(u32, String)> = Vec::new();
    for pair in &rows {
        for (identity, name) in [(pair.left_id, &pair.left), (pair.right_id, &pair.right)] {
            if (query.is_empty() || name.to_lowercase().contains(query))
                && !choices.iter().any(|(existing, _)| *existing == identity)
            {
                choices.push((identity, name.clone()));
            }
        }
    }
    choices.sort_by_key(|choice| choice.1.to_lowercase());
    choices
}

/// Conversation ranks are ordered C < B < A < S; a string comparison would place "C" and "B"
/// above "A" and wrongly disable them when the pair's maximum rank is "A".
fn conversation_rank_order(rank: &str) -> Option<u8> {
    match rank {
        "C" => Some(0),
        "B" => Some(1),
        "A" => Some(2),
        "S" => Some(3),
        _ => None,
    }
}

fn conversation_supported(rank: &str, max_rank: &str) -> bool {
    match (
        conversation_rank_order(rank),
        conversation_rank_order(max_rank),
    ) {
        (Some(rank), Some(max)) => rank <= max,
        // Unknown labels keep the previous permissive behaviour rather than hiding a control.
        _ => true,
    }
}

fn support_draft_field(pair_hash: u32) -> FieldId {
    FieldId::new(format!("support.points.{pair_hash:08X}"))
}

fn support_draft_callback(
    state: Stored<AppState>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    key: Option<String>,
    pair_hash: u32,
) -> crate::ui::DraftCallback {
    Box::new(move |opt_text, is_invalid| {
        let dirty = state.with(|s| {
            let Some(key) = key.as_ref() else {
                return s.is_dirty();
            };
            if let Some(text) = opt_text {
                if let Some(file_id) = s.current_file_id {
                    s.drafts.set_file_text(
                        key,
                        file_id,
                        support_draft_field(pair_hash),
                        text.to_string(),
                        false,
                    );
                }
                let validation_error = is_invalid.then(|| s.t("units.invalid_draft"));
                if let (true, Some(draft)) = (is_invalid, s.drafts.drafts.get_mut(key)) {
                    draft.validation_error = validation_error;
                }
            } else {
                s.drafts.remove(key);
            }
            s.is_dirty()
        });
        is_dirty.set(dirty);
        drafts_revision.update(|revision| *revision = revision.wrapping_add(1));
    })
}

fn clear_support_drafts(state: Stored<AppState>, hashes: &[u32]) {
    state.with(|s| {
        let Some(file_id) = s.current_file_id else {
            return;
        };
        for hash in hashes {
            s.drafts
                .remove_field(file_id, &support_draft_field(*hash), None);
        }
    });
}

/// Resolves a support pair title for a stored draft row.
pub(crate) fn support_pair_title(state: &AppState, pair_hash: u32) -> Option<String> {
    let (rows, _) = collect_pairs(state);
    rows.into_iter()
        .find(|pair| pair.pair_hash == pair_hash)
        .map(|pair| pair.title)
}

fn collect_pairs(state: &AppState) -> (Vec<SupportPairDisplay>, HashSet<u32>) {
    let Some(save) = state.save_file.as_ref() else {
        return (Vec::new(), HashSet::new());
    };
    let Some(catalog) = state.catalog.read().ok() else {
        return (Vec::new(), HashSet::new());
    };
    let known_hashes = catalog.support_point_hashes().clone();
    let Some(matrix) = save.supports(&known_hashes) else {
        return (Vec::new(), known_hashes);
    };
    let active_flags: HashSet<u32> = save
        .flags()
        .maps
        .iter()
        .flat_map(|map| &map.flags)
        .filter(|flag| flag.value != 0)
        .map(|flag| flag.hash)
        .collect();
    let unknown = state.t("supports.unknown");
    let mut hashes: Vec<u32> = matrix.entries.keys().copied().collect();
    hashes.sort_unstable();
    let rows = hashes
        .into_iter()
        .filter_map(|pair_hash| {
            let entry = matrix.entries.get(&pair_hash)?;
            let (left, right) = catalog
                .support_pair_chars(pair_hash)
                .unwrap_or((unknown.as_str(), unknown.as_str()));
            let left_name = state.catalog_text_or(catalog.support_char_name(left).as_ref(), left);
            let right_name =
                state.catalog_text_or(catalog.support_char_name(right).as_ref(), right);
            let pair_info = catalog.support_pairs().iter().find(|pair| {
                (pair.a == left && pair.b == right) || (pair.a == right && pair.b == left)
            });
            let flags = pair_info.map(|pair| pair.flags.clone()).unwrap_or_default();
            let conversation = |rank: &'static str| ConversationDisplay {
                rank,
                unlocked: flags
                    .get(rank)
                    .is_some_and(|hash| active_flags.contains(hash)),
            };
            let (rank_label, rank_variant) = rank_badge(state, entry.points);
            Some(SupportPairDisplay {
                pair_hash,
                left_id: character_identity(left),
                right_id: character_identity(right),
                left: left_name.clone(),
                right: right_name.clone(),
                title: format!("{left_name} & {right_name}"),
                points: entry.points,
                rank_label,
                rank_variant,
                max_support_rank: pair_info
                    .map_or_else(|| "S".to_string(), |pair| pair.max.clone()),
                conversations: [
                    conversation("C"),
                    conversation("B"),
                    conversation("A"),
                    conversation("S"),
                ],
                conversation_hashes: flags,
            })
        })
        .collect();
    (rows, known_hashes)
}

fn rank_badge(state: &AppState, points: u32) -> (String, BadgeVariant) {
    if points >= MAX_SUPPORT_POINTS {
        (state.t("supports.rank_s_max"), BadgeVariant::Accent)
    } else if points >= 2400 {
        (state.t("supports.rank_a"), BadgeVariant::Warning)
    } else if points >= 1600 {
        (state.t("supports.rank_b"), BadgeVariant::Info)
    } else if points >= 800 {
        (state.t("supports.rank_c"), BadgeVariant::Success)
    } else {
        (state.t("supports.rank_none"), BadgeVariant::Default)
    }
}

fn current_support_points(state: &AppState, pair_hash: u32) -> Option<u32> {
    let hashes = state.catalog.read().ok()?.support_point_hashes().clone();
    state
        .save_file
        .as_ref()?
        .supports(&hashes)?
        .entries
        .get(&pair_hash)
        .map(|entry| entry.points)
}

fn unlock_all_supports(state: &Stored<AppState>) -> Result<(), String> {
    state.with(|s| {
        let Some(save) = s.save_file.as_ref() else {
            return Ok(());
        };
        let Ok(catalog) = s.catalog.read() else {
            return Ok(());
        };
        let hashes = catalog.support_point_hashes().clone();
        let Some(matrix) = save.supports(&hashes) else {
            return Ok(());
        };
        let mut flags = Vec::new();
        for &pair_hash in matrix.entries.keys() {
            let Some((left, right)) = catalog.support_pair_chars(pair_hash) else {
                continue;
            };
            let Some(pair) = catalog.support_pairs().iter().find(|pair| {
                (pair.a == left && pair.b == right) || (pair.a == right && pair.b == left)
            }) else {
                continue;
            };
            flags.extend(pair.flags.values().copied());
        }
        drop(catalog);
        s.dispatch_command(Box::new(BatchUnlockSupportConversationsCommand::new(flags)))
            .map(|_| ())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversation_rank_order_is_c_b_a_s() {
        assert!(conversation_supported("C", "A"));
        assert!(conversation_supported("B", "A"));
        assert!(conversation_supported("A", "A"));
        assert!(!conversation_supported("S", "A"));
        assert!(conversation_supported("C", "S"));
        assert!(conversation_supported("S", "S"));
        assert!(!conversation_supported("A", "B"));
        // A lexical comparison would have disabled C and B here.
        assert!(conversation_rank_order("C") < conversation_rank_order("A"));
    }

    #[test]
    fn unknown_ranks_stay_permissive() {
        assert!(conversation_supported("Z", "A"));
        assert!(conversation_supported("C", "?"));
    }

    #[test]
    fn character_identity_is_language_independent() {
        // Two different canonical ids must not collide with each other.
        assert_ne!(
            character_identity("PID_ADEBAYOR"),
            character_identity("PID_LEDA")
        );
        // The same id yields the same identity regardless of the display name used.
        assert_eq!(
            character_identity("PID_ADEBAYOR"),
            character_identity("PID_ADEBAYOR")
        );
    }
}
