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

use fefw_core::app::commands::SetFlagCommand;
use fefw_core::app::search::{SearchEngine, SearchResultType};

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, DataTableProps, TableColumnDef, card_panel,
    category_filter_bar, search_input_box, ui_badge, ui_button, ui_data_table,
};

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
    let flags_rev = signal(0usize);
    let search_query = signal(state.with(|s| s.flag_search.clone()));
    let active_cat = signal(0usize);
    let current_page = signal(0usize);
    let page_size = signal(50usize);

    // Category filter pills bar
    let cat_names = state.with(|s| {
        [
            s.t("flags.cat_all"),
            s.t("flags.cat_recruited"),
            s.t("flags.cat_met"),
            s.t("flags.cat_supports"),
            s.t("flags.cat_unlocks"),
            s.t("flags.cat_general"),
        ]
    });
    let cat_bar = category_filter_bar(&cat_names, active_cat, Some(current_page));

    let (
        title_text,
        desc_text,
        search_ph,
        col_hash,
        col_name,
        col_category,
        col_value,
        col_action,
        toggle_lbl,
    ) = state.with(|s| {
        (
            s.t("flags.title"),
            s.t("flags.desc"),
            s.t("flags.search_placeholder"),
            s.t("flags.col_hash"),
            s.t("flags.col_name"),
            s.t("flags.col_category"),
            s.t("flags.col_value"),
            s.t("flags.col_action"),
            s.t("action.toggle"),
        )
    });

    // Top control bar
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
                    .child(cat_bar),
            )
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        text(move || {
                            let _ = flags_rev.get();
                            state.with(|s| {
                                if let Some(save) = &s.save_file {
                                    let registry = save.flags();
                                    let active = registry
                                        .maps
                                        .iter()
                                        .flat_map(|m| &m.flags)
                                        .filter(|f| f.value != 0)
                                        .count();
                                    let total =
                                        registry.maps.iter().map(|m| m.flags.len()).sum::<usize>();
                                    let inactive = total.saturating_sub(active);
                                    format!(
                                        "Active: {active} | Inactive: {inactive} | Total: {total}"
                                    )
                                } else {
                                    String::new()
                                }
                            })
                        })
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_MUTED),
                    )
                    .child(ui_badge(
                        move || {
                            let _ = flags_rev.get();
                            state.with(|s| {
                                if let Some(save) = &s.save_file {
                                    let count = save
                                        .flags()
                                        .maps
                                        .iter()
                                        .flat_map(|m| &m.flags)
                                        .filter(|f| f.value != 0)
                                        .count();
                                    format!("{count} Active")
                                } else {
                                    "0 Active".to_string()
                                }
                            })
                        },
                        BadgeVariant::Success,
                    )),
            ),
    );

    let data_table_container = dynamic(move || {
        let _ = flags_rev.get();
        let _ = current_page.get();
        let _ = page_size.get();
        let query_str = search_query.get().trim().to_string();
        let cat_idx = active_cat.get();

        // 1. Read real dynamic flags from domain aggregate
        let flags_meta: Vec<FlagItemDisplay> = state.with(|s| {
            let cat = s.catalog.read().ok();
            if let Some(save) = &s.save_file {
                let registry = save.flags();
                let mut meta = Vec::new();

                for map in &registry.maps {
                    for entry in &map.flags {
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
                            (fallback_name, "General".to_string())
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
                return meta;
            }
            Vec::new()
        });

        // 2. Fuzzy search matching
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

        // Columns specification for DataTable
        let columns = vec![
            TableColumnDef::fixed(col_hash.clone(), 110.0),
            TableColumnDef::fixed(col_name.clone(), 340.0),
            TableColumnDef::fixed(col_category.clone(), 110.0),
            TableColumnDef::fixed(col_value.clone(), 130.0),
            TableColumnDef::flex(col_action.clone()),
        ];

        let toggle_lbl_clone = toggle_lbl.clone();

        ui_data_table(DataTableProps {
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
                    toggle_lbl_clone.clone(),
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
                        flags_rev.set(flags_rev.get().wrapping_add(1));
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
        })
    });

    view()
        .flex_col()
        .gap(px(14.0))
        .child(top_panel)
        .child(data_table_container)
}
