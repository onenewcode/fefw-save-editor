//! Support relationship matrix and conversation milestones.

use crate::i18n::EditorLabels;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use fefw_core::domain::MAX_SUPPORT_POINTS;
use nsh_core::prelude::*;

use crate::application::workspace::FieldId;

use crate::state::{AppState, DocumentViewState, FeedbackStore, PreferencesStore};
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, NumberInputProps, ReadOnlyReason,
    ReadOnlyState, SelectItem, category_filter_bar_reactive, confirm_dialog, icon_chevron_down,
    search_input_box, ui_button, ui_number_input, ui_readonly_state_with_localizer, ui_resizable,
    ui_resizable_panel, ui_selectable_row, ui_virtual_list, workspace_slot_select,
    workspace_tooltip,
};
use crate::views::{number_input_labels, numeric_draft};

#[path = "supports_projection.rs"]
pub mod projection;

use self::projection::{
    ConversationProjection, ConversationTarget, ConversationWriteCapabilities, FlagOccurrenceFact,
    PhaseState, StageSupport, SupportRank, WriteEligibility,
};

const PARTNER_COLUMN_WIDTH: f32 = 112.0;
const POINTS_COLUMN_WIDTH: f32 = 144.0;
const PARTNER_ROW_HEIGHT: f32 = 144.0;
const CHARACTER_ROW_HEIGHT: f32 = 36.0;
const CHARACTER_PANE_MIN_WIDTH: f32 = 150.0;
const CHARACTER_PANE_MAX_WIDTH: f32 = 280.0;
const RANK_FILTER_MIN_WIDTH: f32 = 180.0;
const RANK_FILTER_KEYS: [&str; 7] = [
    "supports.filter_all",
    "supports.filter_rank_s",
    "supports.filter_rank_a",
    "supports.filter_rank_b",
    "supports.filter_rank_c",
    "supports.filter_none",
    "supports.filter_unknown",
];

/// Capabilities supplied by the active document scope in the workspace application.
#[must_use]
pub fn application_support_conversation_capabilities(
    state: &AppState,
) -> ConversationWriteCapabilities {
    if state.active_file_editable() {
        let rev = state.workspace().map_or(
            1,
            crate::application::workspace::WorkspaceApplication::session_revision,
        );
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
    rank_label: String,
    relationship_rank: Option<SupportRank>,
    relationship_label: String,
    conversations: [ConversationProjection; 4],
}

pub fn supports_pane(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    document: DocumentViewState,
) -> impl IntoElement {
    let search = document.supports.query;
    let rank_filter = document.supports.category;
    let sort_mode = document.supports.sort;
    let revision = signal(0u64);
    let preferences = PreferencesStore::for_state(state);
    let editable = state.with(|app| app.active_file_editable());
    // The viewed character is kept by a language-independent identity (the canonical id's
    // stable 32-bit hash), never by position in the filtered list, so typing a query cannot
    // silently switch to another person.
    let selected_char = document.supports_selected;
    if selected_char.get_untracked().is_none() {
        selected_char.set(state.with(|state| {
            character_choices(state, "")
                .first()
                .map(|(identity, _)| *identity)
        }));
    }
    let scroll_offset = document.supports_scroll;
    let split_width = document.supports_split;
    let scroll_ref = element_ref();
    let initial_offset = scroll_offset.get_untracked().max(0.0);
    let restore_scroll = stored(true);
    // Row widgets are reconciled positionally, so presets need the live row signals to update
    // already-mounted inputs before the draft table is cleared. Create them at pane scope so
    // they outlive individual table renders.
    let row_points: Rc<RefCell<HashMap<u32, Signal<u32>>>> =
        Rc::new(RefCell::new(state.with(|s| {
            let mut points = HashMap::new();
            let Some(save) = s.active_save() else {
                return points;
            };
            let catalog = &s.catalog;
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

    let sync_revision = move || revision.update(|value| *value = value.wrapping_add(1));
    let report_result: Rc<dyn Fn(Result<(), String>)> = Rc::new({
        move |result: Result<(), String>| {
            match result {
                Ok(()) => feedback.success(preferences.text("supports.points_updated")),
                Err(error) => {
                    tracing::warn!(%error, "support points update failed");
                    feedback.error(preferences.text("supports.points_failed"));
                }
            }
            is_dirty.set(state.with(|s| s.is_dirty()));
            sync_revision();
        }
    });

    let toolbar = view()
        .flex_col()
        .gap_2()
        .child(when(
            move || !editable,
            move || {
                let readonly = ReadOnlyState::ReadOnly {
                    reason: ReadOnlyReason::Protected {
                        subject: preferences.text("nav.supports"),
                    },
                };
                let (labels, localizer) = state.with(|state| {
                    let text = EditorLabels::new(&state.i18n);
                    (text.readonly_labels(), text.localizer())
                });
                ui_readonly_state_with_localizer(readonly, labels, Some(localizer))
            },
        ))
        .child(
            text(move || preferences.text("supports.title"))
                .text_base()
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    ui_button(
                        move || preferences.text("supports.max_all_points"),
                        ButtonVariant::Primary,
                        ButtonSize::Sm,
                        move || confirm_max_points_open.set(true),
                    )
                    .disabled(!editable),
                )
                .child(
                    ui_button(
                        move || preferences.text("supports.unlock_all_conversations"),
                        ButtonVariant::Secondary,
                        ButtonSize::Sm,
                        move || confirm_unlock_all_open.set(true),
                    )
                    .disabled(!editable),
                ),
        );

    let characters = computed(move || {
        let _ = revision.get();
        let _ = preferences.language.get();
        let query = search.get().trim().to_lowercase();
        state.with(|state| character_choices(state, &query))
    });
    let current = computed(move || {
        let selected = selected_char.get();
        characters.with(|names| {
            names
                .iter()
                .find(|(id, _)| Some(*id) == selected)
                .or_else(|| names.first())
                .cloned()
        })
    });
    let characters_card = view()
        .test_id("support-characters")
        .h_full()
        .w_full()
        .flex_col()
        .p_3()
        .gap_2()
        .bg(colors::BG_CARD)
        .rounded_lg()
        .border_1()
        .border_color(colors::BORDER_DEFAULT)
        .child(search_input_box(
            move || preferences.text("supports.search_placeholder"),
            search,
        ))
        .child(
            ui_virtual_list(
                move || characters.with(Vec::len),
                move |position| {
                    let entry = computed(move || {
                        characters.with(|entries| entries.get(position.index()).cloned())
                    });
                    let entry_key = computed(move || {
                        entry.with(|entry| entry.as_ref().map(|(identity, _)| *identity))
                    });
                    view().child(dynamic(move || {
                        let Some(id) = entry_key.get() else {
                            return view().into_element();
                        };
                        untracked(|| {
                            ui_selectable_row(
                                move || {
                                    current.with(|entry| entry.as_ref().map(|entry| entry.0))
                                        == Some(id)
                                },
                                move || {
                                    SharedString::from(entry.with(|entry| {
                                        entry
                                            .as_ref()
                                            .map(|(_, name)| name.clone())
                                            .unwrap_or_default()
                                    }))
                                },
                                move || {
                                    selected_char.set(Some(id));
                                },
                                text(move || {
                                    entry.with(|entry| {
                                        entry
                                            .as_ref()
                                            .map(|(_, name)| name.clone())
                                            .unwrap_or_default()
                                    })
                                })
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(colors::TEXT_PRIMARY),
                            )
                            .into_element()
                        })
                    }))
                },
            )
            .keys(move || {
                characters.with(|entries| entries.iter().map(|(id, _)| *id).collect::<Vec<_>>())
            })
            .estimated_item_size(px(CHARACTER_ROW_HEIGHT))
            .empty(
                text(move || preferences.text("supports.empty_filter"))
                    .text_sm()
                    .text_color(colors::TEXT_MUTED),
            ),
        );

    let rows = computed(move || {
        let _ = revision.get();
        let _ = preferences.language.get();
        let Some((current, _)) = current.get() else {
            return Vec::new();
        };
        let filter = rank_filter.get();
        let mut rows: Vec<_> = state
            .with(|state| collect_pairs(state).0)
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
                    .any(|conversation| matches!(conversation.state, PhaseState::Unknown { .. })),
                _ => true,
            })
            .collect();
        if sort_mode.get() == 1 {
            rows.sort_by_key(|pair| (std::cmp::Reverse(pair.points), pair.pair_hash));
        }
        rows
    });
    let row_report = Rc::clone(&report_result);
    let detail_points = Rc::clone(&row_points);
    let detail_resets = Rc::clone(&row_resets);
    let detail = view()
        .test_id("support-partners")
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .p_3()
        .gap_2()
        .bg(colors::BG_CARD)
        .rounded_lg()
        .border_1()
        .border_color(colors::BORDER_SUBTLE)
        .child(
            text(move || {
                current
                    .get()
                    .map(|(_, name)| name)
                    .unwrap_or_else(|| preferences.text("supports.partners"))
            })
            .text_base()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(colors::TEXT_HEADING),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    view()
                        .test_id("support-rank-filter")
                        .flex_1()
                        .min_w(px(RANK_FILTER_MIN_WIDTH))
                        .child(workspace_slot_select(
                            move || Some(preferences.text("supports.rank_filter").into()),
                            move || {
                                RANK_FILTER_KEYS
                                    .iter()
                                    .enumerate()
                                    .map(|(index, key)| {
                                        SelectItem::new(index.to_string(), preferences.text(key))
                                    })
                                    .collect()
                            },
                            move || Some(rank_filter.get().to_string().into()),
                            view()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(
                                    text(move || {
                                        let selected = RANK_FILTER_KEYS
                                            .get(rank_filter.get())
                                            .unwrap_or(&RANK_FILTER_KEYS[0]);
                                        format!(
                                            "{}: {}",
                                            preferences.text("supports.rank_filter"),
                                            preferences.text(selected)
                                        )
                                    })
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_sm(),
                                )
                                .child(icon_chevron_down(14.0)),
                            || false,
                            move |next| {
                                if let Some(index) =
                                    next.as_ref().and_then(|next| next.parse::<usize>().ok())
                                    && index < RANK_FILTER_KEYS.len()
                                {
                                    rank_filter.set(index);
                                }
                            },
                        )),
                )
                .child(
                    view().flex_row().child(
                        category_filter_bar_reactive(
                            move || {
                                let names = [
                                    preferences.text("supports.sort_default"),
                                    preferences.text("supports.sort_points"),
                                ];
                                names.to_vec()
                            },
                            sort_mode,
                            None,
                        )
                        .flex_none(),
                    ),
                ),
        )
        .child(
            ui_virtual_list(
                move || rows.with(Vec::len),
                move |position| {
                    let report = Rc::clone(&row_report);
                    let points = Rc::clone(&detail_points);
                    let resets = Rc::clone(&detail_resets);
                    let pair =
                        computed(move || rows.with(|rows| rows.get(position.index()).cloned()));
                    let pair_key = computed(move || {
                        pair.with(|pair| pair.as_ref().map(|pair| pair.pair_hash))
                    });
                    let index = computed(move || position.index());
                    view().child(dynamic(move || {
                        let Some(_) = pair_key.get() else {
                            return view().into_element();
                        };
                        untracked(|| {
                            support_row(
                                state,
                                feedback,
                                revision,
                                is_dirty,
                                drafts_revision,
                                pair,
                                index,
                                current,
                                number_input_labels(state),
                                Rc::clone(&report),
                                Rc::clone(&points),
                                Rc::clone(&resets),
                            )
                            .into_element()
                        })
                    }))
                },
            )
            .keys(move || {
                rows.with(|rows| rows.iter().map(|pair| pair.pair_hash).collect::<Vec<_>>())
            })
            .estimated_item_size(px(PARTNER_ROW_HEIGHT))
            .test_id("support-partners-scroll")
            .element_ref(&scroll_ref)
            .initial_scroll_index((initial_offset / PARTNER_ROW_HEIGHT) as usize)
            .on_layout(move |_: &Bounds<Points>| {
                if restore_scroll.replace(false) {
                    scroll_ref.scroll_to_offset(px(initial_offset), false);
                }
            })
            .on_scroll(move |event: &ScrollEvent| scroll_offset.set(event.offset.y.0))
            .empty(
                text(move || preferences.text("supports.empty_filter"))
                    .text_sm()
                    .text_color(colors::TEXT_MUTED),
            ),
        );

    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap_3()
        .child(toolbar)
        .child(
            ui_resizable()
                .on_resize(move |sizes: &Vec<Points>| {
                    if let Some(width) = sizes.first() {
                        split_width.set(width.0);
                    }
                })
                .child(
                    ui_resizable_panel()
                        .size(px(split_width.get_untracked()))
                        .size_range(px(CHARACTER_PANE_MIN_WIDTH)..px(CHARACTER_PANE_MAX_WIDTH))
                        .child(characters_card),
                )
                .child(ui_resizable_panel().child(detail)),
        )
        .child(confirm_dialog(
            confirm_max_points_open,
            move || {
                state.with(|s| {
                    let count = s
                        .active_save()
                        .and_then(|save| save.supports(s.catalog.support_point_hashes()))
                        .map_or(0, |m| m.entries.len());
                    ConfirmDialogProps::localized(
                        s.t("supports.max_all_points"),
                        s.t("supports.max_all_points_preview")
                            .replace("{count}", &count.to_string()),
                        DialogVariant::Warning,
                        s.t("action.confirm"),
                        |key| s.t(key),
                    )
                })
            },
            {
                let row_points = row_points.clone();
                let row_resets = row_resets.clone();
                let report_result = report_result.clone();
                move || {
                    let points = state.with(|s| {
                        let Some(matrix) = s
                            .active_save()
                            .and_then(|save| save.supports(s.catalog.support_point_hashes()))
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
                    ConfirmDialogProps::localized(
                        s.t("supports.unlock_all_conversations"),
                        s.t("supports.unlock_all_preview")
                            .replace("{unlockable}", &unlockable.to_string())
                            .replace("{skipped}", &skipped.to_string()),
                        DialogVariant::Warning,
                        s.t("action.confirm"),
                        |key| s.t(key),
                    )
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
                        feedback.success(state.with(|s| {
                            s.t("supports.unlocked_count")
                                .replace("{count}", &targets.len().to_string())
                        }));
                        sync_revision();
                    }
                    Err(err) => {
                        tracing::warn!(%err, "unlock support conversations failed");
                        feedback.error(preferences.text("status.command_failed"));
                    }
                }
            },
            move || {},
        ))
}

#[allow(clippy::too_many_arguments)]
fn support_row(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    revision: Signal<u64>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    pair: Memo<Option<SupportPairDisplay>>,
    index: Memo<usize>,
    current: Memo<Option<(u32, String)>>,
    number_labels: crate::ui::NumberInputLabels,
    report_result: Rc<dyn Fn(Result<(), String>)>,
    row_points: Rc<RefCell<HashMap<u32, Signal<u32>>>>,
    row_resets: Rc<RefCell<HashMap<u32, Signal<u64>>>>,
) -> impl IntoElement {
    let initial = pair
        .get_untracked()
        .expect("a support row is mounted for its current pair identity");
    let pair_hash = initial.pair_hash;
    let preferences = PreferencesStore::for_state(state);
    let editable = state.with(|app| app.active_file_editable());
    let point_signal = row_points
        .borrow()
        .get(&pair_hash)
        .copied()
        .unwrap_or_else(|| signal(initial.points));
    let row_reset = row_resets
        .borrow()
        .get(&pair_hash)
        .copied()
        .unwrap_or_else(|| signal(0u64));
    let point_values = initial.points;
    let partner_label = move || {
        let current_id = current.get().map(|(identity, _)| identity);
        pair.with(|pair| {
            pair.as_ref()
                .map(|pair| {
                    let partner = if Some(pair.left_id) == current_id {
                        &pair.right
                    } else {
                        &pair.left
                    };
                    partner.clone()
                })
                .unwrap_or_default()
        })
    };
    let draft_key = state.with(|s| {
        s.current_file_id
            .map(|file_id| projection::draft_key(file_id.0, pair_hash))
    });
    let draft = numeric_draft(
        state,
        is_dirty,
        Some(drafts_revision),
        draft_key,
        None,
        support_draft_field(pair_hash),
        "units.invalid_draft",
    );
    let rank_cell = view().w_full().child(
        text(move || {
            pair.with(|pair| {
                pair.as_ref()
                    .map(|pair| {
                        format!(
                            "{} {} · {} {}",
                            preferences.text("supports.points_level_short"),
                            pair.rank_label,
                            preferences.text("supports.relationship_rank_short"),
                            pair.relationship_label,
                        )
                    })
                    .unwrap_or_default()
            })
        })
        .w_full()
        .text_xs()
        .text_color(colors::TEXT_SECONDARY),
    );
    let unverified_conversations = computed(move || {
        pair.with(|pair| {
            pair.as_ref().is_some_and(|pair| {
                pair.conversations
                    .iter()
                    .all(|conversation| conversation.support == StageSupport::Unknown)
            })
        })
    });

    let points_and_actions = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            view().flex_1().min_w(px(PARTNER_COLUMN_WIDTH)).child(
                text(partner_label)
                    .test_id(&format!("support-partner-name-{pair_hash:08X}"))
                    .truncate()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::TEXT_PRIMARY),
            ),
        )
        .child(
            view()
                .w(px(POINTS_COLUMN_WIDTH))
                .flex_none()
                .child(ui_number_input(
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
                    .accessibility_label(move || {
                        let title = pair.with(|pair| {
                            pair.as_ref()
                                .map(|pair| {
                                    preferences
                                        .text("supports.points_editor_label")
                                        .replace("{pair}", &pair.title)
                                        .replace("{rank}", &pair.relationship_label)
                                })
                                .unwrap_or_default()
                        });
                        SharedString::from(format!(
                            "{} {title}",
                            preferences.text("supports.col_points")
                        ))
                    })
                    .initial_draft(draft.0)
                    .reset_token(row_reset)
                    .on_draft(draft.1)
                    .compact()
                    .suffix(move || SharedString::from(preferences.text("supports.points_suffix"))),
                )),
        )
        .child(
            view()
                .flex_none()
                .flex_row()
                .justify_end()
                .gap_2()
                .child(
                    ui_button(
                        move || preferences.text("supports.max_points_short"),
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
                    .accessibility_label(move || {
                        SharedString::from(preferences.text("supports.max_points_btn"))
                    }),
                )
                .child(
                    ui_button(
                        move || preferences.text("supports.reset_points_short"),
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
                    .accessibility_label(move || {
                        SharedString::from(preferences.text("supports.reset_points"))
                    }),
                ),
        );

    view()
        .test_id(&format!("support-pair-{pair_hash:08X}"))
        .flex_col()
        .gap_2()
        .px_3()
        .py_2()
        .bg(move || {
            if index.get().is_multiple_of(2) {
                colors::BG_CARD
            } else {
                colors::BG_CARD_SUBTLE
            }
        })
        .border_b_1()
        .border_color(colors::BORDER_SUBTLE)
        .child(points_and_actions)
        .child(rank_cell)
        .child(when(
            move || unverified_conversations.get(),
            move || {
                view()
                    .test_id(&format!("support-unverified-{pair_hash:08X}"))
                    .w_full()
                    .child(
                        text(move || {
                            format!(
                                "C/B/A/S · {}",
                                preferences.text("supports.unknown_metadata")
                            )
                        })
                        .text_xs()
                        .text_color(colors::STATUS_INFO),
                    )
            },
        ))
        .child(when(
            move || !unverified_conversations.get(),
            move || {
                view()
                    .flex_col()
                    .gap_2()
                    .children((0..2).map(move |stage_row| {
                        view().flex_row().items_start().gap_3().children((0..2).map(
                            move |stage_column| {
                                let conversation_index = stage_row * 2 + stage_column;
                                let conversation = computed(move || {
                                    pair.with(|pair| {
                                        pair.as_ref()
                                            .map(|pair| pair.conversations[conversation_index])
                                    })
                                });
                                conversation_control(
                                    state,
                                    feedback,
                                    is_dirty,
                                    revision,
                                    conversation,
                                )
                            },
                        ))
                    }))
            },
        ))
}

fn conversation_control(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    revision: Signal<u64>,
    conversation: Memo<Option<ConversationProjection>>,
) -> AnyElement {
    let preferences = PreferencesStore::for_state(state);
    let can_act = computed(move || {
        conversation.with(|conversation| {
            conversation.as_ref().is_some_and(|conversation| {
                let eligibility = if conversation.state == PhaseState::Achieved {
                    conversation.set_false
                } else {
                    conversation.set_true
                };
                matches!(
                    (conversation.support, eligibility, conversation.target),
                    (
                        StageSupport::Supported,
                        WriteEligibility::Allowed,
                        ConversationTarget::Exact(_)
                    )
                )
            })
        })
    });
    let detail_label = move || {
        conversation.with(|conversation| {
            let Some(conversation) = conversation else {
                return String::new();
            };
            let status = match conversation.support {
                StageSupport::NotSupported => preferences.text("supports.not_available"),
                StageSupport::Unknown => preferences.text("supports.unknown_metadata"),
                StageSupport::Supported => match conversation.state {
                    PhaseState::Achieved => preferences.text("supports.available"),
                    PhaseState::NotReached => preferences.text("supports.locked"),
                    PhaseState::Unknown { value } => preferences
                        .text("supports.unknown_state")
                        .replace("{value}", &value.to_string()),
                },
            };
            let eligibility = if conversation.state == PhaseState::Achieved {
                conversation.set_false
            } else {
                conversation.set_true
            };
            let reason = write_eligibility_label(state, eligibility);
            let rank = conversation.rank.as_str();
            if reason.is_empty() {
                format!("{rank} {status}")
            } else {
                format!("{rank} {status} · {reason}")
            }
        })
    };
    view()
        .flex_1()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .gap_2()
        .label(move || SharedString::from(detail_label()))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .tooltip(workspace_tooltip(detail_label))
                .child(
                    text(move || {
                        conversation.with(|conversation| {
                            let Some(conversation) = conversation else {
                                return String::new();
                            };
                            let status = match conversation.support {
                                StageSupport::NotSupported => {
                                    preferences.text("supports.stage_unavailable")
                                }
                                StageSupport::Unknown => {
                                    preferences.text("supports.stage_unverified")
                                }
                                StageSupport::Supported => match conversation.state {
                                    PhaseState::Achieved => preferences.text("supports.available"),
                                    PhaseState::NotReached => preferences.text("supports.locked"),
                                    PhaseState::Unknown { value } => preferences
                                        .text("supports.unknown_state")
                                        .replace("{value}", &value.to_string()),
                                },
                            };
                            let rank = conversation.rank.as_str();
                            format!("{rank} {status}")
                        })
                    })
                    .flex_1()
                    .min_w(px(0.0))
                    .text_xs()
                    .text_color(move || {
                        conversation.with(|conversation| match conversation {
                            Some(conversation)
                                if conversation.state == PhaseState::Achieved
                                    && conversation.support == StageSupport::Supported =>
                            {
                                colors::STATUS_SUCCESS
                            }
                            Some(conversation)
                                if matches!(conversation.state, PhaseState::Unknown { .. }) =>
                            {
                                colors::STATUS_WARNING
                            }
                            _ => colors::TEXT_MUTED,
                        })
                    }),
                ),
        )
        .child(when(
            move || {
                conversation.with(|conversation| {
                    conversation
                        .as_ref()
                        .is_some_and(|conversation| conversation.support == StageSupport::Supported)
                })
            },
            move || {
                ui_button(
                    move || {
                        preferences.text(
                            if conversation.with(|conversation| {
                                conversation.as_ref().is_some_and(|conversation| {
                                    conversation.state == PhaseState::Achieved
                                })
                            }) {
                                "supports.cancel_achieved_short"
                            } else {
                                "supports.mark_achieved_short"
                            },
                        )
                    },
                    ButtonVariant::Ghost,
                    ButtonSize::Sm,
                    move || {
                        if !can_act.get_untracked() {
                            return;
                        }
                        let Some(conversation) = conversation.get_untracked() else {
                            return;
                        };
                        let ConversationTarget::Exact(key) = conversation.target else {
                            return;
                        };
                        let target_value = i32::from(conversation.state != PhaseState::Achieved);
                        let result = state.with(|state| {
                            state.set_flag_at(
                                key.map_index,
                                key.entry_index,
                                key.hash,
                                target_value,
                            )
                        });
                        is_dirty.set(state.with(|state| state.is_dirty()));
                        match result {
                            Ok(()) => {
                                feedback.success(preferences.text("status.command_succeeded"));
                                revision.update(|revision| *revision = revision.wrapping_add(1));
                            }
                            Err(error) => {
                                tracing::warn!(%error, "toggle support conversation failed");
                                feedback.error(preferences.text("status.command_failed"));
                            }
                        }
                    },
                )
                .flex_none()
                .disabled(move || !can_act.get())
                .accessibility_label(move || {
                    SharedString::from(conversation.with(|conversation| {
                        conversation
                            .as_ref()
                            .map(|conversation| {
                                preferences
                                    .text(if conversation.state == PhaseState::Achieved {
                                        "supports.cancel_achieved"
                                    } else {
                                        "supports.mark_achieved"
                                    })
                                    .replace("{value}", conversation.rank.as_str())
                            })
                            .unwrap_or_default()
                    }))
                })
            },
        ))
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

fn read_only_message(state: Stored<AppState>) -> String {
    state.with(|s| s.t("editor.readonly.read_only"))
}

fn set_support_points_checked(
    state: Stored<AppState>,
    pair_hash: u32,
    points: u32,
) -> Result<(), String> {
    if !state.with(|app| app.active_file_editable()) {
        return Err(read_only_message(state));
    }
    state.with(|s| s.set_support_points(pair_hash, points))
}

fn set_support_points_batch_checked(
    state: Stored<AppState>,
    points: &[(u32, u32)],
) -> Result<(), String> {
    if !state.with(|app| app.active_file_editable()) {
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
    let Some(save) = state.active_save() else {
        return (Vec::new(), HashSet::new());
    };
    let catalog = &state.catalog;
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
            let left_name = catalog
                .support_char_pid(left)
                .map(|_| state.support_name_or_unknown(catalog.support_char_name(left).as_ref()))
                .unwrap_or_else(|| state.t("catalog.unknown_unit"));
            let right_name = catalog
                .support_char_pid(right)
                .map(|_| state.support_name_or_unknown(catalog.support_char_name(right).as_ref()))
                .unwrap_or_else(|| state.t("catalog.unknown_unit"));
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
            let relationship_label = relationship_label(state, relationship_rank);
            Some(SupportPairDisplay {
                pair_hash,
                left_id: character_identity(left),
                right_id: character_identity(right),
                left: left_name.clone(),
                right: right_name.clone(),
                title: format!("{left_name} & {right_name}"),
                points: entry.points,
                rank_label,
                relationship_rank,
                relationship_label,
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

fn relationship_label(state: &AppState, rank: Option<SupportRank>) -> String {
    match rank {
        Some(SupportRank::S) => state.t("supports.rank_s_max"),
        Some(SupportRank::A) => state.t("supports.rank_a"),
        Some(SupportRank::B) => state.t("supports.rank_b"),
        Some(SupportRank::C) => state.t("supports.rank_c"),
        None => state.t("supports.rank_none"),
    }
}

fn current_support_points(state: &AppState, pair_hash: u32) -> Option<u32> {
    state
        .active_save()?
        .supports(state.catalog.support_point_hashes())?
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
