//! Dynamic Flag Explorer & Category Filtering view pane.
//!
//! Follows NSH Design Guides & Phase 3 specifications:
//! - Full access to dynamic flags inside GameUserData without hardcoded preview data
//! - High-speed fuzzy search powered by Nucleo matcher + hex substring matching
//! - Dynamic category filter pills (Recruited, Met, Supports, Unlocks, General)
//! - Generic paginated DataTable integration (50 / 100 / 200 per page)
//! - Safe state toggles routed through CQRS `SetFlagCommand` with transactional undo/redo
//! - Clear semantic badges for flag states and categories

use std::collections::HashSet;

use nsh_core::prelude::*;

use fefw_assets::catalog::classify_flag_category;
use fefw_core::app::commands::SetFlagCommand;
use fefw_core::app::search::{SearchEngine, SearchResultType};

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, DataTableProps, TableColumnDef, card_panel,
    search_input_box, ui_badge, ui_button, ui_data_table,
};

const FLAG_CATEGORIES: [&str; 6] = ["All", "Recruited", "Met", "Supports", "Unlocks", "General"];

/// Presentation model for a single flag entry.
#[derive(Debug, Clone)]
struct FlagItemDisplay {
    hash: u32,
    hex_str: String,
    name: String,
    category: String,
    value: i32,
    is_wide: bool,
}

pub fn flags_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
    let search_query = signal(state.with(|s| s.flag_search.clone()));
    let active_cat = signal(0usize);
    let current_page = signal(0usize);
    let page_size = signal(50usize);

    // 1. Read real dynamic flags from domain aggregate
    let (flags_meta, active_count) = state.with(|s| {
        let cat = s.catalog.read().ok();
        if let Some(save) = &s.save_file {
            let registry = save.flags();
            let mut active = 0;
            let mut meta = Vec::new();

            for map in &registry.maps {
                for entry in &map.flags {
                    let is_on = entry.value != 0;
                    if is_on {
                        active += 1;
                    }

                    let info = cat.as_ref().and_then(|c| c.flag_info(entry.hash));
                    let (name, category) = if let Some(fi) = info {
                        let display_name = if fi.label.is_empty() {
                            fi.name.to_string()
                        } else if fi.name == fi.label {
                            fi.label.to_string()
                        } else {
                            format!("{} ({})", fi.name, fi.label)
                        };
                        (display_name, fi.category.to_string())
                    } else {
                        let fallback_name = format!("Flag_0x{:08X}", entry.hash);
                        let classified = classify_flag_category(&fallback_name);
                        (fallback_name, classified.to_string())
                    };

                    meta.push(FlagItemDisplay {
                        hash: entry.hash,
                        hex_str: format!("0x{:08X}", entry.hash),
                        name,
                        category,
                        value: entry.value,
                        is_wide: entry.is_wide,
                    });
                }
            }
            return (meta, active);
        }
        (Vec::new(), 0)
    });

    let total_flags = flags_meta.len();
    let inactive_count = total_flags.saturating_sub(active_count);

    // 2. Fuzzy search matching
    let query_str = search_query.get().trim().to_string();
    let matched_hashes: Option<HashSet<u32>> = if query_str.is_empty() {
        None
    } else {
        let mut engine = SearchEngine::new();
        for flag in &flags_meta {
            engine.add_item(SearchResultType::Flag, &flag.name, &flag.hex_str, flag.hash);
        }
        let results = engine.query(&query_str, 5000);
        let mut set = HashSet::with_capacity(results.len());
        for r in results {
            set.insert(r.id);
        }

        // Direct hex substring match (e.g. "6153" or "0x6153AB88")
        let q_lower = query_str.to_lowercase();
        let q_hex = q_lower.trim_start_matches("0x");
        for flag in &flags_meta {
            if flag.hex_str.to_lowercase().contains(q_hex) {
                set.insert(flag.hash);
            }
        }

        Some(set)
    };

    // 3. Category & Search filtering
    let cat_idx = active_cat.get();
    let filtered_flags: Vec<FlagItemDisplay> = flags_meta
        .into_iter()
        .filter(|flag| {
            if let Some(matches) = &matched_hashes
                && !matches.contains(&flag.hash)
            {
                return false;
            }

            match cat_idx {
                0 => true, // All
                1 => flag.category == "recruited" || flag.name.starts_with("加入_"),
                2 => {
                    flag.category == "met"
                        || flag.name.starts_with("面識_")
                        || flag.name.starts_with("相识_")
                }
                3 => {
                    flag.category == "support"
                        || flag.name.starts_with("支援会話_")
                        || flag.name.starts_with("支援对话_")
                }
                4 => {
                    flag.category == "feature"
                        || flag.category == "class"
                        || flag.name.starts_with("機能開放_")
                        || flag.name.starts_with("功能开放_")
                        || flag.name.starts_with("兵种解放_")
                }
                5 => {
                    flag.category == "general"
                        || (!flag.name.starts_with("加入_")
                            && !flag.name.starts_with("面識_")
                            && !flag.name.starts_with("相识_")
                            && !flag.name.starts_with("支援会話_")
                            && !flag.name.starts_with("支援对话_")
                            && !flag.name.starts_with("機能開放_")
                            && !flag.name.starts_with("功能开放_")
                            && !flag.name.starts_with("兵种解放_"))
                }
                _ => true,
            }
        })
        .collect();

    // Category filter pills bar
    let mut cat_bar = view().flex_row().gap(px(6.0));
    for (idx, &cat) in FLAG_CATEGORIES.iter().enumerate() {
        let is_active = cat_idx == idx;
        cat_bar = cat_bar.child(
            view()
                .px(px(8.0))
                .py(px(4.0))
                .rounded_md()
                .border(px(1.0))
                .border_color(if is_active {
                    colors::BORDER_FOCUS
                } else {
                    colors::BORDER_DEFAULT
                })
                .bg(if is_active {
                    colors::BG_BTN_PRIMARY
                } else {
                    colors::BG_CARD_SUBTLE
                })
                .active(|s| s.bg(colors::BG_BTN_PRIMARY_ACTIVE))
                .child(
                    text(cat)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if is_active {
                            colors::TEXT_ON_PRIMARY
                        } else {
                            colors::TEXT_SECONDARY
                        }),
                )
                .on_press(move |_: &()| {
                    active_cat.set(idx);
                    current_page.set(0);
                }),
        );
    }

    // Top control bar
    let top_panel = card_panel(
        "Flag Explorer & Filters",
        Some(format!(
            "Total Flags: {total_flags} | Active (True): {active_count} | Inactive (False): {inactive_count}"
        )),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .child(search_input_box(
                        "Search flags by name, keyword, or 0x hash...",
                        search_query,
                    ))
                    .child(cat_bar),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        text(format!(
                            "Showing {} filtered entries (4-byte aligned GameUserData maps)",
                            filtered_flags.len()
                        ))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_MUTED),
                    )
                    .child(ui_badge(
                        format!("{active_count} Active"),
                        BadgeVariant::Success,
                    )),
            ),
    );

    // Columns specification for DataTable
    let columns = vec![
        TableColumnDef::fixed("Hash (0x)", 110.0),
        TableColumnDef::fixed("Flag Identifier / Label", 340.0),
        TableColumnDef::fixed("Category", 110.0),
        TableColumnDef::fixed("State", 130.0),
        TableColumnDef::flex("Action"),
    ];

    let data_table = ui_data_table(DataTableProps {
        columns,
        items: filtered_flags,
        current_page,
        page_size,
        empty_message: "No flag entries match the current filter or search criteria.",
        render_row: Box::new(move |flag: &FlagItemDisplay, _row_idx: usize| {
            let hash = flag.hash;
            let current_val = flag.value;
            let is_active = current_val != 0;
            let is_wide = flag.is_wide;

            let cat_variant = match flag.category.as_str() {
                "recruited" => BadgeVariant::Success,
                "met" => BadgeVariant::Info,
                "support" => BadgeVariant::Accent,
                "feature" | "class" => BadgeVariant::Warning,
                _ => BadgeVariant::Default,
            };

            let state_label = if is_active {
                if is_wide {
                    format!("True ({current_val})")
                } else {
                    "True (Active)".to_string()
                }
            } else {
                "False".to_string()
            };
            let state_badge = ui_badge(
                state_label,
                if is_active {
                    BadgeVariant::Success
                } else {
                    BadgeVariant::Default
                },
            );

            let toggle_btn = ui_button(
                if is_active { "Deactivate" } else { "Activate" },
                if is_active {
                    ButtonVariant::Danger
                } else {
                    ButtonVariant::Primary
                },
                ButtonSize::Sm,
                move || {
                    let next_val = if is_active { 0 } else { 1 };
                    state.with(|s| {
                        let cmd = SetFlagCommand::new(hash, next_val);
                        let _ = s.dispatch_command(Box::new(cmd));
                        status_text.set(s.status_message.clone());
                    });
                },
            );

            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    view().w(px(110.0)).child(
                        text(flag.hex_str.clone())
                            .text_xs()
                            .font_family("monospace")
                            .text_color(colors::TEXT_MUTED),
                    ),
                )
                .child(
                    view().w(px(340.0)).child(
                        text(flag.name.clone())
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors::TEXT_PRIMARY),
                    ),
                )
                .child(
                    view()
                        .w(px(110.0))
                        .child(ui_badge(flag.category.clone(), cat_variant)),
                )
                .child(view().w(px(130.0)).child(state_badge))
                .child(view().flex_1().child(toggle_btn))
        }),
    });

    view()
        .flex_col()
        .gap(px(14.0))
        .child(top_panel)
        .child(data_table)
}
