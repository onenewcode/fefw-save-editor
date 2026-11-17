//! Support relationship matrix and conversation milestones.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use fefw_core::app::commands::BatchUnlockSupportConversationsCommand;
use fefw_core::app::search::{SearchEngine, SearchResultType};
use fefw_core::domain::MAX_SUPPORT_POINTS;
use nsh_core::prelude::*;

use fefw_core::app::workspace::FieldId;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, DataTableLabels, DataTableProps, NumberInputProps,
    TableColumnDef, card_panel, category_filter_bar, search_input_box_with_change, ui_badge,
    ui_button, ui_data_table, ui_number_input,
};
use crate::views::number_input_labels;

#[derive(Debug, Clone, PartialEq)]
struct SupportPairDisplay {
    pair_hash: u32,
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
    col_pair: String,
    col_points: String,
    points_suffix: String,
    col_rank: String,
    col_conversations: String,
    col_action: String,
    max_points: String,
    reset_points: String,
    view_status: String,
    conversation_title: String,
    conversation_description: String,
    available: String,
    locked: String,
    unavailable: String,
    close: String,
    points_updated: String,
    points_failed: String,
    summary: String,
    empty: String,
    rows: String,
    page: String,
    first: String,
    previous: String,
    next: String,
    last: String,
}

impl SupportLabels {
    fn from_state(state: &AppState) -> Self {
        Self {
            search_placeholder: state.t("supports.search_placeholder"),
            max_all_points: state.t("supports.max_all_points"),
            unlock_all: state.t("supports.unlock_all_conversations"),
            col_pair: state.t("supports.col_pair"),
            col_points: state.t("supports.col_points"),
            points_suffix: state.t("supports.points_suffix"),
            col_rank: state.t("supports.col_rank"),
            col_conversations: state.t("supports.col_conv_status"),
            col_action: state.t("supports.col_action"),
            max_points: state.t("supports.max_points_btn"),
            reset_points: state.t("supports.reset_points"),
            view_status: state.t("supports.view_status"),
            conversation_title: state.t("supports.conversation_title"),
            conversation_description: state.t("supports.conversation_desc"),
            available: state.t("supports.available"),
            locked: state.t("supports.locked"),
            unavailable: state.t("supports.not_available"),
            close: state.t("action.close"),
            points_updated: state.t("supports.points_updated"),
            points_failed: state.t("supports.points_failed"),
            summary: state.t("table.summary"),
            empty: state.t("supports.empty_filter"),
            rows: state.t("table.rows"),
            page: state.t("table.page"),
            first: state.t("table.first"),
            previous: state.t("table.previous"),
            next: state.t("table.next"),
            last: state.t("table.last"),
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
    let status_open = signal(false);
    let selected_pair = signal(None::<SupportPairDisplay>);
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
    let report_result = move |result: Result<(), String>| {
        match result {
            Ok(()) => status_text.set(Some((report_labels.points_updated.clone(), false))),
            Err(error) => {
                tracing::warn!(%error, "support points update failed");
                status_text.set(Some((report_labels.points_failed.clone(), true)));
            }
        }
        is_dirty.set(state.with(|s| s.is_dirty()));
        sync_revision();
    };

    let toolbar = card_panel(
        title,
        Some(description),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(10.0))
                    .child(search_input_box_with_change(
                        labels.search_placeholder.clone(),
                        search,
                        move |_| page.set(0),
                    ))
                    .child(
                        view()
                            .flex_row()
                            .gap(px(8.0))
                            .child(ui_button(
                                labels.max_all_points.clone(),
                                ButtonVariant::Primary,
                                ButtonSize::Sm,
                                {
                                    let report_result = report_result.clone();
                                    let row_points = row_points.clone();
                                    let row_resets = row_resets.clone();
                                    move || {
                                        let result = state.with(|s| {
                                            let hashes = s
                                                .catalog
                                                .read()
                                                .ok()
                                                .map(|catalog| {
                                                    catalog.support_point_hashes().clone()
                                                })
                                                .unwrap_or_default();
                                            let points = s
                                                .save_file
                                                .as_ref()
                                                .and_then(|save| save.supports(&hashes))
                                                .map(|matrix| {
                                                    matrix
                                                        .entries
                                                        .keys()
                                                        .map(|hash| (*hash, MAX_SUPPORT_POINTS))
                                                        .collect::<Vec<_>>()
                                                })
                                                .unwrap_or_default();
                                            s.set_support_points_batch(&points)
                                        });
                                        if result.is_ok() {
                                            let hashes: Vec<u32> = state.with(|s| {
                                                s.save_file
                                                    .as_ref()
                                                    .and_then(|save| {
                                                        let catalog = s.catalog.read().ok()?;
                                                        let hashes =
                                                            catalog.support_point_hashes().clone();
                                                        save.supports(&hashes)
                                                    })
                                                    .map(|matrix| {
                                                        matrix.entries.keys().copied().collect()
                                                    })
                                                    .unwrap_or_default()
                                            });
                                            clear_support_drafts(state, &hashes);
                                            for hash in &hashes {
                                                if let Some(signal) = row_points.borrow().get(hash)
                                                {
                                                    signal.set(MAX_SUPPORT_POINTS);
                                                }
                                            }
                                            for hash in &hashes {
                                                if let Some(token) = row_resets.borrow().get(hash) {
                                                    token.update(|revision| {
                                                        *revision = revision.wrapping_add(1);
                                                    });
                                                }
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
                                labels.unlock_all.clone(),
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
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(category_filter_bar(&filter_names, rank_filter, Some(page)))
                    // Order control: the support matrix is a relationship list, so its default
                    // order is the table's existing pair-hash order; points order surfaces the
                    // strongest pairs. Row identity stays the pair hash, never the sorted position.
                    .child(view().flex_none().child(category_filter_bar(
                        &sort_names,
                        sort_mode,
                        Some(page),
                    )))
                    .child(
                        text(move || {
                            let _ = revision.get();
                            state.with(|s| {
                                let Some(catalog) = s.catalog.read().ok() else {
                                    return String::new();
                                };
                                let Some(save) = s.save_file.as_ref() else {
                                    return String::new();
                                };
                                let count = save
                                    .supports(catalog.support_point_hashes())
                                    .map_or(0, |matrix| matrix.entries.len());
                                format!("{}: {count}", s.t("supports.total_pairs"))
                            })
                        })
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_MUTED),
                    ),
            ),
    );

    let table = dynamic({
        let report_result = report_result.clone();
        let labels = labels.clone();
        let number_labels = number_labels.clone();
        move || {
            let _ = revision.get();
            let row_points = row_points.clone();
            let row_resets = row_resets.clone();
            let query = search.get().trim().to_lowercase();
            let filter = rank_filter.get();
            let (rows, _known_hashes) = state.with(|s| collect_pairs(s));
            let matched = if query.is_empty() {
                None
            } else {
                let mut engine = SearchEngine::new();
                for pair in &rows {
                    engine.add_item(
                        SearchResultType::Unit,
                        &pair.title,
                        &format!("0x{:08X}", pair.pair_hash),
                        pair.pair_hash,
                    );
                }
                let mut hashes: HashSet<u32> = engine
                    .query(&query, 500)
                    .into_iter()
                    .map(|result| result.id)
                    .collect();
                for pair in &rows {
                    if pair.title.to_lowercase().contains(&query) {
                        hashes.insert(pair.pair_hash);
                    }
                }
                Some(hashes)
            };

            let mut rows: Vec<_> = rows
                .into_iter()
                .filter(|pair| {
                    matched
                        .as_ref()
                        .is_none_or(|set| set.contains(&pair.pair_hash))
                })
                .filter(|pair| match filter {
                    1 => pair.points >= MAX_SUPPORT_POINTS,
                    2 => (2400..MAX_SUPPORT_POINTS).contains(&pair.points),
                    3 => (1600..2400).contains(&pair.points),
                    4 => (800..1600).contains(&pair.points),
                    5 => pair.points < 800,
                    _ => true,
                })
                .collect();

            // Points order is descending; equal points keep the default (pair-hash) order so the
            // list is stable and no pair moves because another pair changed.
            if sort_mode.get() == 1 {
                rows.sort_by_key(|pair| std::cmp::Reverse(pair.points));
            }

            // At 800pt the row's three action buttons (~240pt) plus the fixed columns used to
            // push "Max Points"/"Reset" past the window edge. The points column keeps its input's
            // intrinsic width (steppers + 4-digit field + suffix ≈ 130pt) and the space comes from
            // the conversations cell, which only shows "C B A S"; long names may wrap to a second
            // line, but no cell is pushed outside its column.
            let (pair_width, points_width, rank_width, conversations_width) = if compact {
                (170.0, 135.0, 80.0, 85.0)
            } else {
                (300.0, 155.0, 110.0, 190.0)
            };
            let columns = vec![
                TableColumnDef::fixed(labels.col_pair.clone(), pair_width),
                TableColumnDef::fixed(labels.col_points.clone(), points_width),
                TableColumnDef::fixed(labels.col_rank.clone(), rank_width),
                TableColumnDef::fixed(labels.col_conversations.clone(), conversations_width),
                TableColumnDef::flex(labels.col_action.clone()),
            ];
            let table_labels = DataTableLabels {
                empty_message: labels.empty.clone(),
                summary_template: labels.summary.clone(),
                rows: labels.rows.clone(),
                page_template: labels.page.clone(),
                first: labels.first.clone(),
                previous: labels.previous.clone(),
                next: labels.next.clone(),
                last: labels.last.clone(),
            };
            let row_labels = labels.clone();
            let row_numbers = number_labels.clone();
            let row_report = report_result.clone();

            ui_data_table(DataTableProps {
                columns,
                items: rows,
                current_page: page,
                page_size,
                labels: table_labels,
                row_key: Box::new(|pair| format!("support-pair:{:08X}", pair.pair_hash)),
                render_row: Box::new(move |pair: &SupportPairDisplay, index: usize| {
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
                    let pair_title = pair.title.clone();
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
                    let pair_for_dialog = pair.clone();
                    let row_labels = row_labels.clone();
                    let row_numbers = row_numbers.clone();
                    let row_report = row_report.clone();
                    let accessible_pair = format!("{} 0x{pair_hash:08X}", pair.title);

                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            view().w(px(pair_width)).child(
                                text(format!("#{:02}  {}", index + 1, pair_title))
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
                                    row_numbers,
                                    {
                                        let row_report = row_report.clone();
                                        move |points| {
                                            let result = state
                                                .with(|s| s.set_support_points(pair_hash, points));
                                            let applied = result.is_ok();
                                            if !applied {
                                                let confirmed = state
                                                    .with(|s| current_support_points(s, pair_hash));
                                                point_signal.set(confirmed.unwrap_or(point_values));
                                            }
                                            row_report(result);
                                            applied
                                        }
                                    },
                                )
                                .accessibility_label(format!(
                                    "{} {}",
                                    row_labels.col_points, accessible_pair
                                ))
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
                                .gap(px(6.0))
                                .children(pair.conversations.iter().map(|conversation| {
                                    text(format!(
                                        "{}:{}",
                                        conversation.rank,
                                        if conversation.unlocked { "✓" } else { "–" }
                                    ))
                                    .text_xs()
                                    .font_family("monospace")
                                    .text_color(
                                        if conversation.unlocked {
                                            colors::STATUS_SUCCESS
                                        } else {
                                            colors::TEXT_MUTED
                                        },
                                    )
                                })),
                        )
                        .child(
                            view()
                                .flex_1()
                                .flex_row()
                                .justify_end()
                                .gap(px(6.0))
                                .child(ui_button(
                                    row_labels.view_status.clone(),
                                    ButtonVariant::Ghost,
                                    ButtonSize::Sm,
                                    {
                                        let pair_for_dialog = pair_for_dialog.clone();
                                        move || {
                                            selected_pair.set(Some(pair_for_dialog.clone()));
                                            status_open.set(true);
                                        }
                                    },
                                ))
                                .child(ui_button(
                                    row_labels.max_points.clone(),
                                    ButtonVariant::Secondary,
                                    ButtonSize::Sm,
                                    {
                                        let row_report = row_report.clone();
                                        let row_resets = row_resets.clone();
                                        move || {
                                            let result = state.with(|s| {
                                                s.set_support_points(pair_hash, MAX_SUPPORT_POINTS)
                                            });
                                            if result.is_ok() {
                                                clear_support_drafts(state, &[pair_hash]);
                                                point_signal.set(MAX_SUPPORT_POINTS);
                                                if let Some(token) =
                                                    row_resets.borrow().get(&pair_hash)
                                                {
                                                    token.update(|revision| {
                                                        *revision = revision.wrapping_add(1);
                                                    });
                                                }
                                                is_dirty.set(state.with(|s| s.is_dirty()));
                                                drafts_revision.update(|revision| {
                                                    *revision = revision.wrapping_add(1);
                                                });
                                            }
                                            row_report(result);
                                        }
                                    },
                                ))
                                .child(ui_button(
                                    row_labels.reset_points.clone(),
                                    ButtonVariant::Ghost,
                                    ButtonSize::Sm,
                                    {
                                        let row_report = row_report.clone();
                                        let row_resets = row_resets.clone();
                                        move || {
                                            let result =
                                                state.with(|s| s.set_support_points(pair_hash, 0));
                                            if result.is_ok() {
                                                clear_support_drafts(state, &[pair_hash]);
                                                point_signal.set(0);
                                                if let Some(token) =
                                                    row_resets.borrow().get(&pair_hash)
                                                {
                                                    token.update(|revision| {
                                                        *revision = revision.wrapping_add(1);
                                                    });
                                                }
                                                is_dirty.set(state.with(|s| s.is_dirty()));
                                                drafts_revision.update(|revision| {
                                                    *revision = revision.wrapping_add(1);
                                                });
                                            }
                                            row_report(result);
                                        }
                                    },
                                )),
                        )
                }),
            })
        }
    });

    let dialog_labels = labels.clone();
    let dialog = dynamic(move || {
        // The modal is mounted only while it is open; closing it must remove the surface, not
        // just reset its internal state.
        if !status_open.get() {
            return view().into_element();
        }
        let Some(pair) = selected_pair.get() else {
            return view().into_element();
        };
        conversation_dialog(
            state,
            status_text,
            is_dirty,
            status_open,
            pair,
            dialog_labels.clone(),
            revision,
        )
        .into_element()
    });

    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(14.0))
        .child(toolbar)
        .child(view().flex_1().min_h(px(0.0)).child(table))
        .child(dialog)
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

fn conversation_dialog(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    open: Signal<bool>,
    pair: SupportPairDisplay,
    labels: SupportLabels,
    revision: Signal<u64>,
) -> impl IntoElement {
    let current_points = state
        .with(|s| current_support_points(s, pair.pair_hash))
        .unwrap_or(0);
    let close = labels.close.clone();
    let pair_title = pair.title.clone();
    let max_rank = pair.max_support_rank.clone();
    crate::ui::editor_dialog(pair_title.clone(), move || open.set(false))
        .flex_col()
        .gap(px(12.0))
        .child(
            text(labels.conversation_title.clone())
                .text_base()
                .font_weight(FontWeight::BOLD)
                .text_color(colors::TEXT_HEADING),
        )
        .child(
            text(format!(
                "{pair_title} · {current_points} / {MAX_SUPPORT_POINTS}"
            ))
            .text_xs()
            .text_color(colors::TEXT_MUTED),
        )
        .child(
            text(labels.conversation_description.clone())
                .text_xs()
                .text_color(colors::TEXT_SECONDARY),
        )
        .children(pair.conversations.iter().cloned().map(|conversation| {
            let supported = max_rank == "S" || conversation.rank <= max_rank.as_str();
            let label = if !supported {
                labels.unavailable.clone()
            } else if conversation.unlocked {
                labels.available.clone()
            } else {
                labels.locked.clone()
            };
            let flag_hash = pair.conversation_hashes.get(conversation.rank).copied();
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .p(px(8.0))
                .rounded_md()
                .bg(colors::BG_CARD)
                .border(px(1.0))
                .border_color(colors::BORDER_DEFAULT)
                .child(
                    text(conversation.rank)
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_PRIMARY),
                )
                .child(text(label).text_sm().text_color(if !supported {
                    colors::TEXT_MUTED
                } else if conversation.unlocked {
                    colors::STATUS_SUCCESS
                } else {
                    colors::TEXT_SECONDARY
                }))
                .child(when(
                    move || supported && !conversation.unlocked && flag_hash.is_some(),
                    move || {
                        ui_button(
                            state.with(|s| s.t("supports.unlock_rank")),
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || {
                                let Some(hash) = flag_hash else {
                                    return;
                                };
                                let result = state.with(|s| s.set_flag(hash, 1));
                                match result {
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
                                open.set(false);
                            },
                        )
                    },
                ))
        }))
        .child(view().flex_row().justify_end().child(ui_button(
            close,
            ButtonVariant::Secondary,
            ButtonSize::Md,
            move || open.set(false),
        )))
}
