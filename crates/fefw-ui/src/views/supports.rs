//! Social Relationship Matrix and Affinity milestones view pane.
//!
//! Follows NSH Design Guides & Phase 4 specifications:
//! - Full 238 curated relationship pairs mapped from SaveFile support matrix & catalog
//! - Real-time two-way affinity points editing (0..3200) with automatic rank derivation
//! - Individual conversation unlock badges/toggles (C/B/A/S)
//! - Batch operations: Max All Points (3,200 pts) and Unlock All Conversations
//! - High-speed search by character name + rank filter pills
//! - Paginated DataTable (50 / 100 / 200 per page) preventing UI dropped frames

use std::collections::HashSet;

use nsh_core::prelude::*;

use fefw_core::app::commands::{
    BatchSetSupportPointsCommand, BatchUnlockSupportConversationsCommand,
    SetSupportPairPointsCommand,
};
use fefw_core::app::search::{SearchEngine, SearchResultType};
use fefw_core::domain::support_matrix::SupportMatrixAggregate;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, DataTableLabels, DataTableProps, TableColumnDef,
    card_panel, category_filter_bar, search_input_box, ui_badge, ui_button, ui_data_table,
};

/// Presentation model for a single relationship pair.
#[derive(Debug, Clone, PartialEq)]
struct SupportPairDisplay {
    pair_hash: u32,
    title: String,
    points: u32,
    rank_label: String,
    rank_variant: BadgeVariant,
    conv_c_unlocked: bool,
    conv_b_unlocked: bool,
    conv_a_unlocked: bool,
    conv_s_unlocked: bool,
}

pub fn supports_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    compact: bool,
) -> impl IntoElement {
    let supports_rev = signal(0usize);
    let search_query = signal(String::new());
    let active_filter = signal(0usize);
    let current_page = signal(0usize);
    let page_size = signal(50usize);

    // Filter pills
    let cat_names = state.with(|s| {
        [
            s.t("supports.filter_all"),
            s.t("supports.filter_rank_s"),
            s.t("supports.filter_rank_a"),
            s.t("supports.filter_rank_b"),
            s.t("supports.filter_rank_c"),
            s.t("supports.filter_none"),
        ]
    });
    let filter_bar = category_filter_bar(&cat_names, active_filter, Some(current_page));

    let (
        title_text,
        desc_text,
        search_ph,
        max_all_text,
        unlock_all_text,
        col_pair,
        col_bond,
        col_points,
        col_rank,
        col_conv,
        col_action,
        max_btn_text,
        reset_btn_text,
    ) = state.with(|s| {
        (
            s.t("supports.title"),
            s.t("supports.desc"),
            s.t("supports.search_placeholder"),
            s.t("supports.max_all_points"),
            s.t("supports.unlock_all_conversations"),
            s.t("supports.col_hash"),
            s.t("supports.col_pair"),
            s.t("supports.col_points"),
            s.t("supports.col_rank"),
            s.t("supports.col_conv_status"),
            s.t("supports.col_action"),
            s.t("supports.max_points_btn"),
            s.t("supports.reset_btn"),
        )
    });
    let table_labels = state.with(|s| DataTableLabels {
        empty_message: s.t("supports.empty_filter"),
        summary_template: s.t("table.summary"),
        rows: s.t("table.rows"),
        page_template: s.t("table.page"),
        first: s.t("table.first"),
        previous: s.t("table.previous"),
        next: s.t("table.next"),
        last: s.t("table.last"),
    });

    let top_panel = card_panel(
        title_text,
        Some(desc_text),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(search_input_box(search_ph, search_query))
                    .child(
                        view()
                            .flex_row()
                            .gap(px(8.0))
                            .child(ui_button(
                                max_all_text,
                                ButtonVariant::Primary,
                                ButtonSize::Sm,
                                move || {
                                    let status = state.with(|s| {
                                        let maybe_cmd = {
                                            let cat = s.catalog.read().ok();
                                            cat.map(|c| {
                                                BatchSetSupportPointsCommand::new(
                                                    3200,
                                                    c.support_point_hashes().clone(),
                                                )
                                            })
                                        };
                                        if let Some(cmd) = maybe_cmd {
                                            let _ = s.dispatch_command(Box::new(cmd));
                                        }
                                        s.status_message.clone()
                                    });
                                    status_text.set(status);
                                    supports_rev.set(supports_rev.get().wrapping_add(1));
                                },
                            ))
                            .child(ui_button(
                                unlock_all_text,
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                move || {
                                    let status = state.with(|s| {
                                        let maybe_cmd = {
                                            let cat = s.catalog.read().ok();
                                            if let (Some(save), Some(catalog)) =
                                                (&s.save_file, &cat)
                                            {
                                                let hashes = catalog.support_point_hashes().clone();
                                                if let Some(mat) = save.supports(&hashes) {
                                                    let mut all_flags = Vec::new();
                                                    for &pair_hash in mat.entries.keys() {
                                                        if let Some((raw_a, raw_b)) =
                                                            catalog.support_pair_chars(pair_hash)
                                                        {
                                                            all_flags.push(
                                                                SupportMatrixAggregate::conversation_flag_hash(
                                                                    raw_a, raw_b, "C",
                                                                ),
                                                            );
                                                            all_flags.push(
                                                                SupportMatrixAggregate::conversation_flag_hash(
                                                                    raw_a, raw_b, "B",
                                                                ),
                                                            );
                                                            all_flags.push(
                                                                SupportMatrixAggregate::conversation_flag_hash(
                                                                    raw_a, raw_b, "A",
                                                                ),
                                                            );
                                                            all_flags.push(
                                                                SupportMatrixAggregate::conversation_flag_hash(
                                                                    raw_a, raw_b, "S",
                                                                ),
                                                            );
                                                        }
                                                    }
                                                    Some(
                                                        BatchUnlockSupportConversationsCommand::new(
                                                            all_flags,
                                                        ),
                                                    )
                                                } else {
                                                    None
                                                }
                                            } else {
                                                None
                                            }
                                        };
                                        if let Some(cmd) = maybe_cmd {
                                            let _ = s.dispatch_command(Box::new(cmd));
                                        }
                                        s.status_message.clone()
                                    });
                                    status_text.set(status);
                                    supports_rev.set(supports_rev.get().wrapping_add(1));
                                },
                            )),
                    ),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(filter_bar)
                    .child(
                        text(move || {
                            let _ = supports_rev.get();
                            state.with(|s| {
                                let cat = s.catalog.read().ok();
                                if let (Some(save), Some(catalog)) = (&s.save_file, &cat) {
                                    let hashes = catalog.support_point_hashes();
                                    let count =
                                        save.supports(hashes).map(|m| m.entries.len()).unwrap_or(0);
                                    format!("{}: {count}", s.t("supports.total_pairs"))
                                } else {
                                    String::new()
                                }
                            })
                        })
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_MUTED),
                    ),
            ),
    );

    let data_table_container = dynamic(move || {
        let _ = supports_rev.get();
        let _ = current_page.get();
        let _ = page_size.get();
        let query_str = search_query.get().trim().to_string();
        let filter_idx = active_filter.get();

        // 1. Read real support entries from save file & catalog resolver
        let (pairs_meta, known_hashes) = state.with(|s| {
            let unknown = s.t("supports.unknown");
            let cat = s.catalog.read().ok();
            if let (Some(save), Some(catalog)) = (&s.save_file, &cat) {
                let hashes = catalog.support_point_hashes().clone();
                let matrix = save.supports(&hashes);
                let mut list = Vec::new();

                if let Some(mat) = matrix {
                    // Pre-build active flags set ONCE (O(1) lookups instead of 10,000+ binary parsings)
                    let active_flags: HashSet<u32> = save
                        .flags()
                        .maps
                        .iter()
                        .flat_map(|m| &m.flags)
                        .filter(|f| f.value != 0)
                        .map(|f| f.hash)
                        .collect();

                    let mut sorted_hashes: Vec<u32> = mat.entries.keys().copied().collect();
                    sorted_hashes.sort();

                    for pair_hash in sorted_hashes {
                        if let Some(entry) = mat.entries.get(&pair_hash) {
                            let (raw_a, raw_b) = catalog
                                .support_pair_chars(pair_hash)
                                .unwrap_or((&unknown, &unknown));
                            let name_a =
                                s.catalog_text_or(catalog.support_char_name(raw_a).as_ref(), raw_a);
                            let name_b =
                                s.catalog_text_or(catalog.support_char_name(raw_b).as_ref(), raw_b);
                            let title = format!("{name_a} & {name_b}");

                            let (rank_label, rank_variant) = support_rank_badge(s, entry.points);

                            let h_c =
                                SupportMatrixAggregate::conversation_flag_hash(raw_a, raw_b, "C");
                            let h_b =
                                SupportMatrixAggregate::conversation_flag_hash(raw_a, raw_b, "B");
                            let h_a =
                                SupportMatrixAggregate::conversation_flag_hash(raw_a, raw_b, "A");
                            let h_s =
                                SupportMatrixAggregate::conversation_flag_hash(raw_a, raw_b, "S");

                            let conv_c_unlocked = active_flags.contains(&h_c);
                            let conv_b_unlocked = active_flags.contains(&h_b);
                            let conv_a_unlocked = active_flags.contains(&h_a);
                            let conv_s_unlocked = active_flags.contains(&h_s);

                            list.push(SupportPairDisplay {
                                pair_hash,
                                title,
                                points: entry.points,
                                rank_label,
                                rank_variant,
                                conv_c_unlocked,
                                conv_b_unlocked,
                                conv_a_unlocked,
                                conv_s_unlocked,
                            });
                        }
                    }
                }

                return (list, hashes);
            }
            (Vec::new(), HashSet::new())
        });

        // 2. Fuzzy search index matching
        let matched_hashes: Option<HashSet<u32>> = if query_str.is_empty() {
            None
        } else {
            let mut engine = SearchEngine::new();
            for pair in &pairs_meta {
                engine.add_item(
                    SearchResultType::Unit,
                    &pair.title,
                    &format!("0x{:08X}", pair.pair_hash),
                    pair.pair_hash,
                );
            }
            let results = engine.query(&query_str, 500);
            let mut set = HashSet::with_capacity(results.len());
            for r in results {
                set.insert(r.id);
            }

            let q_lower = query_str.to_lowercase();
            for pair in &pairs_meta {
                if pair.title.to_lowercase().contains(&q_lower) {
                    set.insert(pair.pair_hash);
                }
            }

            Some(set)
        };

        // 3. Filtering by rank & search query
        let filtered_pairs: Vec<SupportPairDisplay> = pairs_meta
            .into_iter()
            .filter(|pair| {
                if let Some(matches) = &matched_hashes
                    && !matches.contains(&pair.pair_hash)
                {
                    return false;
                }

                match filter_idx {
                    0 => true,
                    1 => pair.points >= 3200,
                    2 => (2400..3200).contains(&pair.points),
                    3 => (1600..2400).contains(&pair.points),
                    4 => (800..1600).contains(&pair.points),
                    5 => pair.points < 800,
                    _ => true,
                }
            })
            .collect();

        // Columns specification for DataTable
        let (index_width, pair_width, points_width, rank_width, conversation_width) = if compact {
            (48.0, 190.0, 110.0, 95.0, 135.0)
        } else {
            (60.0, 240.0, 140.0, 120.0, 180.0)
        };
        let columns = vec![
            TableColumnDef::fixed(col_pair.clone(), index_width),
            TableColumnDef::fixed(col_bond.clone(), pair_width),
            TableColumnDef::fixed(col_points.clone(), points_width),
            TableColumnDef::fixed(col_rank.clone(), rank_width),
            TableColumnDef::fixed(col_conv.clone(), conversation_width),
            TableColumnDef::flex(col_action.clone()),
        ];

        let known_hashes_for_rows = known_hashes.clone();
        let max_btn_text_clone = max_btn_text.clone();
        let reset_btn_text_clone = reset_btn_text.clone();
        let labels = DataTableLabels {
            empty_message: table_labels.empty_message.clone(),
            summary_template: table_labels.summary_template.clone(),
            rows: table_labels.rows.clone(),
            page_template: table_labels.page_template.clone(),
            first: table_labels.first.clone(),
            previous: table_labels.previous.clone(),
            next: table_labels.next.clone(),
            last: table_labels.last.clone(),
        };

        ui_data_table(DataTableProps {
            columns,
            items: filtered_pairs,
            current_page,
            page_size,
            labels,
            row_key: Box::new(|pair| format!("support-pair:{:08X}", pair.pair_hash)),
            render_row: Box::new(move |pair: &SupportPairDisplay, row_idx: usize| {
                let pair_hash = pair.pair_hash;
                let cur_pts = pair.points;
                let known = known_hashes_for_rows.clone();
                let known_for_reset = known.clone();
                let max_btn_lbl = max_btn_text_clone.clone();
                let reset_btn_lbl = reset_btn_text_clone.clone();

                let conv_summary = format!(
                    "C:{} B:{} A:{} S:{}",
                    if pair.conv_c_unlocked { "✓" } else { "–" },
                    if pair.conv_b_unlocked { "✓" } else { "–" },
                    if pair.conv_a_unlocked { "✓" } else { "–" },
                    if pair.conv_s_unlocked { "✓" } else { "–" }
                );

                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        view().w(px(index_width)).child(
                            text(format!("#{:02}", row_idx + 1))
                                .text_xs()
                                .font_family("monospace")
                                .text_color(colors::TEXT_MUTED),
                        ),
                    )
                    .child(
                        view().w(px(pair_width)).child(
                            text(pair.title.clone())
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::TEXT_PRIMARY),
                        ),
                    )
                    .child(
                        view().w(px(points_width)).child(
                            text(format!("{} pts", cur_pts))
                                .text_xs()
                                .font_family("monospace")
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::TEXT_PRIMARY),
                        ),
                    )
                    .child(
                        view()
                            .w(px(rank_width))
                            .child(ui_badge(pair.rank_label.clone(), pair.rank_variant)),
                    )
                    .child(
                        view().w(px(conversation_width)).child(
                            text(conv_summary)
                                .text_xs()
                                .font_family("monospace")
                                .text_color(colors::TEXT_SECONDARY),
                        ),
                    )
                    .child(
                        view().flex_1().child(
                            view()
                                .flex_row()
                                .gap(px(6.0))
                                .child(ui_button(
                                    max_btn_lbl,
                                    ButtonVariant::Primary,
                                    ButtonSize::Sm,
                                    move || {
                                        let status = state.with(|s| {
                                            let cmd = SetSupportPairPointsCommand::new(
                                                pair_hash,
                                                3200,
                                                known.clone(),
                                            );
                                            let _ = s.dispatch_command(Box::new(cmd));
                                            s.status_message.clone()
                                        });
                                        status_text.set(status);
                                        supports_rev.set(supports_rev.get().wrapping_add(1));
                                    },
                                ))
                                .child(ui_button(
                                    reset_btn_lbl,
                                    ButtonVariant::Secondary,
                                    ButtonSize::Sm,
                                    move || {
                                        let status = state.with(|s| {
                                            let cmd = SetSupportPairPointsCommand::new(
                                                pair_hash,
                                                0,
                                                known_for_reset.clone(),
                                            );
                                            let _ = s.dispatch_command(Box::new(cmd));
                                            s.status_message.clone()
                                        });
                                        status_text.set(status);
                                        supports_rev.set(supports_rev.get().wrapping_add(1));
                                    },
                                )),
                        ),
                    )
            }),
        })
    });

    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(14.0))
        .child(top_panel)
        .child(view().flex_1().min_h(px(0.0)).child(data_table_container))
}

fn support_rank_badge(state: &AppState, points: u32) -> (String, BadgeVariant) {
    if points >= 3200 {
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
