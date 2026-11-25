//! Support relationship matrix and conversation milestones.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use fefw_core::domain::MAX_SUPPORT_POINTS;
use nsh_core::prelude::*;

use crate::application::workspace::FieldId;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, NumberInputProps,
    card_panel, category_filter_bar, confirm_dialog, search_input_box_with_change, ui_badge,
    ui_button, ui_number_input, ui_selectable_row,
};
use crate::views::number_input_labels;

#[path = "supports_projection.rs"]
pub mod projection;

use self::projection::{
    ConversationProjection, ConversationTarget, ConversationWriteCapabilities, FlagOccurrenceFact,
    PhaseState, StageSupport, SupportRank, WriteEligibility,
};

/// Capabilities supplied by the active document scope in the workspace session.
#[must_use]
pub fn application_support_conversation_capabilities(
    state: &AppState,
) -> ConversationWriteCapabilities {
    if active_file_editable(state) {
        let rev = state
            .session
            .as_ref()
            .map_or(1, |session| session.session_revision);
        ConversationWriteCapabilities::verified(rev)
    } else {
        ConversationWriteCapabilities::READ_ONLY
    }
}

#[derive(Debug, Clone, PartialEq)]
struct SupportPairDisplay {
    pair_hash: u32,
    left_id: u32,
    right_id: u32,
    left: String,
    right: String,
    title: String,
    points: u32,
    extra: u32,
    rank_label: String,
    relationship_rank: Option<SupportRank>,
    relationship_label: String,
    relationship_variant: BadgeVariant,
    conversations: [ConversationProjection; 4],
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
            characters: state.t("supports.characters"),
            partners: state.t("supports.partners"),
            points_updated: state.t("supports.points_updated"),
            points_failed: state.t("supports.points_failed"),
            empty: state.t("supports.empty_filter"),
        }
    }
}

/// Root-owned, per-file support view state that can be restored across remounts.
#[derive(Clone, Copy)]
pub struct SupportsViewState {
    pub selected_char: Signal<Option<u32>>,
    pub scroll_offset: Signal<f32>,
}

impl SupportsViewState {
    /// Local fallback used when the caller does not wire root per-file state.
    #[must_use]
    pub fn transient() -> Self {
        Self {
            selected_char: signal(None),
            scroll_offset: signal(0.0),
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
    supports_pane_with_state(
        state,
        status_text,
        is_dirty,
        drafts_revision,
        compact,
        search,
        rank_filter,
        page,
        page_size,
        sort_mode,
        SupportsViewState::transient(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn supports_pane_with_state(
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
    view_state: SupportsViewState,
) -> impl IntoElement {
    let revision = signal(0u64);
    let editable = state.with(|s| active_file_editable(s));
    // The partner list is filtered by the selected character; pagination no longer applies.
    let _ = (page, page_size);
    // The viewed character is kept by a language-independent identity (the canonical id's
    // stable 32-bit hash), never by position in the filtered list, so typing a query cannot
    // silently switch to another person.
    let selected_char = view_state.selected_char;
    let scroll_offset = view_state.scroll_offset;
    let scroll_ref = element_ref();
    let restore_scroll = signal(true);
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

    let confirm_max_points_open = signal(false);
    let confirm_unlock_all_open = signal(false);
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
                s.t("supports.filter_unknown"),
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
                        .child(
                            ui_button(
                                toolbar_labels.max_all_points.clone(),
                                ButtonVariant::Primary,
                                ButtonSize::Sm,
                                move || confirm_max_points_open.set(true),
                            )
                            .disabled(!editable),
                        )
                        .child(
                            ui_button(
                                toolbar_labels.unlock_all.clone(),
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                move || confirm_unlock_all_open.set(true),
                            )
                            .disabled(!editable),
                        ),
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

    let detail_row_points = Rc::clone(&row_points);
    let detail_row_resets = Rc::clone(&row_resets);
    let detail = dynamic({
        let labels = labels.clone();
        let number_labels = number_labels.clone();
        let report_result = report_result.clone();
        let row_points = Rc::clone(&detail_row_points);
        let row_resets = Rc::clone(&detail_row_resets);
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
                    1 => pair.relationship_rank == Some(SupportRank::S),
                    2 => pair.relationship_rank == Some(SupportRank::A),
                    3 => pair.relationship_rank == Some(SupportRank::B),
                    4 => pair.relationship_rank == Some(SupportRank::C),
                    5 => pair.relationship_rank.is_none(),
                    6 => pair
                        .conversations
                        .iter()
                        .any(|c| matches!(c.state, PhaseState::Unknown { .. })),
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
                (80.0, 135.0, 50.0, 150.0)
            } else {
                (280.0, 155.0, 130.0, 220.0)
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
                scroll()
                    .flex_1()
                    .min_h(px(0.0))
                    .element_ref(&scroll_ref)
                    .on_scroll(move |event: &ScrollEvent| {
                        scroll_offset.set(event.offset.y.0);
                    })
                    .on_layout(move |bounds: &Bounds<Points>| {
                        if bounds.size.height.0 > 0.0 && restore_scroll.try_set(false) {
                            let offset = scroll_offset.get_untracked();
                            if offset > 0.0 {
                                spawn(async move {
                                    timer(Duration::from_millis(0)).await;
                                    scroll_ref.scroll_to_offset(px(offset), false);
                                });
                            }
                        }
                    })
                    .child(view().flex_col().children(rows.into_iter().enumerate().map(
                        |(index, pair)| {
                            support_row(
                                state,
                                status_text,
                                revision,
                                is_dirty,
                                drafts_revision,
                                pair,
                                index,
                                compact,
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
                        .w_full()
                        .min_w(px(0.0))
                        .gap(px(8.0))
                        .child(view().flex_1().min_w(px(0.0)).child(category_filter_bar(
                            &filter_names.clone(),
                            rank_filter,
                            Some(page),
                        )))
                        .child(view().flex_none().min_w(px(0.0)).child(category_filter_bar(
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
        .child(confirm_dialog(
            confirm_max_points_open,
            move || {
                state.with(|s| {
                    let count = s
                        .catalog
                        .read()
                        .ok()
                        .and_then(|catalog| {
                            s.save_file
                                .as_ref()?
                                .supports(catalog.support_point_hashes())
                        })
                        .map_or(0, |m| m.entries.len());
                    ConfirmDialogProps {
                        title: s.t("supports.max_all_points"),
                        message: s
                            .t("supports.max_all_points_preview")
                            .replace("{count}", &count.to_string()),
                        variant: DialogVariant::Warning,
                        badge_text: s.t("dialog.warning"),
                        confirm_text: s.t("action.confirm"),
                        cancel_text: s.t("action.cancel"),
                    }
                })
            },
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
                        let Some(matrix) =
                            s.save_file.as_ref().and_then(|save| save.supports(&hashes))
                        else {
                            return Vec::new();
                        };
                        matrix
                            .entries
                            .keys()
                            .map(|hash| (*hash, MAX_SUPPORT_POINTS))
                            .collect::<Vec<_>>()
                    });
                    let hashes: Vec<u32> = points.iter().map(|(hash, _)| *hash).collect();
                    let result = set_support_points_batch_checked(state, &points);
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
            move || {},
        ))
        .child(confirm_dialog(
            confirm_unlock_all_open,
            move || {
                state.with(|s| {
                    let (rows, _) = collect_pairs(s);
                    let mut unlockable = 0usize;
                    let mut skipped = 0usize;
                    for pair in &rows {
                        for conv in &pair.conversations {
                            if conv.set_true.is_allowed()
                                && matches!(conv.target, ConversationTarget::Exact(_))
                            {
                                unlockable += 1;
                            } else if conv.support != StageSupport::NotSupported {
                                skipped += 1;
                            }
                        }
                    }
                    ConfirmDialogProps {
                        title: s.t("supports.unlock_all_conversations"),
                        message: s
                            .t("supports.unlock_all_preview")
                            .replace("{unlockable}", &unlockable.to_string())
                            .replace("{skipped}", &skipped.to_string()),
                        variant: DialogVariant::Warning,
                        badge_text: s.t("dialog.warning"),
                        confirm_text: s.t("action.confirm"),
                        cancel_text: s.t("action.cancel"),
                    }
                })
            },
            move || {
                let (rows, _) = state.with(|s| collect_pairs(s));
                let mut targets = Vec::new();
                for pair in rows {
                    for conv in pair.conversations {
                        if conv.set_true.is_allowed()
                            && let ConversationTarget::Exact(key) = conv.target
                        {
                            targets.push(key);
                        }
                    }
                }
                let result = state.with(|s| {
                    for key in &targets {
                        s.set_flag_at(key.map_index, key.entry_index, key.hash, 1)?;
                    }
                    Ok::<_, String>(())
                });
                is_dirty.set(state.with(|s| s.is_dirty()));
                match result {
                    Ok(()) => {
                        status_text.set(Some((
                            state.with(|s| {
                                s.t("supports.unlocked_count")
                                    .replace("{count}", &targets.len().to_string())
                            }),
                            false,
                        )));
                        sync_revision();
                    }
                    Err(err) => status_text.set(Some((err, true))),
                }
            },
            move || {},
        ))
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
    revision: Signal<u64>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    pair: SupportPairDisplay,
    index: usize,
    compact: bool,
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
    let editable = state.with(|s| active_file_editable(s));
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
            .map(|file_id| projection::draft_key(file_id.0, pair_hash))
    });
    let draft = draft_key.as_ref().and_then(|key| {
        state.with(|s| {
            s.drafts
                .get(key)
                .map(|draft| SharedString::from(draft.raw_text.clone()))
        })
    });
    let accessible_pair = format!(
        "{} 0x{pair_hash:08X} extra 0x{:08X} relationship {}",
        pair.title, pair.extra, pair.relationship_label
    );
    let row_labels = labels.clone();
    let rank_cell = if compact {
        view()
            .w(px(rank_width))
            .child(
                text(format!(
                    "{} {} · {} {}",
                    state.with(|s| s.t("supports.points_level_short")),
                    pair.rank_label,
                    state.with(|s| s.t("supports.relationship_rank_short")),
                    pair.relationship_label
                ))
                .w_full()
                .truncate()
                .text_xs()
                .text_color(colors::TEXT_SECONDARY),
            )
            .into_element()
    } else {
        view()
            .w(px(rank_width))
            .flex_col()
            .gap(px(3.0))
            .child(
                text(format!(
                    "{} {}",
                    state.with(|s| s.t("supports.points_level")),
                    pair.rank_label
                ))
                .w_full()
                .truncate()
                .text_xs()
                .text_color(colors::TEXT_SECONDARY),
            )
            .child(ui_badge(
                format!(
                    "{} {}",
                    state.with(|s| s.t("supports.relationship_rank")),
                    pair.relationship_label
                ),
                pair.relationship_variant,
            ))
            .into_element()
    };

    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .px(px(10.0))
        .py(px(1.0))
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
                            let result = set_support_points_checked(state, pair_hash, points);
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
        .child(rank_cell)
        .child(
            view()
                .w(px(conversations_width))
                .flex_row()
                .items_start()
                .gap(px(4.0))
                .children(pair.conversations.iter().copied().map(|conversation| {
                    conversation_control(
                        state,
                        status_text,
                        is_dirty,
                        revision,
                        conversation,
                        (conversations_width - 12.0) / 4.0,
                    )
                })),
        )
        .child(
            view()
                .flex_1()
                .flex_row()
                .justify_end()
                .gap(px(6.0))
                .child(
                    ui_button(
                        if compact {
                            state.with(|s| s.t("supports.max_points_short"))
                        } else {
                            row_labels.max_points.clone()
                        },
                        ButtonVariant::Secondary,
                        ButtonSize::Sm,
                        {
                            let report_result = report_result.clone();
                            let row_resets = row_resets.clone();
                            move || {
                                let result = set_support_points_checked(
                                    state,
                                    pair_hash,
                                    MAX_SUPPORT_POINTS,
                                );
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
                    )
                    .disabled(!editable)
                    .accessibility_label(row_labels.max_points.clone()),
                )
                .child(
                    ui_button(
                        if compact {
                            state.with(|s| s.t("supports.reset_points_short"))
                        } else {
                            row_labels.reset_points.clone()
                        },
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        {
                            let report_result = report_result.clone();
                            let row_resets = row_resets.clone();
                            move || {
                                let result = set_support_points_checked(state, pair_hash, 0);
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
                    )
                    .disabled(!editable)
                    .accessibility_label(row_labels.reset_points.clone()),
                ),
        )
}

fn conversation_control(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    revision: Signal<u64>,
    conversation: ConversationProjection,
    stage_width: f32,
) -> AnyElement {
    let rank = conversation.rank.as_str();
    let status = match conversation.support {
        StageSupport::NotSupported => state.with(|s| s.t("supports.not_available")),
        StageSupport::Unknown => state.with(|s| s.t("supports.unknown_metadata")),
        StageSupport::Supported => match conversation.state {
            PhaseState::Achieved => state.with(|s| s.t("supports.available")),
            PhaseState::NotReached => state.with(|s| s.t("supports.locked")),
            PhaseState::Unknown { value } => state
                .with(|s| s.t("supports.unknown_state"))
                .replace("{value}", &value.to_string()),
        },
    };
    let status_color = match conversation.state {
        PhaseState::Achieved if conversation.support == StageSupport::Supported => {
            colors::STATUS_SUCCESS
        }
        PhaseState::Unknown { .. } => colors::STATUS_WARNING,
        _ => colors::TEXT_MUTED,
    };
    let (eligibility, target_val) = match conversation.state {
        PhaseState::Achieved => (conversation.set_false, 0),
        PhaseState::NotReached | PhaseState::Unknown { .. } => (conversation.set_true, 1),
    };
    let can_act = matches!(
        (conversation.support, eligibility, conversation.target),
        (
            StageSupport::Supported,
            WriteEligibility::Allowed,
            ConversationTarget::Exact(_)
        )
    );
    let action = if conversation.support == StageSupport::Supported {
        let (label_key, accessible_key) = match conversation.state {
            PhaseState::Achieved => ("supports.cancel_achieved_short", "supports.cancel_achieved"),
            PhaseState::NotReached | PhaseState::Unknown { .. } => {
                ("supports.mark_achieved_short", "supports.mark_achieved")
            }
        };
        let label = state.with(|s| s.t(label_key));
        let accessible = state.with(|s| format!("{} {rank}", s.t(accessible_key)));
        let target_key = match conversation.target {
            ConversationTarget::Exact(key) => Some(key),
            _ => None,
        };
        Some(
            ui_button(label, ButtonVariant::Ghost, ButtonSize::Sm, move || {
                let Some(key) = target_key else {
                    return;
                };
                let result = state
                    .with(|s| s.set_flag_at(key.map_index, key.entry_index, key.hash, target_val));
                is_dirty.set(state.with(|s| s.is_dirty()));
                match result {
                    Ok(()) => {
                        status_text.set(Some((
                            state.with(|s| s.t("status.command_succeeded")),
                            false,
                        )));
                        revision.update(|v| *v = v.wrapping_add(1));
                    }
                    Err(err) => status_text.set(Some((err, true))),
                }
            })
            .disabled(!can_act)
            .accessibility_label(accessible)
            .into_element(),
        )
    } else {
        None
    };
    let reason = (!matches!(
        eligibility,
        WriteEligibility::Allowed
            | WriteEligibility::AlreadyAchieved
            | WriteEligibility::NotAchieved
    ))
    .then(|| write_eligibility_label(state, eligibility));
    conversation_text_row(rank, status, status_color, stage_width, action, reason)
}

fn conversation_text_row(
    rank: &str,
    status: String,
    status_color: nsh_core::element::AdaptiveColor,
    width: f32,
    action: Option<AnyElement>,
    reason: Option<String>,
) -> AnyElement {
    let status = match reason {
        Some(reason) => format!("{status} · {reason}"),
        None => status,
    };
    view()
        .w(px(width))
        .flex_col()
        .gap(px(1.0))
        .child(
            text(format!("{rank} {status}"))
                .w_full()
                .min_w(px(0.0))
                .truncate()
                .text_xs()
                .font_family("monospace")
                .text_color(status_color),
        )
        .children(action)
        .into_element()
}

fn write_eligibility_label(state: Stored<AppState>, eligibility: WriteEligibility) -> String {
    let key = match eligibility {
        WriteEligibility::Unverified => "supports.write_unverified",
        WriteEligibility::CapabilityUnavailable => "supports.capability_unavailable",
        WriteEligibility::StaleCapability => "supports.capability_stale",
        WriteEligibility::Unsupported => "supports.write_unsupported",
        WriteEligibility::MissingTarget => "supports.missing_occurrence",
        WriteEligibility::AmbiguousTarget => "supports.ambiguous_occurrence",
        WriteEligibility::UnknownState => "supports.unknown_state_write",
        WriteEligibility::Allowed
        | WriteEligibility::AlreadyAchieved
        | WriteEligibility::NotAchieved => return String::new(),
    };
    state.with(|s| s.t(key))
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

fn read_only_message(state: Stored<AppState>) -> String {
    state.with(|s| s.t("editor.readonly.read_only"))
}

fn set_support_points_checked(
    state: Stored<AppState>,
    pair_hash: u32,
    points: u32,
) -> Result<(), String> {
    if !state.with(|s| active_file_editable(s)) {
        return Err(read_only_message(state));
    }
    state.with(|s| s.set_support_points(pair_hash, points))
}

fn set_support_points_batch_checked(
    state: Stored<AppState>,
    points: &[(u32, u32)],
) -> Result<(), String> {
    if !state.with(|s| active_file_editable(s)) {
        return Err(read_only_message(state));
    }
    state.with(|s| s.set_support_points_batch(points))
}

/// Stable 32-bit identity for a canonical (language-free) character id.
fn character_identity(canonical_id: &str) -> u32 {
    crate::application::ids::id_hash(canonical_id)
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
    let occurrences = support_flag_occurrences(save);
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
            let max_rank = pair_info.map(|pair| pair.max.as_str());
            let caps = application_support_conversation_capabilities(state);
            let conversations = SupportRank::ALL.map(|rank| {
                projection::project_conversation(
                    rank,
                    max_rank,
                    flags.get(rank.as_str()).copied(),
                    &occurrences,
                    caps,
                )
            });
            let rank_label = point_rank_label(state, entry.points);
            let relationship_rank = projection::relationship_rank(&conversations);
            let (relationship_label, relationship_variant) =
                relationship_badge(state, relationship_rank);
            Some(SupportPairDisplay {
                pair_hash,
                left_id: character_identity(left),
                right_id: character_identity(right),
                left: left_name.clone(),
                right: right_name.clone(),
                title: format!("{left_name} & {right_name}"),
                points: entry.points,
                extra: entry.extra,
                rank_label,
                relationship_rank,
                relationship_label,
                relationship_variant,
                conversations,
            })
        })
        .collect();
    (rows, known_hashes)
}

fn support_flag_occurrences(save: &fefw_core::domain::SaveFile) -> Vec<FlagOccurrenceFact> {
    let registry = save.flags();
    let mut facts = Vec::new();
    for map in &registry.maps {
        let mut occurrences = HashMap::<u32, u32>::new();
        for (entry_index, flag) in map.flags.iter().enumerate() {
            let occurrence = occurrences.entry(flag.hash).or_default();
            facts.push(FlagOccurrenceFact {
                key: projection::FlagOccurrenceKey {
                    map_index: map.map_index,
                    entry_index,
                    occurrence: *occurrence,
                    hash: flag.hash,
                },
                value: flag.value,
                is_wide: flag.is_wide,
            });
            *occurrence += 1;
        }
    }
    facts
}

fn point_rank_label(state: &AppState, points: u32) -> String {
    if points >= MAX_SUPPORT_POINTS {
        state.t("supports.rank_s_max")
    } else if points >= 2400 {
        state.t("supports.rank_a")
    } else if points >= 1600 {
        state.t("supports.rank_b")
    } else if points >= 800 {
        state.t("supports.rank_c")
    } else {
        state.t("supports.rank_none")
    }
}

fn relationship_badge(state: &AppState, rank: Option<SupportRank>) -> (String, BadgeVariant) {
    match rank {
        Some(SupportRank::S) => (state.t("supports.rank_s_max"), BadgeVariant::Accent),
        Some(SupportRank::A) => (state.t("supports.rank_a"), BadgeVariant::Warning),
        Some(SupportRank::B) => (state.t("supports.rank_b"), BadgeVariant::Info),
        Some(SupportRank::C) => (state.t("supports.rank_c"), BadgeVariant::Success),
        None => (state.t("supports.rank_none"), BadgeVariant::Default),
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

#[cfg(test)]
mod tests {
    use super::*;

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
