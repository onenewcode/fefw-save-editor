//! Dynamic Flag Explorer & Category Filtering view pane.
//!
//! Follows NSH Design Guides & Phase 3 specifications:
//! - Full access to dynamic flags inside GameUserData without hardcoded preview data
//! - High-speed fuzzy search powered by Nucleo matcher + hex substring matching
//! - Dynamic category filter pills (All, Recruited, Met, Supports, Unlocks, General)
//! - Generic paginated DataTable integration (50 / 100 / 200 per page)
//! - Safe state toggles routed through typed workspace flag intents
//! - Clear semantic badges for flag states and categories

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use crate::search::{SearchEngine, SearchResultType};
use fefw_assets::FlagCategory;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, DataTableLabels, DataTableProps, ProjectionCache,
    TableColumnDef, card_panel, category_filter_bar, form_dialog, project_cached,
    search_input_box_with_change, ui_badge, ui_button, ui_data_table,
};

#[path = "flags_projection.rs"]
pub mod projection;

use self::projection::{
    FlagOccurrenceKey, FlagSemantics, FlagSort, FlagWriteCapabilities, FlagWriteGates,
    compare_flags,
};

/// Capabilities supplied by the active document scope in the workspace session.
#[must_use]
pub fn application_flag_write_capabilities(state: &AppState) -> FlagWriteCapabilities {
    let editable = state
        .current_file_id
        .and_then(|file_id| {
            state
                .session
                .as_ref()
                .and_then(|session| session.get_document(file_id))
        })
        .is_some_and(|doc| doc.is_domain_editable());
    if editable {
        let rev = state
            .session
            .as_ref()
            .map_or(1, |session| session.session_revision);
        FlagWriteCapabilities::for_narrow_booleans(rev)
    } else {
        FlagWriteCapabilities::READ_ONLY
    }
}

/// Semantic category filter for flag enumeration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlagCategoryFilter {
    All = 0,
    Recruited = 1,
    Met = 2,
    Support = 3,
    Unlocks = 4,
    General = 5,
}

impl FlagCategoryFilter {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Recruited,
        Self::Met,
        Self::Support,
        Self::Unlocks,
        Self::General,
    ];

    #[must_use]
    pub fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Recruited,
            2 => Self::Met,
            3 => Self::Support,
            4 => Self::Unlocks,
            5 => Self::General,
            _ => Self::All,
        }
    }

    #[must_use]
    pub fn matches(self, category: FlagCategory) -> bool {
        match self {
            Self::All => true,
            Self::Recruited => category == FlagCategory::Recruited,
            Self::Met => category == FlagCategory::Met,
            Self::Support => category == FlagCategory::Support,
            Self::Unlocks => category == FlagCategory::Feature || category == FlagCategory::Class,
            Self::General => {
                category == FlagCategory::General || category == FlagCategory::Achievement
            }
        }
    }
}

/// Presentation model for a single flag entry.
#[derive(Debug, Clone, PartialEq)]
pub struct FlagItemDisplay {
    pub row_key: String,
    pub hash: u32,
    pub map_index: usize,
    pub entry_index: usize,
    pub occurrence: u32,
    pub hex_str: String,
    pub name: String,
    pub search_text: String,
    pub category: FlagCategory,
    pub value: i32,
    pub is_wide: bool,
    pub semantics: FlagSemantics,
    pub gates: FlagWriteGates,
}

impl FlagItemDisplay {
    #[must_use]
    pub fn key(&self) -> FlagOccurrenceKey {
        FlagOccurrenceKey {
            hash: self.hash,
            map_index: u32::try_from(self.map_index).unwrap_or(u32::MAX),
            entry_index: u32::try_from(self.entry_index).unwrap_or(u32::MAX),
            occurrence: self.occurrence,
        }
    }
}

/// Maps typed flag category to semantic badge visual variant.
#[must_use]
pub fn category_badge_variant(category: FlagCategory) -> BadgeVariant {
    match category {
        FlagCategory::Recruited => BadgeVariant::Success,
        FlagCategory::Met => BadgeVariant::Info,
        FlagCategory::Support => BadgeVariant::Accent,
        FlagCategory::Feature | FlagCategory::Class => BadgeVariant::Warning,
        FlagCategory::Achievement => BadgeVariant::Accent,
        FlagCategory::General => BadgeVariant::Default,
    }
}

/// Extracts all real dynamic flags from the active domain save file.
fn extract_flags(state: Stored<AppState>) -> Vec<FlagItemDisplay> {
    state.with(|s| {
        let Some(save) = &s.save_file else {
            return Vec::new();
        };
        let capabilities = application_flag_write_capabilities(s);
        let registry = save.flags();
        let mut items = Vec::new();

        for (map_idx, map) in registry.maps.iter().enumerate() {
            let mut occurrences = std::collections::HashMap::<u32, u32>::new();
            for (entry_idx, entry) in map.flags.iter().enumerate() {
                let occurrence = occurrences.entry(entry.hash).or_default();
                let (name, category) = s.flag_display_info(entry.hash);
                let search_text = format!("{name} {}", s.flag_search_text(entry.hash));
                let map_index = u32::try_from(map_idx).unwrap_or(u32::MAX);
                let entry_index = u32::try_from(entry_idx).unwrap_or(u32::MAX);
                let projected = projection::project_flag(
                    FlagOccurrenceKey {
                        hash: entry.hash,
                        map_index,
                        entry_index,
                        occurrence: *occurrence,
                    },
                    entry.is_wide,
                    entry.value,
                    capabilities,
                );
                *occurrence += 1;
                items.push(FlagItemDisplay {
                    row_key: format!("flag:{map_idx}:{entry_idx}:{:08X}", entry.hash),
                    hash: entry.hash,
                    map_index: map_idx,
                    entry_index: entry_idx,
                    occurrence: projected.key.occurrence,
                    hex_str: format!("0x{:08X}", entry.hash),
                    name,
                    search_text,
                    category,
                    value: entry.value,
                    is_wide: entry.is_wide,
                    semantics: projected.semantics,
                    gates: projected.gates,
                });
            }
        }
        items
    })
}

/// Filters flag items by fuzzy search query and selected category pill.
fn filter_flags(
    flags: Vec<FlagItemDisplay>,
    query_str: &str,
    cat_filter: FlagCategoryFilter,
) -> Vec<FlagItemDisplay> {
    let matched_hashes: Option<HashSet<u32>> = if query_str.is_empty() {
        None
    } else {
        let mut engine = SearchEngine::new();
        for flag in &flags {
            engine.add_item(
                SearchResultType::Flag,
                &flag.search_text,
                &flag.hex_str,
                flag.hash,
            );
        }
        let results = engine.query(query_str, 5000);
        let mut set = HashSet::with_capacity(results.len());
        for r in results {
            set.insert(r.id);
        }

        // Direct hex substring match (e.g. "6153" or "0x6153AB88")
        let q_lower = query_str.to_lowercase();
        let q_hex = q_lower.trim_start_matches("0x");
        for flag in &flags {
            if flag.hex_str.to_lowercase().contains(q_hex) {
                set.insert(flag.hash);
            }
        }

        Some(set)
    };

    flags
        .into_iter()
        .filter(|flag| {
            if let Some(matches) = &matched_hashes
                && !matches.contains(&flag.hash)
            {
                return false;
            }
            cat_filter.matches(flag.category)
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn flags_pane(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    compact: bool,
    search_query: Signal<String>,
    active_cat: Signal<usize>,
    current_page: Signal<usize>,
    page_size: Signal<usize>,
    sort_mode: Signal<usize>,
    is_dirty: Signal<bool>,
) -> impl IntoElement {
    let flags_rev = signal(0usize);
    let details_flag = signal(None::<FlagItemDisplay>);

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
    // The order control shows the current order the way the category bar shows the current filter.
    let sort_names = state.with(|s| vec![s.t("flags.sort_hash"), s.t("flags.sort_value")]);

    let (
        title_text,
        desc_text,
        search_ph,
        col_name,
        col_exact_value,
        col_semantics,
        col_hash,
        col_action,
    ) = state.with(|s| {
        (
            s.t("flags.title"),
            s.t("flags.desc"),
            s.t("flags.search_placeholder"),
            s.t("flags.col_name"),
            s.t("flags.col_exact_value"),
            s.t("flags.col_semantics"),
            s.t("flags.col_hash"),
            s.t("flags.col_action"),
        )
    });
    let table_labels = state.with(|s| DataTableLabels {
        empty_message: s.t("flags.empty_filter"),
        summary_template: s.t("table.summary"),
        rows: s.t("table.rows"),
        page_template: s.t("table.page"),
        first: s.t("table.first"),
        previous: s.t("table.previous"),
        next: s.t("table.next"),
        last: s.t("table.last"),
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
                    .child(search_input_box_with_change(
                        search_ph,
                        search_query,
                        move |_| current_page.set(0),
                    ))
                    .child(cat_bar)
                    // Wide windows keep the order pills on the search row; narrow ones give them
                    // their own row so they never land inside the wrapped category pills.
                    .when(!compact, |row| {
                        row.child(view().flex_none().child(category_filter_bar(
                            &sort_names,
                            sort_mode,
                            Some(current_page),
                        )))
                    }),
            )
            .when(compact, |panel| {
                panel.child(
                    view()
                        .flex_row()
                        .justify_end()
                        .child(view().flex_none().child(category_filter_bar(
                            &sort_names,
                            sort_mode,
                            Some(current_page),
                        ))),
                )
            })
            .child(
                view().flex_row().items_center().justify_between().child(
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
                                    "{} {active}  ·  {} {inactive}  ·  {} {total}",
                                    s.t("flags.active_flags"),
                                    s.t("flags.inactive_flags"),
                                    s.t("flags.total_flags")
                                )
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

    // Row projection cache: keyed by everything the projection depends on, never by the page.
    // Turning a page therefore reuses the parsed rows and only slices them.
    let projection: Rc<ProjectionCache<(usize, String, usize), FlagItemDisplay>> =
        Rc::new(RefCell::new(None));
    let data_table_container =
        dynamic(move || {
            let _ = flags_rev.get();
            let _ = current_page.get();
            let _ = page_size.get();
            let query_str = search_query.get().trim().to_string();
            let cat_filter = FlagCategoryFilter::from_index(active_cat.get());
            let sort_key = sort_mode.get();
            let key = (
                flags_rev.get(),
                query_str.clone(),
                cat_filter as usize + sort_key * 1000,
            );

            let filtered_flags = project_cached(&projection, key, || {
                let all_flags = extract_flags(state);
                let mut filtered_flags = filter_flags(all_flags, &query_str, cat_filter);
                let order = if sort_key == 0 {
                    FlagSort::Hash
                } else {
                    FlagSort::Value
                };
                filtered_flags.sort_by(|left, right| {
                    let left = projection::FlagProjection {
                        key: left.key(),
                        value: left.value,
                        is_wide: left.is_wide,
                        semantics: left.semantics,
                        gates: left.gates,
                    };
                    let right = projection::FlagProjection {
                        key: right.key(),
                        value: right.value,
                        is_wide: right.is_wide,
                        semantics: right.semantics,
                        gates: right.gates,
                    };
                    compare_flags(&left, &right, order)
                });
                filtered_flags
            });
            let (name_width, exact_val_width, semantics_width, hash_width) = if compact {
                // Keeps the action column wide enough for `Set on`/`Set off` + `Details` at the
                // 800x600 minimum window instead of pushing the row past the right edge.
                (156.0, 56.0, 96.0, 118.0)
            } else {
                (280.0, 90.0, 140.0, 200.0)
            };
            let columns = vec![
                TableColumnDef::fixed(col_name.clone(), name_width),
                TableColumnDef::fixed(col_exact_value.clone(), exact_val_width),
                TableColumnDef::fixed(col_semantics.clone(), semantics_width),
                TableColumnDef::fixed(col_hash.clone(), hash_width),
                TableColumnDef::flex(col_action.clone()),
            ];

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
                items: filtered_flags,
                current_page,
                page_size,
                labels,
                row_key: Box::new(|flag| flag.row_key.clone()),
                render_row: Box::new(move |flag: &FlagItemDisplay, _row_idx: usize| {
                    let map_index = flag.map_index;
                    let entry_index = flag.entry_index;
                    let category = flag.category;

                    let cat_variant = category_badge_variant(category);
                    let (state_label, state_variant) = match flag.semantics {
                        FlagSemantics::VerifiedBoolean { on: true } => (
                            state.with(|s| s.t("flags.value_active")),
                            BadgeVariant::Success,
                        ),
                        FlagSemantics::VerifiedBoolean { on: false } => (
                            state.with(|s| s.t("flags.value_inactive")),
                            BadgeVariant::Default,
                        ),
                        FlagSemantics::Numeric => {
                            (format!("{}", flag.value), BadgeVariant::Warning)
                        }
                        FlagSemantics::Unknown { raw } => (
                            format!("{} · {raw}", state.with(|s| s.t("flags.value_unverified"))),
                            BadgeVariant::Warning,
                        ),
                    };
                    let state_badge = ui_badge(state_label, state_variant);
                    let flag_for_details = flag.clone();
                    let action = match flag.semantics {
                        FlagSemantics::VerifiedBoolean { on } => {
                            let key = if on { "flags.set_off" } else { "flags.set_on" };
                            let can_toggle = if on {
                                flag.gates.set_false
                            } else {
                                flag.gates.set_true
                            };
                            let target_val = if on { 0 } else { 1 };
                            let flag_hash = flag.hash;
                            ui_button(
                                state.with(|s| s.t(key)),
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                move || {
                                    let res = state.with(|s| {
                                        s.set_flag_at(map_index, entry_index, flag_hash, target_val)
                                    });
                                    is_dirty.set(state.with(|s| s.is_dirty()));
                                    match res {
                                        Ok(()) => {
                                            status_text.set(Some((
                                                state.with(|s| s.t("flags.flag_updated")),
                                                false,
                                            )));
                                            flags_rev.update(|v| *v = v.wrapping_add(1));
                                        }
                                        Err(e) => status_text.set(Some((e, true))),
                                    }
                                },
                            )
                            .disabled(!can_toggle)
                            .into_element()
                        }
                        FlagSemantics::Numeric => {
                            text(state.with(|s| s.t("flags.numeric_read_only")))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED)
                                .into_element()
                        }
                        FlagSemantics::Unknown { .. } => {
                            text(state.with(|s| s.t("flags.semantics_unverified")))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED)
                                .into_element()
                        }
                    };

                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            view()
                                .w(px(name_width))
                                .flex_col()
                                .gap(px(2.0))
                                .child(
                                    text(flag.name.clone())
                                        .truncate()
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(colors::TEXT_PRIMARY),
                                )
                                .child(view().flex_row().items_center().gap(px(4.0)).child(
                                    ui_badge(state.with(|s| s.t(category.i18n_key())), cat_variant),
                                )),
                        )
                        .child(
                            view().w(px(exact_val_width)).child(
                                text(flag.value.to_string())
                                    .text_xs()
                                    .font_family("monospace")
                                    .text_color(colors::TEXT_PRIMARY),
                            ),
                        )
                        .child(view().w(px(semantics_width)).child(state_badge))
                        .child(
                            view()
                                .w(px(hash_width))
                                .flex_col()
                                .child(
                                    text(flag.hex_str.clone())
                                        .text_xs()
                                        .font_family("monospace")
                                        .text_color(colors::TEXT_MUTED),
                                )
                                .child(
                                    text(format!(
                                        "GameUserData · M{map_index}:E{entry_index}:O{}",
                                        flag.occurrence
                                    ))
                                    .text_xs()
                                    .font_family("monospace")
                                    .text_color(colors::TEXT_MUTED),
                                ),
                        )
                        .child(
                            view()
                                .flex_1()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .child(action)
                                .child(ui_button(
                                    state.with(|s| s.t("flags.details_btn")),
                                    ButtonVariant::Ghost,
                                    ButtonSize::Sm,
                                    move || details_flag.set(Some(flag_for_details.clone())),
                                )),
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
        .child(when(
            move || details_flag.get().is_some(),
            move || {
                let Some(flag) = details_flag.get() else {
                    return view().into_element();
                };
                let (title, close_lbl, wide_val) = state.with(|s| {
                    (
                        s.t("flags.details_title"),
                        s.t("action.close"),
                        if flag.is_wide {
                            s.t("flags.details_wide_yes")
                        } else {
                            s.t("flags.details_wide_no")
                        },
                    )
                });
                form_dialog(title.clone(), move || details_flag.set(None))
                    .child(
                        view()
                            .flex_col()
                            .w(relative(0.9))
                            .max_w(px(460.0))
                            .p(px(16.0))
                            .gap(px(10.0))
                            .bg(colors::BG_CARD)
                            .rounded_lg()
                            .border(px(1.0))
                            .border_color(colors::BORDER_DEFAULT)
                            .child(
                                text(title)
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(colors::TEXT_HEADING),
                            )
                            .child(
                                text(format!("{} · {}", flag.name, flag.hex_str))
                                    .text_xs()
                                    .text_color(colors::TEXT_PRIMARY),
                            )
                            .child(
                                text(format!(
                                    "Map {}:Entry {}:Occ {} · Value: {} · Width: {wide_val}",
                                    flag.map_index, flag.entry_index, flag.occurrence, flag.value
                                ))
                                .text_xs()
                                .font_family("monospace")
                                .text_color(colors::TEXT_SECONDARY),
                            )
                            .child(view().flex_row().justify_end().child(ui_button(
                                close_lbl,
                                ButtonVariant::Primary,
                                ButtonSize::Sm,
                                move || details_flag.set(None),
                            ))),
                    )
                    .into_element()
            },
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;
    use fefw_assets::FlagCategory;

    #[test]
    fn flag_display_uses_a_localized_placeholder_for_incompatible_catalog_text() {
        let mut state = AppState::new();
        state.current_language = "en-US".to_string();
        assert!(state.i18n.set_locale("en-US"));
        // The shipped flag catalogs can contain Japanese source identifiers even for English.
        assert_eq!(
            state.flag_display_name(0x8244_B3EA, "機能開放_市場", "機能開放_市場"),
            "Flag 0x8244B3EA"
        );
        assert_eq!(
            state.flag_display_name(0x8244_B3EA, "Market unlocked", ""),
            "Market unlocked"
        );
        assert_eq!(
            state.flag_display_name(0x8244_B3EA, "", ""),
            "Flag 0x8244B3EA"
        );
        assert_eq!(
            state.flag_display_name(0x8244_B3EA, "MID_LGV_TEST", "<TH>"),
            "Flag 0x8244B3EA"
        );
    }

    #[test]
    fn localized_flag_display_matches_the_active_ui_language() {
        let mut state = AppState::new();
        state.current_language = "ja-JP".to_string();
        assert!(state.i18n.set_locale("ja-JP"));
        assert_eq!(
            state.flag_display_name(0x8244_B3EA, "機能開放_市場", "機能開放_市場"),
            "機能開放_市場"
        );
        state.current_language = "zh-CN".to_string();
        assert!(state.i18n.set_locale("zh-CN"));
        assert_eq!(
            state.flag_display_name(0x8244_B3EA, "機能開放_アイテム", ""),
            "标记 0x8244B3EA"
        );
        assert_eq!(
            state.flag_display_name(0x8244_B3EA, "功能开放_市场", ""),
            "功能开放_市场"
        );
    }

    #[test]
    fn category_filter_matches_typed_variants() {
        assert!(FlagCategoryFilter::All.matches(FlagCategory::Recruited));
        assert!(FlagCategoryFilter::All.matches(FlagCategory::General));

        assert!(FlagCategoryFilter::Recruited.matches(FlagCategory::Recruited));
        assert!(!FlagCategoryFilter::Recruited.matches(FlagCategory::Met));

        assert!(FlagCategoryFilter::Met.matches(FlagCategory::Met));
        assert!(!FlagCategoryFilter::Met.matches(FlagCategory::Support));

        assert!(FlagCategoryFilter::Support.matches(FlagCategory::Support));
        assert!(!FlagCategoryFilter::Support.matches(FlagCategory::Class));

        assert!(FlagCategoryFilter::Unlocks.matches(FlagCategory::Feature));
        assert!(FlagCategoryFilter::Unlocks.matches(FlagCategory::Class));
        assert!(!FlagCategoryFilter::Unlocks.matches(FlagCategory::General));

        assert!(FlagCategoryFilter::General.matches(FlagCategory::General));
        assert!(FlagCategoryFilter::General.matches(FlagCategory::Achievement));
        assert!(!FlagCategoryFilter::General.matches(FlagCategory::Feature));
    }
}
