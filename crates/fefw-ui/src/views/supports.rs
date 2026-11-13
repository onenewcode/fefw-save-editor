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
    BadgeVariant, ButtonSize, ButtonVariant, DataTableProps, TableColumnDef, card_panel,
    category_filter_bar, search_input_box, ui_badge, ui_button, ui_data_table, ui_number_input,
};

/// Presentation model for a single relationship pair.
#[derive(Debug, Clone)]
struct SupportPairDisplay {
    pair_hash: u32,
    title: String,
    points: u32,
    rank_label: &'static str,
    rank_variant: BadgeVariant,
    conv_c_unlocked: bool,
    conv_b_unlocked: bool,
    conv_a_unlocked: bool,
    conv_s_unlocked: bool,
}

pub fn supports_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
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
            s.t("supports.col_unit_a"),
            s.t("supports.col_points"),
            s.t("supports.col_rank"),
            s.t("supports.col_conv_status"),
            s.t("supports.col_action"),
            s.t("supports.max_points_btn"),
            s.t("supports.reset_btn"),
        )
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
                                    state.with(|s| {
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
                                            status_text.set(s.status_message.clone());
                                        }
                                    });
                                    supports_rev.set(supports_rev.get().wrapping_add(1));
                                },
                            ))
                            .child(ui_button(
                                unlock_all_text,
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                move || {
                                    state.with(|s| {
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
                                            status_text.set(s.status_message.clone());
                                        }
                                    });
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
                                    format!("Total pairs: {count}")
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
            let cat = s.catalog.read().ok();
            if let (Some(save), Some(catalog)) = (&s.save_file, &cat) {
                let hashes = catalog.support_point_hashes().clone();
                let matrix = save.supports(&hashes);
                let mut list = Vec::new();

                if let Some(mat) = matrix {
                    let mut sorted_hashes: Vec<u32> = mat.entries.keys().copied().collect();
                    sorted_hashes.sort();

                    for pair_hash in sorted_hashes {
                        if let Some(entry) = mat.entries.get(&pair_hash) {
                            let (raw_a, raw_b) = catalog
                                .support_pair_chars(pair_hash)
                                .unwrap_or(("Unknown", "Unknown"));
                            let name_a = catalog.support_char_name(raw_a);
                            let name_b = catalog.support_char_name(raw_b);
                            let title = format!("{name_a} & {name_b}");

                            let (rank_label, rank_variant) = support_rank_badge(entry.points);

                            // Conversation flags
                            let h_c =
                                SupportMatrixAggregate::conversation_flag_hash(raw_a, raw_b, "C");
                            let h_b =
                                SupportMatrixAggregate::conversation_flag_hash(raw_a, raw_b, "B");
                            let h_a =
                                SupportMatrixAggregate::conversation_flag_hash(raw_a, raw_b, "A");
                            let h_s =
                                SupportMatrixAggregate::conversation_flag_hash(raw_a, raw_b, "S");

                            let conv_c_unlocked = save.get_flag_value(h_c).unwrap_or(0) != 0;
                            let conv_b_unlocked = save.get_flag_value(h_b).unwrap_or(0) != 0;
                            let conv_a_unlocked = save.get_flag_value(h_a).unwrap_or(0) != 0;
                            let conv_s_unlocked = save.get_flag_value(h_s).unwrap_or(0) != 0;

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
        let columns = vec![
            TableColumnDef::fixed(col_pair.clone(), 60.0),
            TableColumnDef::fixed(col_bond.clone(), 240.0),
            TableColumnDef::fixed(col_points.clone(), 160.0),
            TableColumnDef::fixed(col_rank.clone(), 120.0),
            TableColumnDef::fixed(col_conv.clone(), 180.0),
            TableColumnDef::flex(col_action.clone()),
        ];

        let known_hashes_for_rows = known_hashes.clone();
        let max_btn_text_clone = max_btn_text.clone();
        let reset_btn_text_clone = reset_btn_text.clone();

        ui_data_table(DataTableProps {
            columns,
            items: filtered_pairs,
            current_page,
            page_size,
            empty_message: "No support pairs match current filter or search criteria.",
            render_row: Box::new(move |pair: &SupportPairDisplay, row_idx: usize| {
                let pair_hash = pair.pair_hash;
                let cur_pts = pair.points;
                let pts_sig = signal(cur_pts);
                let known = known_hashes_for_rows.clone();

                let conv_badges = view()
                    .flex_row()
                    .items_center()
                    .gap(px(4.0))
                    .child(ui_badge(
                        "C",
                        if pair.conv_c_unlocked {
                            BadgeVariant::Success
                        } else {
                            BadgeVariant::Default
                        },
                    ))
                    .child(ui_badge(
                        "B",
                        if pair.conv_b_unlocked {
                            BadgeVariant::Success
                        } else {
                            BadgeVariant::Default
                        },
                    ))
                    .child(ui_badge(
                        "A",
                        if pair.conv_a_unlocked {
                            BadgeVariant::Success
                        } else {
                            BadgeVariant::Default
                        },
                    ))
                    .child(ui_badge(
                        "S",
                        if pair.conv_s_unlocked {
                            BadgeVariant::Accent
                        } else {
                            BadgeVariant::Default
                        },
                    ));

                let known_for_edit = known.clone();
                let pts_control = ui_number_input(
                    pts_sig,
                    0u32,
                    3200u32,
                    200u32,
                    None,
                    Some("pts"),
                    move |new_pts: u32| {
                        state.with(|s| {
                            let cmd = SetSupportPairPointsCommand::new(
                                pair_hash,
                                new_pts,
                                known_for_edit.clone(),
                            );
                            let _ = s.dispatch_command(Box::new(cmd));
                            status_text.set(s.status_message.clone());
                        });
                        supports_rev.set(supports_rev.get().wrapping_add(1));
                    },
                );

                let known_for_max = known.clone();
                let max_btn_lbl = max_btn_text_clone.clone();
                let reset_btn_lbl = reset_btn_text_clone.clone();

                let actions = view()
                    .flex_row()
                    .gap(px(6.0))
                    .child(ui_button(
                        max_btn_lbl,
                        ButtonVariant::Primary,
                        ButtonSize::Sm,
                        move || {
                            state.with(|s| {
                                let cmd = SetSupportPairPointsCommand::new(
                                    pair_hash,
                                    3200,
                                    known_for_max.clone(),
                                );
                                let _ = s.dispatch_command(Box::new(cmd));
                                status_text.set(s.status_message.clone());
                            });
                            supports_rev.set(supports_rev.get().wrapping_add(1));
                        },
                    ))
                    .child(ui_button(
                        reset_btn_lbl,
                        ButtonVariant::Secondary,
                        ButtonSize::Sm,
                        move || {
                            state.with(|s| {
                                let cmd =
                                    SetSupportPairPointsCommand::new(pair_hash, 0, known.clone());
                                let _ = s.dispatch_command(Box::new(cmd));
                                status_text.set(s.status_message.clone());
                            });
                            supports_rev.set(supports_rev.get().wrapping_add(1));
                        },
                    ));

                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        view().w(px(60.0)).child(
                            text(format!("#{:02}", row_idx + 1))
                                .text_xs()
                                .font_family("monospace")
                                .text_color(colors::TEXT_MUTED),
                        ),
                    )
                    .child(
                        view().w(px(240.0)).child(
                            text(pair.title.clone())
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::TEXT_PRIMARY),
                        ),
                    )
                    .child(view().w(px(160.0)).child(pts_control))
                    .child(
                        view()
                            .w(px(120.0))
                            .child(ui_badge(pair.rank_label, pair.rank_variant)),
                    )
                    .child(view().w(px(180.0)).child(conv_badges))
                    .child(view().flex_1().child(actions))
            }),
        })
    });

    view()
        .flex_col()
        .gap(px(14.0))
        .child(top_panel)
        .child(data_table_container)
}

fn support_rank_badge(points: u32) -> (&'static str, BadgeVariant) {
    if points >= 3200 {
        ("S Rank (Max)", BadgeVariant::Accent)
    } else if points >= 2400 {
        ("A Rank", BadgeVariant::Warning)
    } else if points >= 1600 {
        ("B Rank", BadgeVariant::Info)
    } else if points >= 800 {
        ("C Rank", BadgeVariant::Success)
    } else {
        ("None (0 pts)", BadgeVariant::Default)
    }
}
