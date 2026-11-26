//! Dynamic Flag Explorer & Category Filtering view pane.
//!
//! Follows NSH Design Guides & Phase 3 specifications:
//! - Full access to dynamic flags inside GameUserData without hardcoded preview data
//! - High-speed fuzzy search powered by Nucleo matcher + hex substring matching
//! - Dynamic category filter pills (All, Recruited, Met, Supports, Unlocks, General)
//! - Generic paginated DataTable integration (50 / 100 / 200 per page)
//! - Safe state toggles routed through typed workspace flag intents
//! - Clear semantic badges for flag states and categories

use crate::i18n::EditorLabels;
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use crate::search::{SearchEngine, SearchResultType};
use fefw_assets::FlagCategory;
use nsh_core::prelude::*;

use crate::state::{AppState, FeedbackStore, PreferencesStore, TableSignals};
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, DataTableLabels, DataTableProps, ProjectionCache,
    ReadOnlyReason, ReadOnlyState, TableColumnDef, UnknownReason, category_filter_bar_reactive,
    icon_info, project_cached, search_input_box_with_page_reset, ui_badge, ui_button,
    ui_data_table, ui_icon_button, ui_popover, ui_readonly_state_with_localizer,
};

#[path = "flags_projection.rs"]
pub mod projection;

use self::projection::{
    FlagOccurrenceKey, FlagSemantics, FlagSort, FlagWriteCapabilities, FlagWriteGates,
    compare_flags,
};

const VALUE_COLUMN_WIDTH: f32 = 80.0;
const SEMANTICS_COLUMN_WIDTH: f32 = 112.0;
const ACTION_COLUMN_WIDTH: f32 = 156.0;

/// Capabilities supplied by the active document scope in the workspace application.
#[must_use]
pub fn application_flag_write_capabilities(state: &AppState) -> FlagWriteCapabilities {
    let editable = state.active_file_editable();
    if editable {
        let rev = state.workspace().map_or(
            1,
            crate::application::workspace::WorkspaceApplication::session_revision,
        );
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

/// Keeps catalog categories neutral so color describes the flag's actual state.
#[must_use]
pub fn category_badge_variant(_category: FlagCategory) -> BadgeVariant {
    BadgeVariant::Default
}

/// Extracts all real dynamic flags from the active domain save file.
fn extract_flags(state: Stored<AppState>) -> Vec<FlagItemDisplay> {
    state.with(|s| {
        let Some(save) = s.active_save() else {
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
                &format!("{} {}", flag.search_text, flag.hex_str),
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

pub fn flags_pane(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    table: TableSignals,
) -> impl IntoElement {
    let TableSignals {
        query: search_query,
        category: active_cat,
        page: current_page,
        page_size,
        sort: sort_mode,
    } = table;
    let flags_rev = signal(0usize);
    let preferences = PreferencesStore::for_state(state);

    // Category filter pills bar
    let cat_bar = category_filter_bar_reactive(
        move || {
            let labels = [
                "flags.cat_all",
                "flags.cat_recruited",
                "flags.cat_met",
                "flags.cat_supports",
                "flags.cat_unlocks",
                "flags.cat_general",
            ]
            .map(|key| preferences.text(key));
            labels.to_vec()
        },
        active_cat,
        Some(current_page),
    );
    let sort_bar = category_filter_bar_reactive(
        move || {
            let labels = [
                preferences.text("flags.sort_hash"),
                preferences.text("flags.sort_value"),
            ];
            labels.to_vec()
        },
        sort_mode,
        Some(current_page),
    );
    let table_labels = computed(move || {
        DataTableLabels::localized(preferences.text("flags.empty_filter"), |key| {
            preferences.text(key)
        })
    });

    // Top control bar
    let top_panel = view()
        .flex_col()
        .gap_2()
        .child(
            text(move || preferences.text("flags.title"))
                .text_base()
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(view().w_60().child(search_input_box_with_page_reset(
                    move || preferences.text("flags.search_placeholder"),
                    search_query,
                    current_page,
                )))
                .child(sort_bar),
        )
        .child(cat_bar)
        .child(
            view().flex_row().items_center().justify_between().child(
                text(move || {
                    let _ = flags_rev.get();
                    let _ = preferences.language.get();
                    state.with(|s| {
                        if let Some(save) = s.active_save() {
                            let registry = save.flags();
                            let active = registry
                                .maps
                                .iter()
                                .flat_map(|m| &m.flags)
                                .filter(|f| f.value != 0)
                                .count();
                            let total = registry.maps.iter().map(|m| m.flags.len()).sum::<usize>();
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
        );

    // Row projection cache: keyed by everything the projection depends on, never by the page.
    // Turning a page therefore reuses the parsed rows and only slices them.
    let projection: Rc<ProjectionCache<(usize, String, usize), FlagItemDisplay>> =
        Rc::new(RefCell::new(None));
    let filtered_flags = computed(move || {
        let _ = flags_rev.get();
        let language = preferences.language.get();
        let query_str = search_query.get().trim().to_string();
        let cat_filter = FlagCategoryFilter::from_index(active_cat.get());
        let sort_key = sort_mode.get();
        let key = (
            flags_rev.get(),
            format!("{language}:{query_str}"),
            cat_filter as usize + sort_key * 1000,
        );

        project_cached(&projection, key, || {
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
        })
    });
    let columns = computed(move || {
        vec![
            TableColumnDef::flex(preferences.text("flags.col_name")),
            TableColumnDef::fixed(
                preferences.text("flags.col_exact_value"),
                VALUE_COLUMN_WIDTH,
            ),
            TableColumnDef::fixed(
                preferences.text("flags.col_semantics"),
                SEMANTICS_COLUMN_WIDTH,
            ),
            TableColumnDef::fixed(preferences.text("flags.col_action"), ACTION_COLUMN_WIDTH),
        ]
    });
    let data_table_container = ui_data_table(DataTableProps {
        columns,
        items: filtered_flags,
        current_page,
        page_size,
        labels: table_labels,
        row_key: Box::new(|flag| flag.row_key.clone()),
        render_row: Box::new(move |flag, _row_idx| {
            flag_row(state, preferences, feedback, is_dirty, flags_rev, flag)
        }),
    });

    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap_3()
        .child(top_panel)
        .child(view().flex_1().min_h(px(0.0)).child(data_table_container))
}

fn flag_row(
    state: Stored<AppState>,
    preferences: PreferencesStore,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    flags_rev: Signal<usize>,
    flag: Memo<Option<FlagItemDisplay>>,
) -> View {
    let state_badge = computed(move || {
        let Some(flag) = flag.get() else {
            return (String::new(), BadgeVariant::Default);
        };
        match flag.semantics {
            FlagSemantics::VerifiedBoolean { on: true } => (
                preferences.text("flags.value_active"),
                BadgeVariant::Success,
            ),
            FlagSemantics::VerifiedBoolean { on: false } => (
                preferences.text("flags.value_inactive"),
                BadgeVariant::Default,
            ),
            FlagSemantics::Numeric => (preferences.text("flags.value_numeric"), BadgeVariant::Info),
            FlagSemantics::Unknown { .. } => (
                preferences.text("flags.value_unverified"),
                BadgeVariant::Warning,
            ),
        }
    });
    let action = when(
        move || {
            flag.with(|flag| {
                flag.as_ref()
                    .is_some_and(|flag| flag.semantics.is_verified_boolean())
            })
        },
        move || {
            ui_button(
                move || {
                    let on = flag.with(|flag| {
                        flag.as_ref().is_some_and(|flag| {
                            matches!(flag.semantics, FlagSemantics::VerifiedBoolean { on: true })
                        })
                    });
                    preferences.text(if on { "flags.set_off" } else { "flags.set_on" })
                },
                ButtonVariant::Secondary,
                ButtonSize::Sm,
                move || {
                    let Some(flag) = flag.get_untracked() else {
                        return;
                    };
                    let FlagSemantics::VerifiedBoolean { on } = flag.semantics else {
                        return;
                    };
                    if !(if on {
                        flag.gates.set_false
                    } else {
                        flag.gates.set_true
                    }) {
                        return;
                    }
                    let result = state.with(|app| {
                        app.set_flag_at(flag.map_index, flag.entry_index, flag.hash, i32::from(!on))
                    });
                    is_dirty.set(state.with(|app| app.is_dirty()));
                    match result {
                        Ok(()) => {
                            feedback.success(preferences.text("flags.flag_updated"));
                            flags_rev.update(|revision| *revision = revision.wrapping_add(1));
                        }
                        Err(error) => {
                            tracing::warn!(%error, "toggle flag failed");
                            feedback.error(preferences.text("status.command_failed"));
                        }
                    }
                },
            )
            .disabled(move || {
                flag.with(|flag| {
                    flag.as_ref().is_none_or(|flag| match flag.semantics {
                        FlagSemantics::VerifiedBoolean { on: true } => !flag.gates.set_false,
                        FlagSemantics::VerifiedBoolean { on: false } => !flag.gates.set_true,
                        _ => true,
                    })
                })
            })
        },
    )
    .otherwise(move || {
        text(move || preferences.text("editor.readonly.read_only"))
            .flex_1()
            .min_w(px(0.0))
            .number_of_lines(1u32)
            .text_sm()
            .text_color(colors::TEXT_MUTED)
    });
    view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    text(move || {
                        flag.with(|flag| {
                            flag.as_ref()
                                .map(|flag| flag.name.clone())
                                .unwrap_or_default()
                        })
                    })
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::TEXT_PRIMARY),
                )
                .child(view().flex_none().child(ui_badge(
                    move || {
                        flag.with(|flag| {
                            flag.as_ref()
                                .map(|flag| preferences.text(flag.category.i18n_key()))
                                .unwrap_or_default()
                        })
                    },
                    move || {
                        flag.with(|flag| {
                            flag.as_ref()
                                .map(|flag| category_badge_variant(flag.category))
                                .unwrap_or(BadgeVariant::Default)
                        })
                    },
                ))),
        )
        .child(
            view().w(px(VALUE_COLUMN_WIDTH)).child(
                text(move || {
                    flag.with(|flag| {
                        flag.as_ref()
                            .map(|flag| flag.value.to_string())
                            .unwrap_or_default()
                    })
                })
                .w_full()
                .text_right()
                .text_xs()
                .font_family("monospace")
                .text_color(colors::TEXT_PRIMARY),
            ),
        )
        .child(view().w(px(SEMANTICS_COLUMN_WIDTH)).child(ui_badge(
            move || state_badge.get().0,
            move || state_badge.get().1,
        )))
        .child(
            view()
                .w(px(ACTION_COLUMN_WIDTH))
                .flex_row()
                .items_center()
                .gap_2()
                .child(action)
                .child(
                    ui_popover()
                        .trigger(ui_icon_button(
                            move || preferences.text("flags.details_btn"),
                            icon_info(14.0),
                            || {},
                        ))
                        .child(dynamic(move || {
                            flag.get()
                                .map(|flag| flag_metadata(state, preferences, flag).into_element())
                                .unwrap_or_else(|| view().into_element())
                        })),
                ),
        )
}

fn flag_metadata(
    state: Stored<AppState>,
    preferences: PreferencesStore,
    flag: FlagItemDisplay,
) -> impl IntoElement {
    let details = format!("{}: {}", flag.name, flag.value);
    let readonly = match flag.semantics {
        FlagSemantics::VerifiedBoolean { .. } if flag.gates.set_false || flag.gates.set_true => {
            ReadOnlyState::Editable
        }
        FlagSemantics::Unknown { .. } => ReadOnlyState::Unknown {
            reason: UnknownReason::UnknownValue {
                subject: flag.name.clone(),
            },
        },
        _ => ReadOnlyState::ReadOnly {
            reason: ReadOnlyReason::Capability {
                action: preferences.text("action.toggle"),
                subject: flag.name.clone(),
            },
        },
    };
    let (labels, localizer) = state.with(|state| {
        let text = EditorLabels::new(&state.i18n);
        (text.readonly_labels(), text.localizer())
    });
    view()
        .test_id(&format!("flag-meta-popover-{}", flag.row_key))
        .gap_2()
        .child(
            text(move || preferences.text("flags.details_title"))
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(text(flag.name.clone()).text_xs())
        .child(ui_readonly_state_with_localizer(
            readonly,
            labels,
            Some(localizer),
        ))
        .child(
            text(move || {
                preferences
                    .text("flags.source_details")
                    .replace("{value}", &flag.value.to_string())
                    .replace(
                        "{width}",
                        &preferences.text(if flag.is_wide {
                            "flags.details_wide_yes"
                        } else {
                            "flags.details_wide_no"
                        }),
                    )
            })
            .text_xs()
            .font_family("monospace")
            .text_color(colors::TEXT_MUTED),
        )
        .child(ui_button(
            move || preferences.text("flags.copy_locator"),
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || drop(set_clipboard(details.clone())),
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
            state.flag_display_name("機能開放_市場", "機能開放_市場"),
            "Unknown flag"
        );
        assert_eq!(
            state.flag_display_name("Market unlocked", ""),
            "Market unlocked"
        );
        assert_eq!(state.flag_display_name("", ""), "Unknown flag");
        assert_eq!(
            state.flag_display_name("MID_LGV_TEST", "<TH>"),
            "Unknown flag"
        );
    }

    #[test]
    fn localized_flag_display_matches_the_active_ui_language() {
        let mut state = AppState::new();
        state.current_language = "ja-JP".to_string();
        assert!(state.i18n.set_locale("ja-JP"));
        assert_eq!(
            state.flag_display_name("機能開放_市場", "機能開放_市場"),
            "不明なフラグ"
        );
        state.current_language = "zh-CN".to_string();
        assert!(state.i18n.set_locale("zh-CN"));
        assert_eq!(state.flag_display_name("機能開放_アイテム", ""), "未知标记");
        assert_eq!(state.flag_display_name("功能开放_市场", ""), "未知标记");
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
