//! Convoy storage view over the typed scope/topology read and edit model.
//!
//! The single main Transporter scope is presented as two physical partitions of
//! one warehouse: regular one-per-slot instances (`0..=998`) and fixed-home
//! stacks (`999..=1328`). Slots keep their `SlotKey` through search, sorting and
//! paging while enforcing format-safety guards (`1329` fixed length, `0x61`
//! extended extra protection, quantity anomalies, and catalog rules).

use std::collections::BTreeMap;
use std::rc::Rc;

use nsh_core::prelude::*;

use fefw_core::domain::convoy_topology::{StackHome, Stackability};

use crate::i18n::EditorLabels;
use crate::state::{AppState, DocumentViewState, FeedbackStore, PreferencesStore, TableSignals};
use crate::theme::{colors, layout};
use crate::ui::catalog_picker::{
    CandidateAvailability, CatalogChoice, CatalogChoicesProps, catalog_choices,
};
use crate::ui::{
    ActionError, ButtonSize, ButtonVariant, ConfirmDialogProps, DataTableLabels, DataTableProps,
    DialogVariant, NumberInputProps, ReadOnlyState, TableColumnDef, UnknownReason, card_panel,
    category_filter_bar_reactive, confirm_dialog, icon_more, search_input_box_with_page_reset,
    segmented_container, segmented_item, ui_badge, ui_button, ui_data_table,
    ui_dense_selectable_row, ui_icon_button, ui_menu, ui_menu_item, ui_number_input, ui_sheet,
    workspace_tooltip,
};
use crate::views::number_input_labels;

#[path = "convoy_plan.rs"]
pub mod convoy_plan;
#[path = "convoy_rows.rs"]
pub mod convoy_rows;
#[path = "convoy_scope.rs"]
pub mod convoy_scope;

pub use self::convoy_plan::{ConvoyPlanKind, ConvoyPlanPreview, PlanRejection};
pub use self::convoy_rows::{
    ConvoyCategory, ConvoyOrder, ConvoyRow, ConvoyRowLabel, empty_regular_indexes, filter_rows,
    project_rows, row_for_slot, sort_rows,
};
pub use self::convoy_scope::{
    ConvoyLayoutDetail, ConvoyPartition, ConvoyReasonDetail, ConvoyScopeData,
    capability_reason_detail, missing_scope_detail, regular_quantity_anomaly_detail,
    stackability_detail, stackability_unknown_detail,
};

#[derive(Clone, PartialEq)]
enum PlanPreviewState {
    Ready {
        plan: Box<ConvoyPlanPreview>,
        affected: Vec<u32>,
        single_intent: bool,
    },
    Invalid(PlanRejection),
    Rejected(String),
}

/// Renders the convoy using the current document's retained signals.
pub fn convoy_pane(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    document: DocumentViewState,
) -> impl IntoElement {
    let TableSignals {
        query: search_query,
        category: active_cat,
        page: current_page,
        page_size,
        sort: sort_mode,
    } = document.convoy;
    let partition = document.convoy_partition;
    let selected_slot = document.convoy_selected;
    let plan_preview = signal(None::<PlanPreviewState>);
    let copies = signal(1u16);
    let stack_amount = signal(1u16);
    let convoy_rev = signal(0u64);
    let preferences = PreferencesStore::for_state(state);
    let inspector_open = signal(selected_slot.get_untracked().is_some());
    let spacious = computed(|| window().width.0 >= 1160.0);

    let add_picker_open = signal(false);
    let add_picker_query = signal(String::new());
    let replace_target_slot = signal(None::<u32>);
    let replace_query = signal(String::new());
    let replace_picker_open = signal(false);
    effect(move || {
        replace_picker_open.set(replace_target_slot.get().is_some());
    });
    let clear_confirm_slot = signal(None::<u32>);
    let clear_confirm_open = signal(false);
    effect(move || {
        clear_confirm_open.set(clear_confirm_slot.get().is_some());
    });
    let batch_materials_open = signal(false);
    let batch_materials_qty = signal(999u16);
    let rules_open = signal(false);

    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap_3()
        .child(untracked(move || {
            let Some(scope) = state.with(|s| ConvoyScopeData::load(s)) else {
                return view()
                    .flex_col()
                    .gap_3()
                    .child(card_panel(
                        state.with(|s| s.t("convoy.title")),
                        Some(state.with(|s| s.t("convoy.desc"))),
                        view().child(readonly_line(
                            state,
                            ReadOnlyState::Unknown {
                                reason: UnknownReason::MissingMetadata {
                                    subject: preferences.text("nav.convoy"),
                                },
                            },
                            state.with(|s| render_detail(s, missing_scope_detail())),
                        )),
                    ))
                    .into_element();
            };

            let readiness_state = scope.read_only_state();
            let scope_writable = scope.convoy.write_capability.allows_write();
            let readiness = readonly_line(
                state,
                readiness_state,
                state.with(|s| layout_detail_text(s, scope.layout_detail())),
            );

            let mut partition_bar = segmented_container().flex_none();
            for candidate in ConvoyPartition::ALL {
                let label = move || {
                    preferences.text(match candidate {
                        ConvoyPartition::Regular => "convoy.partition.regular",
                        ConvoyPartition::Stacks => "convoy.partition.stacks",
                    })
                };
                let is_selected = move || partition.get() == candidate;

                partition_bar = partition_bar.child(segmented_item(
                    is_selected,
                    text(label)
                        .text_xs()
                        .number_of_lines(1u32)
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || {
                            if is_selected() {
                                colors::TEXT_ON_PRIMARY
                            } else {
                                colors::TEXT_SECONDARY
                            }
                        }),
                    move || {
                        partition.set(candidate);
                        current_page.set(0);
                        plan_preview.set(None);
                    },
                ));
            }

            let summary_scope = scope.clone();
            let summary = text(move || {
                let _ = convoy_rev.get();
                let partition = partition.get();
                let capacity = state
                    .with(|state| ConvoyScopeData::load(state))
                    .unwrap_or_else(|| summary_scope.clone())
                    .capacity(partition);
                match partition {
                    ConvoyPartition::Regular => preferences
                        .text("convoy.partition.regular_summary")
                        .replace("{occupied}", &capacity.occupied.to_string())
                        .replace("{total}", &capacity.total.to_string())
                        .replace("{free}", &capacity.free().to_string()),
                    ConvoyPartition::Stacks => preferences
                        .text("convoy.partition.stacks_summary")
                        .replace("{occupied}", &capacity.occupied.to_string())
                        .replace("{total}", &capacity.total.to_string()),
                }
            })
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors::TEXT_MUTED);

            let category_bar = category_filter_bar_reactive(
                move || {
                    [
                        "convoy.cat_all",
                        "convoy.cat_swords",
                        "convoy.cat_lances",
                        "convoy.cat_axes",
                        "convoy.cat_bows",
                        "convoy.cat_magic",
                        "convoy.cat_consumables",
                        "convoy.cat_other",
                    ]
                    .map(|key| preferences.text(key))
                    .to_vec()
                },
                active_cat,
                Some(current_page),
            );
            let sort_bar = category_filter_bar_reactive(
                move || {
                    [
                        "convoy.sort_slot",
                        "convoy.sort_name",
                        "convoy.sort_category",
                        "convoy.sort_quantity",
                    ]
                    .map(|key| preferences.text(key))
                    .to_vec()
                },
                sort_mode,
                Some(current_page),
            );
            let add_button = ui_button(
                move || preferences.text("convoy.add_item"),
                ButtonVariant::Primary,
                ButtonSize::Sm,
                move || {
                    inspector_open.set(false);
                    add_picker_query.set(String::new());
                    add_picker_open.set(true);
                },
            )
            .disabled(!scope_writable);

            let batch_materials_button =
                when(move || partition.get() == ConvoyPartition::Stacks, {
                    move || {
                        ui_button(
                            move || preferences.text("convoy.batch_materials_btn"),
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || {
                                inspector_open.set(false);
                                batch_materials_open.set(true);
                            },
                        )
                        .disabled(move || {
                            let _ = convoy_rev.get();
                            !scope_writable
                                || state.with(|state| ConvoyScopeData::load(state)).is_none_or(
                                    |scope| scope.capacity(ConvoyPartition::Stacks).occupied == 0,
                                )
                        })
                    }
                });
            let rules_button = ui_button(
                move || preferences.text("convoy.rules_btn"),
                ButtonVariant::Ghost,
                ButtonSize::Sm,
                move || rules_open.set(true),
            );

            let top_panel = view()
                .flex_col()
                .gap_2()
                .child(
                    text(move || preferences.text("convoy.title"))
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(if scope_writable {
                    view().into_element()
                } else {
                    readiness.into_element()
                })
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(partition_bar)
                        .child(summary)
                        .child(
                            view()
                                .flex_1()
                                .flex_row()
                                .items_center()
                                .justify_end()
                                .child(rules_button),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(view().w_56().child(search_input_box_with_page_reset(
                            move || preferences.text("convoy.search_placeholder"),
                            search_query,
                            current_page,
                        )))
                        .child(sort_bar)
                        .child(batch_materials_button)
                        .child(view().flex_none().child(add_button)),
                )
                .child(category_bar);

            let all_rows = computed(move || {
                let _ = convoy_rev.get();
                let _ = preferences.language.get();
                state.with(|s| {
                    let Some(scope) = ConvoyScopeData::load(s) else {
                        return Vec::new();
                    };
                    let mut rows = Vec::new();
                    for partition in ConvoyPartition::ALL {
                        rows.extend(self::convoy_rows::project_rows(
                            &scope.convoy,
                            partition,
                            |item_id| {
                                let raw_name = s.item_name(item_id);
                                let name = raw_name
                                    .strip_prefix("IID_")
                                    .unwrap_or(&raw_name)
                                    .to_string();
                                let kind = s.item_kind(item_id);
                                ConvoyRowLabel {
                                    name,
                                    kind,
                                    kind_label: s.item_kind_label(kind),
                                }
                            },
                        ));
                    }
                    rows
                })
            });

            let (slot_width, category_width, qty_width, action_width) = (56.0, 112.0, 96.0, 64.0);
            let columns = computed(move || {
                vec![
                    TableColumnDef::fixed(preferences.text("convoy.col_slot"), slot_width),
                    TableColumnDef::flex(preferences.text("convoy.col_name")),
                    TableColumnDef::fixed(preferences.text("convoy.col_category"), category_width),
                    TableColumnDef::fixed(preferences.text("convoy.col_quantity"), qty_width),
                    TableColumnDef::fixed(preferences.text("convoy.col_actions"), action_width),
                ]
            });

            let table_rows = all_rows;

            let rows = computed(move || {
                let partition = partition.get();
                let category = ConvoyCategory::from_index(active_cat.get());
                let query = search_query.get();
                let order = ConvoyOrder::from_index(sort_mode.get());
                let rows: Vec<ConvoyRow> = table_rows.with(|rows| {
                    rows.iter()
                        .filter(|row| row.partition == partition)
                        .cloned()
                        .collect()
                });
                let mut rows = filter_rows(&rows, &query, category);
                sort_rows(&mut rows, order);
                rows
            });
            let labels = computed(move || {
                let _ = preferences.language.get();
                DataTableLabels::localized(state.with(|s| s.t("convoy.empty_filter")), |key| {
                    preferences.text(key)
                })
            });

            let table = ui_data_table(DataTableProps {
                columns,
                items: rows,
                current_page,
                page_size,
                labels,
                row_key: Box::new(|row: &ConvoyRow| row.identity()),
                render_row: Box::new(move |row: Memo<Option<ConvoyRow>>, _row_idx| {
                    let is_selected = move || {
                        row.with(|row| {
                            row.as_ref()
                                .is_some_and(|row| selected_slot.get() == Some(row.slot_index))
                        })
                    };
                    let label = move || {
                        row.with(|row| {
                            row.as_ref()
                                .map(|row| {
                                    format!(
                                        "#{} · {} · {}{}",
                                        row.display_slot(),
                                        row.name,
                                        row.kind_label,
                                        if row.quantity_anomaly {
                                            format!(
                                                " · {}",
                                                preferences
                                                    .text("convoy.rule.quantity_anomaly")
                                                    .replace(
                                                        "{quantity}",
                                                        &row.quantity.to_string()
                                                    )
                                            )
                                        } else {
                                            String::new()
                                        },
                                    )
                                })
                                .unwrap_or_default()
                        })
                    };

                    let on_press = move || {
                        let Some(row) = row.get_untracked() else {
                            return;
                        };
                        selected_slot.set(Some(row.slot_index));
                        inspector_open.set(true);
                        plan_preview.set(None);
                    };
                    let qty_text = move || {
                        row.with(|row| {
                            row.as_ref()
                                .map(|row| match row.home {
                                    Some(_) => format!(
                                        "{} / {}",
                                        row.quantity,
                                        row.capacity.unwrap_or(row.quantity)
                                    ),
                                    None => format!("×{}", row.quantity),
                                })
                                .unwrap_or_default()
                        })
                    };
                    let clear_allowed = move || {
                        row.with(|row| {
                            row.as_ref().is_some_and(|row| {
                                scope_writable
                                    && !row.quantity_anomaly
                                    && !row.stackability.is_unknown()
                            })
                        })
                    };
                    let replace_allowed = move || {
                        row.with(|row| {
                            row.as_ref().is_some_and(|row| {
                                scope_writable
                                    && !row.quantity_anomaly
                                    && !row.stackability.is_unknown()
                                    && !(row.partition == ConvoyPartition::Regular
                                        && row.tag == 0x61)
                            })
                        })
                    };
                    view().child(ui_dense_selectable_row(
                        is_selected,
                        label,
                        on_press,
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                view().w(px(slot_width)).flex_none().child(
                                    text(move || {
                                        row.with(|row| {
                                            row.as_ref()
                                                .map(|row| format!("#{:03}", row.display_slot()))
                                                .unwrap_or_default()
                                        })
                                    })
                                    .number_of_lines(1u32)
                                    .text_xs()
                                    .font_family("monospace")
                                    .text_color(colors::TEXT_MUTED),
                                ),
                            )
                            .child(
                                text(move || {
                                    row.with(|row| {
                                        row.as_ref()
                                            .map(|row| {
                                                if row.quantity_anomaly {
                                                    format!(
                                                        "{} · {}",
                                                        row.name,
                                                        preferences
                                                            .text("convoy.rule.quantity_anomaly")
                                                            .replace(
                                                                "{quantity}",
                                                                &row.quantity.to_string(),
                                                            )
                                                    )
                                                } else {
                                                    row.name.clone()
                                                }
                                            })
                                            .unwrap_or_default()
                                    })
                                })
                                .flex_1()
                                .min_w(px(0.0))
                                .truncate()
                                .tooltip(workspace_tooltip(label))
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(move || {
                                    if row.with(|row| {
                                        row.as_ref().is_some_and(|row| row.quantity_anomaly)
                                    }) {
                                        colors::STATUS_WARNING
                                    } else {
                                        colors::TEXT_PRIMARY
                                    }
                                }),
                            )
                            .child(view().w(px(category_width)).flex_none().child(ui_badge(
                                move || {
                                    row.with(|row| {
                                        row.as_ref()
                                            .map(|row| row.kind_label.clone())
                                            .unwrap_or_default()
                                    })
                                },
                                move || {
                                    row.with(|row| {
                                        row.as_ref()
                                            .map(|row| badge_variant(row.kind))
                                            .unwrap_or(crate::ui::BadgeVariant::Default)
                                    })
                                },
                            )))
                            .child(
                                view().w(px(qty_width)).flex_none().child(
                                    text(qty_text)
                                        .w_full()
                                        .number_of_lines(1u32)
                                        .text_right()
                                        .text_xs()
                                        .font_family("monospace")
                                        .text_color(colors::TEXT_PRIMARY),
                                ),
                            )
                            .child({
                                let replace_label = move || {
                                    preferences.text(
                                        if row.with(|row| {
                                            row.as_ref().is_some_and(|row| {
                                                row.partition == ConvoyPartition::Stacks
                                            })
                                        }) {
                                            "convoy.action.adjust"
                                        } else {
                                            "convoy.action.replace"
                                        },
                                    )
                                };
                                view().w(px(action_width)).flex_none().child(
                                    ui_menu()
                                        .trigger(ui_icon_button(
                                            move || preferences.text("convoy.col_actions"),
                                            icon_more(14.0),
                                            || {},
                                        ))
                                        .child(
                                            ui_menu_item()
                                                .child(
                                                    text(move || {
                                                        preferences.text("convoy.action.details")
                                                    })
                                                    .text_sm(),
                                                )
                                                .on_select(move || {
                                                    let Some(row) = row.get_untracked() else {
                                                        return;
                                                    };
                                                    selected_slot.set(Some(row.slot_index));
                                                    inspector_open.set(true);
                                                    plan_preview.set(None);
                                                }),
                                        )
                                        .child(
                                            ui_menu_item()
                                                .child(text(replace_label).text_sm())
                                                .disabled(move || !replace_allowed())
                                                .on_select(move || {
                                                    let Some(row) = row.get_untracked() else {
                                                        return;
                                                    };
                                                    selected_slot.set(Some(row.slot_index));

                                                    if row.partition == ConvoyPartition::Stacks {
                                                        stack_amount.set(row.quantity.max(1));
                                                        inspector_open.set(true);
                                                    } else {
                                                        inspector_open.set(false);
                                                        replace_query.set(String::new());
                                                        replace_target_slot
                                                            .set(Some(row.slot_index));
                                                    }
                                                }),
                                        )
                                        .child(
                                            ui_menu_item()
                                                .child(
                                                    text(move || {
                                                        preferences.text("convoy.action.clear")
                                                    })
                                                    .text_sm()
                                                    .text_color(colors::TEXT_DANGER),
                                                )
                                                .disabled(move || !clear_allowed())
                                                .on_select(move || {
                                                    let Some(row) = row.get_untracked() else {
                                                        return;
                                                    };
                                                    inspector_open.set(false);
                                                    clear_confirm_slot.set(Some(row.slot_index));
                                                }),
                                        ),
                                )
                            }),
                    ))
                }),
            });

            let detail_rows = all_rows;
            let detail_row = computed(move || {
                selected_slot
                    .get()
                    .and_then(|index| detail_rows.with(|rows| row_for_slot(rows, index).cloned()))
                    .filter(|row| row.partition == partition.get())
            });
            let detail_identity =
                computed(move || detail_row.with(|row| row.as_ref().map(ConvoyRow::identity)));
            let amount_draft = signal(None::<String>);
            let amount_focused = signal(false);
            let transfer_focus = signal(false);
            let previous_spacious = stored(spacious.get_untracked());
            effect(move || {
                let next = spacious.get();
                if previous_spacious.replace(next) != next {
                    transfer_focus.set(amount_focused.get_untracked());
                }
            });
            effect(move || {
                let _ = detail_identity.get();
                amount_draft.set(None);
            });
            let details = Rc::new(move || {
                let Some(_) = detail_identity.get() else {
                    return view()
                        .p_3()
                        .child(
                            text(move || preferences.text("convoy.detail.no_selection"))
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                        )
                        .into_element();
                };
                untracked(|| {
                    view()
                        .flex_col()
                        .gap_3()
                        .child(dynamic(move || {
                            let _ = convoy_rev.get();
                            let _ = preferences.language.get();
                            let detail_copy = state.with(|state| ConvoyText::load(state));
                            if state.with(|state| ConvoyScopeData::load(state)).is_none() {
                                return view().into_element();
                            }
                            let Some(row) = detail_row.get() else {
                                return view().into_element();
                            };
                            let extras = row
                                .extra
                                .iter()
                                .map(|byte| format!("{byte:02X}"))
                                .collect::<Vec<_>>()
                                .join(" ");
                            let stack_detail = state
                                .with(|s| render_detail(s, stackability_detail(&row.stackability)))
                                .unwrap_or_default();
                            let capability = if row.quantity_anomaly {
                                ReadOnlyState::Unknown {
                                    reason: UnknownReason::UnknownValue {
                                        subject: row.name.clone(),
                                    },
                                }
                            } else if row.write_capability.allows_write() {
                                ReadOnlyState::Editable
                            } else if row.stackability.is_unknown() {
                                ReadOnlyState::Unknown {
                                    reason: UnknownReason::MissingMetadata {
                                        subject: row.name.clone(),
                                    },
                                }
                            } else {
                                ReadOnlyState::ReadOnly {
                                    reason: crate::ui::ReadOnlyReason::Capability {
                                        action: preferences.text("convoy.plan.apply"),
                                        subject: row.name.clone(),
                                    },
                                }
                            };
                            let reason = if row.quantity_anomaly {
                                regular_quantity_anomaly_detail(row.quantity)
                            } else if row.stackability.is_unknown() {
                                stackability_detail(&row.stackability)
                            } else {
                                capability_reason_detail(row.write_capability.reason())
                            };
                            let readonly = readonly_line(
                                state,
                                capability,
                                state.with(|s| render_detail(s, reason)),
                            );
                            card_panel(
                                detail_copy.detail_title.clone(),
                                Some(
                                    detail_copy
                                        .detail_scope_line
                                        .replace("{slot}", &row.display_slot().to_string()),
                                ),
                                view().flex_col().gap_2().child(readonly).child(detail_grid(
                                    &row,
                                    &extras,
                                    &stack_detail,
                                    &detail_copy,
                                )),
                            )
                            .into_element()
                        }))
                        .child(plan_panel(
                            state,
                            feedback,
                            is_dirty,
                            convoy_rev,
                            detail_row,
                            plan_preview,
                            copies,
                            stack_amount,
                            amount_draft,
                            amount_focused,
                            transfer_focus,
                        ))
                        .into_element()
                })
            });

            let dock_details = Rc::clone(&details);
            let sheet_details = Rc::clone(&details);
            view()
                .flex_col()
                .flex_1()
                .min_h(px(0.0))
                .gap_3()
                .child(top_panel)
                .child(
                    view()
                        .flex_row()
                        .flex_1()
                        .min_h(px(0.0))
                        .gap_3()
                        .child(view().flex_1().min_w(px(0.0)).min_h(px(0.0)).child(table))
                        .child(when(
                            move || spacious.get() && inspector_open.get(),
                            move || {
                                let details = Rc::clone(&dock_details);
                                view()
                                    .test_id("convoy-docked-inspector")
                                    .w(px(layout::INSPECTOR_WIDTH))
                                    .min_h(px(0.0))
                                    .child(ui_button(
                                        move || preferences.text("action.dismiss"),
                                        ButtonVariant::Ghost,
                                        ButtonSize::Sm,
                                        move || inspector_open.set(false),
                                    ))
                                    .child(scroll().flex_1().child(dynamic(move || details())))
                            },
                        )),
                )
                .child(when(
                    move || !spacious.get(),
                    move || {
                        let details = Rc::clone(&sheet_details);
                        ui_sheet(
                            inspector_open,
                            move || preferences.text("convoy.detail.title"),
                            move || preferences.text("action.dismiss"),
                            scroll().flex_1().child(dynamic(move || details())),
                            || {},
                        )
                    },
                ))
                .into_element()
        }))
        .child(render_add_item_dialog(
            state,
            feedback,
            is_dirty,
            convoy_rev,
            add_picker_open,
            add_picker_query,
            partition,
        ))
        .child(render_replace_slot_dialog(
            state,
            feedback,
            is_dirty,
            convoy_rev,
            replace_picker_open,
            replace_target_slot,
            replace_query,
        ))
        .child(render_clear_confirm_dialog(
            state,
            feedback,
            is_dirty,
            convoy_rev,
            clear_confirm_open,
            clear_confirm_slot,
            selected_slot,
        ))
        .child(render_batch_materials_dialog(
            state,
            feedback,
            is_dirty,
            convoy_rev,
            batch_materials_open,
            batch_materials_qty,
        ))
        .child(render_rules_dialog(state, rules_open))
}

#[allow(clippy::too_many_arguments)]
fn plan_panel(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    convoy_rev: Signal<u64>,
    row: Memo<Option<ConvoyRow>>,
    plan_preview: Signal<Option<PlanPreviewState>>,
    copies: Signal<u16>,
    stack_amount: Signal<u16>,
    amount_draft: Signal<Option<String>>,
    amount_focused: Signal<bool>,
    transfer_focus: Signal<bool>,
) -> impl IntoElement {
    let initial_row = row.get_untracked().expect("selected convoy row is mounted");
    let partition = initial_row.partition;
    let max_regular = state.with(|state| {
        ConvoyScopeData::load(state)
            .map(|scope| scope.capacity(ConvoyPartition::Regular).total)
            .and_then(|total| u16::try_from(total).ok())
            .unwrap_or(1)
            .max(1)
    });
    let max_stack = initial_row.capacity.unwrap_or(999).max(1);
    let preferences = PreferencesStore::for_state(state);
    let number_labels = number_input_labels(state);
    let input_ref = element_ref();
    input_ref.on_focus_in(move || amount_focused.set(true));
    input_ref.on_focus_out(move || amount_focused.set(false));
    let input_label = move || {
        preferences.text(match partition {
            ConvoyPartition::Regular => "convoy.plan.copies",
            ConvoyPartition::Stacks => "convoy.plan.set_qty",
        })
    };

    let preview = move || {
        let Some(row) = row.get_untracked() else {
            return;
        };
        let Some(scope) = state.with(|state| ConvoyScopeData::load(state)) else {
            return;
        };
        let result = match partition {
            ConvoyPartition::Regular => ConvoyPlanPreview::add_regular(
                &scope.file,
                &scope.convoy,
                row.item_id,
                copies.get(),
            ),
            ConvoyPartition::Stacks => ConvoyPlanPreview::set_stack(
                &scope.file,
                &scope.convoy,
                row.slot_index,
                stack_amount.get(),
            ),
        };
        plan_preview.set(Some(match result {
            Ok(plan) => PlanPreviewState::Ready {
                affected: plan.affected_indexes(),
                single_intent: plan.is_single_intent(),
                plan: Box::new(plan),
            },
            Err(rejection) => PlanPreviewState::Invalid(rejection),
        }));
    };

    let input = match partition {
        ConvoyPartition::Regular => ui_number_input(
            NumberInputProps::new(copies, 1u16, max_regular, 1u16, number_labels, move |_| {
                preview();
                true
            })
            .accessibility_label(input_label)
            .element_ref(&input_ref)
            .initial_draft(amount_draft.get_untracked().map(SharedString::from))
            .on_draft(Box::new(move |draft, _| {
                amount_draft.set(draft.map(str::to_owned))
            }))
            .compact(),
        )
        .into_element(),
        ConvoyPartition::Stacks => ui_number_input(
            NumberInputProps::new(
                stack_amount,
                1u16,
                max_stack,
                1u16,
                number_labels,
                move |_| {
                    preview();
                    true
                },
            )
            .accessibility_label(input_label)
            .element_ref(&input_ref)
            .initial_draft(amount_draft.get_untracked().map(SharedString::from))
            .on_draft(Box::new(move |draft, _| {
                amount_draft.set(draft.map(str::to_owned))
            }))
            .compact(),
        )
        .into_element(),
    };

    let rule_text = move || {
        let _ = convoy_rev.get();
        let Some(row) = row.get() else {
            return String::new();
        };
        let Some(scope) = state.with(|state| ConvoyScopeData::load(state)) else {
            return String::new();
        };
        let capacity = scope.capacity(partition);
        match partition {
            ConvoyPartition::Regular => preferences
                .text("convoy.plan.regular_rule")
                .replace("{free}", &capacity.free().to_string())
                .replace("{max}", &capacity.free().to_string()),
            ConvoyPartition::Stacks => preferences
                .text("convoy.plan.stack_rule")
                .replace(
                    "{home}",
                    &home_label(
                        row.home,
                        row.capacity,
                        &preferences.text("convoy.detail.home_template"),
                    ),
                )
                .replace("{max}", &row.capacity.unwrap_or(999).to_string()),
        }
    };
    let preview_button = ui_button(
        move || preferences.text("convoy.plan.preview"),
        ButtonVariant::Secondary,
        ButtonSize::Sm,
        preview,
    );
    let apply_button = ui_button(
        move || preferences.text("convoy.plan.apply"),
        ButtonVariant::Primary,
        ButtonSize::Sm,
        move || {
            let Some(PlanPreviewState::Ready { plan, .. }) = plan_preview.get() else {
                return;
            };
            match execute_convoy_plan(state, plan.as_ref()) {
                Ok(()) => {
                    is_dirty.set(state.with(|s| s.is_dirty()));
                    plan_preview.set(None);
                    feedback.success(state.with(|s| s.t("status.command_succeeded")));
                    convoy_rev.update(|r| *r = r.wrapping_add(1));
                }
                Err(reason) => {
                    plan_preview.set(Some(PlanPreviewState::Rejected(reason.clone())));
                    feedback.error(reason);
                }
            }
        },
    )
    .disabled(move || !matches!(plan_preview.get(), Some(PlanPreviewState::Ready { .. })));

    let status = dynamic(move || {
        let _ = preferences.language.get();
        match plan_preview.get() {
            None => text(preferences.text("convoy.plan.idle"))
                .text_xs()
                .text_color(colors::TEXT_MUTED)
                .into_element(),
            Some(PlanPreviewState::Ready {
                affected,
                single_intent,
                ..
            }) => view()
                .flex_col()
                .gap_1()
                .child(
                    text(format!(
                        "{} {}",
                        preferences.text("convoy.plan.ready"),
                        affected
                            .iter()
                            .map(|index| format!("#{}", index.saturating_add(1)))
                            .collect::<Vec<_>>()
                            .join(", "),
                    ))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::STATUS_SUCCESS),
                )
                .child(
                    text(if single_intent {
                        preferences.text("convoy.plan.single_intent")
                    } else {
                        preferences.text("convoy.plan.batch_request")
                    })
                    .text_xs()
                    .text_color(colors::TEXT_MUTED),
                )
                .into_element(),
            Some(failure) => {
                let reason = match failure {
                    PlanPreviewState::Invalid(rejection) => {
                        state.with(|state| rejection_text(state, &rejection))
                    }
                    PlanPreviewState::Rejected(reason) => reason,
                    PlanPreviewState::Ready { .. } => {
                        unreachable!("ready preview is rendered above")
                    }
                };
                view()
                    .flex_col()
                    .gap_1()
                    .child(plan_error(state, reason))
                    .child(
                        text(preferences.text("convoy.plan.rejection_note"))
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                    )
                    .into_element()
            }
        }
    });

    view()
        .flex_col()
        .gap_2()
        .p_2()
        .rounded_md()
        .bg(colors::BG_CARD_SUBTLE)
        .on_layout(move |_: &Bounds<Points>| {
            if transfer_focus.get_untracked() {
                transfer_focus.set(false);
                input_ref.focus();
            }
        })
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(
                    text(move || preferences.text("convoy.plan.title"))
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_PRIMARY),
                )
                .child(text(input_label).text_xs().text_color(colors::TEXT_MUTED))
                .child(input)
                .child(preview_button)
                .child(apply_button),
        )
        .child(text(rule_text).text_xs().text_color(colors::TEXT_MUTED))
        .child(status)
}

fn plan_error(state: Stored<AppState>, detail: String) -> impl IntoElement {
    let error = ActionError::Integrity { detail };
    state.with(|app| EditorLabels::new(&app.i18n).action_error_row(error))
}

fn rejection_text(state: &AppState, rejection: &PlanRejection) -> String {
    let item = |id: u32| state.item_name(id);
    match rejection {
        PlanRejection::StaleDocument { .. }
        | PlanRejection::StaleScope { .. }
        | PlanRejection::StaleCollection { .. }
        | PlanRejection::StaleTopology { .. }
        | PlanRejection::StaleCatalog { .. }
        | PlanRejection::SlotChanged { .. }
        | PlanRejection::HomeChanged { .. } => state.t("convoy.rejection.stale"),
        PlanRejection::InitializedRequired { observed_slots } => state
            .t("convoy.rule.layout_uninitialized")
            .replace("{observed}", &observed_slots.to_string()),
        PlanRejection::LayoutAnomalous {
            observed_slots,
            expected_slots,
        } => state
            .t("convoy.rule.layout_anomalous")
            .replace("{observed}", &observed_slots.to_string())
            .replace("{expected}", &expected_slots.to_string()),
        PlanRejection::LayoutUnknown => state.t("convoy.rejection.layout_unknown"),
        PlanRejection::MissingSlot { slot_index } => state
            .t("convoy.rejection.missing_slot")
            .replace("{slot}", &(slot_index + 1).to_string()),
        PlanRejection::InvalidQuantity => state
            .t("convoy.rejection.quantity")
            .replace("{maximum}", "999"),
        PlanRejection::Capacity {
            requested,
            available,
        } => state
            .t("convoy.rejection.capacity")
            .replace("{requested}", &requested.to_string())
            .replace("{available}", &available.to_string()),
        PlanRejection::UnknownStackability { .. } => state.t("convoy.stackability.unknown"),
        PlanRejection::RegularItemRequired { item_id } => state
            .t("convoy.rejection.regular_required")
            .replace("{item}", &item(*item_id)),
        PlanRejection::StackItemRequired { item_id } => state
            .t("convoy.rejection.stack_required")
            .replace("{item}", &item(*item_id)),
        PlanRejection::HomeConflict {
            item_id,
            actual_item,
            home,
        } => state
            .t("convoy.rejection.home_conflict")
            .replace("{item}", &item(*item_id))
            .replace("{actual}", &item(*actual_item))
            .replace("{home}", &(home.slot() + 1).to_string()),
        PlanRejection::DuplicateHome {
            item_id,
            first_slot,
            second_slot,
        } => state
            .t("convoy.rejection.duplicate_home")
            .replace("{item}", &item(*item_id))
            .replace("{first}", &(first_slot + 1).to_string())
            .replace("{second}", &(second_slot + 1).to_string()),
        PlanRejection::StackOverflow {
            item_id,
            current,
            capacity,
            remaining,
        } => state
            .t("convoy.rejection.overflow")
            .replace("{item}", &item(*item_id))
            .replace("{current}", &current.to_string())
            .replace("{capacity}", &capacity.to_string())
            .replace("{remaining}", &remaining.to_string()),
        PlanRejection::QuantityOutOfRange { capacity } => state
            .t("convoy.rejection.quantity")
            .replace("{maximum}", &capacity.to_string()),
        PlanRejection::RegularQuantityAnomaly { quantity, .. } => state
            .t("convoy.rule.quantity_anomaly")
            .replace("{quantity}", &quantity.to_string()),
        PlanRejection::NoChange => state.t("status.no_pending_changes"),
        PlanRejection::NotFixedStack { slot_index } => state
            .t("convoy.rejection.fixed_required")
            .replace("{slot}", &(slot_index + 1).to_string()),
        PlanRejection::NotOccupied { slot_index } => state
            .t("convoy.rejection.occupied_required")
            .replace("{slot}", &(slot_index + 1).to_string()),
        PlanRejection::ExtendedExtraProtected { slot_index } => state
            .t("convoy.rejection.extended")
            .replace("{slot}", &(slot_index + 1).to_string()),
    }
}

fn execute_convoy_plan(state: Stored<AppState>, plan: &ConvoyPlanPreview) -> Result<(), String> {
    state.with(|s| {
        let live = ConvoyScopeData::load(s).ok_or_else(|| s.t("convoy.scope.missing"))?;
        plan.validate_for(&live.file, &live.convoy)
            .map_err(|err| rejection_text(s, &err))?;
        if let Some(intent) = plan.intent.clone() {
            s.submit_editor_intent(intent).map(|_| ()).map_err(|error| {
                tracing::warn!(%error, "apply convoy plan failed");
                s.t("status.command_failed")
            })
        } else {
            let mut updates = BTreeMap::new();
            for slot in &plan.affected {
                if let Some(item_id) = slot.after_item {
                    updates.insert(slot.slot.index() as usize, (item_id, slot.after_quantity));
                }
            }
            s.apply_convoy_batch_slots(plan.binding.file_id, updates)
                .map(|_| ())
        }
    })
}

fn convoy_catalog(
    state: Stored<AppState>,
    query: Signal<String>,
    selected: Signal<Option<u32>>,
    partition: Option<Signal<ConvoyPartition>>,
    test_prefix: &'static str,
    on_choose: impl Fn(u32) + 'static,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let choices = computed(move || {
        let _ = preferences.language.get();
        let query = query.get().trim().to_lowercase();
        let partition = partition.map(|partition| partition.get());
        state.with(|state| {
            let scope = ConvoyScopeData::load(state);
            let mut choices = state.selectable_item_ids().into_iter().filter_map(|id| {
                let name = item_display_name(state, id);
                if !query.is_empty() && !name.to_lowercase().contains(&query) && !format!("0x{id:08x}").contains(&query) {
                    return None;
                }
                let rule = scope.as_ref().and_then(|scope| scope.convoy.topology.as_ref())
                    .map(|topology| topology.stackability(id))
                    .unwrap_or(Stackability::Unknown { reason: fefw_core::domain::convoy_topology::StackabilityUnknownReason::MissingCatalogRule });
                if partition.is_none() && !matches!(rule, Stackability::Regular) {
                    return None;
                }
                let category = match &rule {
                    Stackability::Regular => state.t("convoy.rule.regular"),
                    Stackability::Stack { home, capacity } => state.t("convoy.rule.stack_home")
                        .replace("{home}", &(home.slot() + 1).to_string())
                        .replace("{capacity}", &capacity.to_string()),
                    Stackability::Unknown { .. } => state.t("convoy.rule.unknown"),
                };
                let priority = matches!((&rule, partition),
                    (Stackability::Regular, Some(ConvoyPartition::Regular)) |
                    (Stackability::Stack { .. }, Some(ConvoyPartition::Stacks)));
                Some((priority, CatalogChoice { id, label: name, detail: category,
                    availability: if rule.is_unknown() { CandidateAvailability::Disabled } else { CandidateAvailability::Available } }))
            }).collect::<Vec<_>>();
            choices.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.label.cmp(&right.1.label)).then_with(|| left.1.id.cmp(&right.1.id)));
            choices.into_iter().map(|(_, choice)| choice).collect::<Vec<_>>()
        })
    });
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap_2()
        .child(catalog_choices(CatalogChoicesProps {
            query,
            choices,
            selected,
            search_label: (move || SharedString::from(preferences.text("units.inventory_search")))
                .into_reactive()
                .into(),
            empty_label: (move || {
                preferences.language.get();
                SharedString::from(
                    state.with(|app| app.catalog_choices_empty_text("convoy.empty_filter")),
                )
            })
            .into_reactive()
            .into(),
            test_prefix,
            on_preview: Some(Rc::new(on_choose)),
        }))
        .child(dynamic(move || {
            preferences.language.get();
            selected.get().map_or_else(
                || view().into_element(),
                |hash| {
                    state.with(|app| {
                        crate::ui::catalog_description(
                            app.item_descriptions(hash),
                            app.t("catalog.no_description"),
                            app.t("catalog.parameters_unresolved"),
                        )
                        .into_element()
                    })
                },
            )
        }))
}

fn render_add_item_dialog(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    convoy_rev: Signal<u64>,
    is_open: Signal<bool>,
    query: Signal<String>,
    partition: Signal<ConvoyPartition>,
) -> impl IntoElement {
    let selected_item = signal(None::<u32>);
    let add_copies = signal(1u16);
    let preferences = PreferencesStore::for_state(state);
    when(
        move || is_open.get(),
        move || {
            let number_labels = number_input_labels(state);
            let preview = computed(move || {
                let _ = preferences.language.get();
                selected_item
                    .get()
                    .map(|item_id| add_item_plan(state, item_id, add_copies.get().max(1)))
            });
            let amount_label = move || {
                let regular = selected_item.get().is_some_and(|item_id| {
                    state.with(|state| {
                        ConvoyScopeData::load(state)
                            .and_then(|scope| scope.convoy.topology)
                            .is_some_and(|topology| {
                                matches!(topology.stackability(item_id), Stackability::Regular)
                            })
                    })
                });
                SharedString::from(preferences.text(if regular {
                    "convoy.plan.copies"
                } else {
                    "convoy.plan.amount"
                }))
            };
            ui_sheet(
                is_open,
                move || preferences.text("convoy.add_picker_title"),
                move || preferences.text("action.cancel"),
                view()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .gap_3()
                    .child(convoy_catalog(
                        state,
                        query,
                        selected_item,
                        Some(partition),
                        "convoy-option",
                        move |_| add_copies.set(1),
                    ))
                    .child(when(
                        move || selected_item.get().is_some(),
                        move || {
                            view()
                                .flex_col()
                                .gap_2()
                                .p_2()
                                .rounded_md()
                                .bg(colors::BG_CARD_SUBTLE)
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            text(amount_label)
                                                .text_xs()
                                                .text_color(colors::TEXT_SECONDARY),
                                        )
                                        .child(ui_number_input(
                                            NumberInputProps::new(
                                                add_copies,
                                                1u16,
                                                999u16,
                                                1u16,
                                                number_labels.clone(),
                                                move |quantity| {
                                                    add_copies.set(quantity);
                                                    true
                                                },
                                            )
                                            .compact()
                                            .accessibility_label(amount_label),
                                        )),
                                )
                                .child(
                                    text(move || {
                                        preview.with(|preview| match preview {
                                            Some(Ok(plan)) => format!(
                                                "{} {}",
                                                preferences.text("convoy.plan.ready"),
                                                plan.affected_indexes()
                                                    .into_iter()
                                                    .map(|index| format!("#{}", index + 1))
                                                    .collect::<Vec<_>>()
                                                    .join(", "),
                                            ),
                                            Some(Err(error)) => error.clone(),
                                            None => String::new(),
                                        })
                                    })
                                    .text_xs()
                                    .text_color(move || {
                                        if preview.with(|preview| matches!(preview, Some(Ok(_)))) {
                                            colors::STATUS_SUCCESS
                                        } else {
                                            colors::STATUS_ERROR
                                        }
                                    }),
                                )
                                .child(
                                    ui_button(
                                        move || preferences.text("convoy.plan.apply"),
                                        ButtonVariant::Primary,
                                        ButtonSize::Sm,
                                        move || {
                                            let Some(Ok(plan)) = preview.get_untracked() else {
                                                return;
                                            };
                                            match execute_convoy_plan(state, &plan) {
                                                Ok(()) => {
                                                    is_dirty
                                                        .set(state.with(|state| state.is_dirty()));
                                                    selected_item.set(None);
                                                    is_open.set(false);
                                                    feedback.success(
                                                        preferences
                                                            .text("status.command_succeeded"),
                                                    );
                                                    convoy_rev.update(|revision| {
                                                        *revision = revision.wrapping_add(1)
                                                    });
                                                }
                                                Err(error) => {
                                                    tracing::warn!(%error, "apply convoy plan failed");
                                                    feedback.error(
                                                        preferences
                                                            .text("status.command_failed"),
                                                    );
                                                }
                                            }
                                        },
                                    )
                                    .disabled(move || {
                                        !preview.with(|preview| matches!(preview, Some(Ok(_))))
                                    }),
                                )
                        },
                    )),
                move || selected_item.set(None),
            )
        },
    )
}

fn add_item_plan(
    state: Stored<AppState>,
    item_id: u32,
    quantity: u16,
) -> Result<ConvoyPlanPreview, String> {
    state.with(|state| {
        let scope = ConvoyScopeData::load(state)
            .ok_or_else(|| state.t("convoy.scope.missing"))?;
        let rule = scope
            .convoy
            .topology
            .as_ref()
            .map(|topology| topology.stackability(item_id))
            .unwrap_or(Stackability::Unknown {
                reason: fefw_core::domain::convoy_topology::StackabilityUnknownReason::MissingCatalogRule,
            });
        match rule {
            Stackability::Regular => {
                ConvoyPlanPreview::add_regular(&scope.file, &scope.convoy, item_id, quantity)
            }
            Stackability::Stack { .. } => {
                ConvoyPlanPreview::add_stack(&scope.file, &scope.convoy, item_id, quantity)
            }
            Stackability::Unknown { reason } => {
                Err(PlanRejection::UnknownStackability { item_id, reason })
            }
        }
        .map_err(|rejection| rejection_text(state, &rejection))
    })
}

fn render_replace_slot_dialog(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    convoy_rev: Signal<u64>,
    is_open: Signal<bool>,
    target_slot: Signal<Option<u32>>,
    query: Signal<String>,
) -> impl IntoElement {
    let selected_item = signal(None::<u32>);
    when(
        move || is_open.get(),
        move || {
            let Some(slot_index) = target_slot.get() else {
                return view().into_element();
            };
            let (title, cancel_lbl, apply_lbl) = state.with(|s| {
                (
                    s.t("convoy.replace_picker_title"),
                    s.t("action.cancel"),
                    s.t("convoy.plan.apply"),
                )
            });
            ui_sheet(
                is_open,
                title.clone(),
                cancel_lbl.clone(),
                view()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .gap_3()
                    .child(
                        text(format!("#{}", slot_index + 1))
                            .text_sm()
                            .font_family("monospace"),
                    )
                    .child(convoy_catalog(
                        state,
                        query,
                        selected_item,
                        None,
                        "convoy-replace-option",
                        |_| {},
                    ))
                    .child(dynamic(move || {
                        let Some(new_id) = selected_item.get() else {
                            return view().into_element();
                        };
                        let plan = state.with(|s| {
                            let scope = ConvoyScopeData::load(s)
                                .ok_or_else(|| s.t("convoy.scope.missing"))?;
                            ConvoyPlanPreview::replace_regular(
                                &scope.file,
                                &scope.convoy,
                                slot_index,
                                new_id,
                            )
                            .map_err(|e| rejection_text(s, &e))
                        });
                        match plan {
                            Ok(plan) => ui_button(
                                apply_lbl.clone(),
                                ButtonVariant::Primary,
                                ButtonSize::Md,
                                move || match execute_convoy_plan(state, &plan) {
                                    Ok(()) => {
                                        is_dirty.set(state.with(|s| s.is_dirty()));
                                        selected_item.set(None);
                                        target_slot.set(None);
                                        is_open.set(false);
                                        feedback.success(
                                            state.with(|s| s.t("status.command_succeeded")),
                                        );
                                        convoy_rev.update(|r| *r = r.wrapping_add(1));
                                    }
                                    Err(error) => feedback.error(error),
                                },
                            )
                            .into_element(),
                            Err(err) => text(err)
                                .text_xs()
                                .text_color(colors::STATUS_ERROR)
                                .into_element(),
                        }
                    })),
                move || {
                    selected_item.set(None);
                    target_slot.set(None);
                },
            )
            .into_element()
        },
    )
}

fn render_clear_confirm_dialog(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    convoy_rev: Signal<u64>,
    is_open: Signal<bool>,
    clear_slot: Signal<Option<u32>>,
    selected_slot: Signal<Option<u32>>,
) -> impl IntoElement {
    confirm_dialog(
        is_open,
        move || {
            let slot_idx = clear_slot.get().unwrap_or(0);
            state.with(|s| {
                let title = s.t("convoy.clear_confirm_title");
                let mut desc = s
                    .t("convoy.clear_confirm_desc")
                    .replace("{slot}", &(slot_idx + 1).to_string());
                if let Some(scope) = ConvoyScopeData::load(s)
                    && let Some(slot) = scope.slot(slot_idx)
                    && slot.item.as_ref().is_some_and(|i| i.tag == 0x61)
                {
                    let extra_note = s.t("convoy.clear_extra_note");
                    desc = format!("{desc} {extra_note}");
                }
                ConfirmDialogProps::localized(
                    title,
                    desc,
                    DialogVariant::Warning,
                    s.t("convoy.action.clear"),
                    |key| s.t(key),
                )
            })
        },
        move || {
            let Some(slot_idx) = clear_slot.get() else {
                return;
            };
            clear_slot.set(None);
            let result = state.with(|s| {
                let scope = ConvoyScopeData::load(s).ok_or_else(|| s.t("convoy.scope.missing"))?;
                ConvoyPlanPreview::clear(&scope.file, &scope.convoy, slot_idx)
                    .map_err(|e| rejection_text(s, &e))
            });
            match result {
                Ok(plan) => match execute_convoy_plan(state, &plan) {
                    Ok(()) => {
                        is_dirty.set(state.with(|s| s.is_dirty()));
                        if selected_slot.get() == Some(slot_idx) {
                            selected_slot.set(None);
                        }
                        feedback.success(state.with(|s| s.t("status.command_succeeded")));
                        convoy_rev.update(|r| *r = r.wrapping_add(1));
                    }
                    Err(error) => {
                        tracing::warn!(%error, "clear convoy slot failed");
                        feedback.error(state.with(|s| s.t("status.command_failed")));
                    }
                },
                Err(error) => feedback.error(error),
            }
        },
        move || {
            clear_slot.set(None);
        },
    )
}

fn render_batch_materials_dialog(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    is_dirty: Signal<bool>,
    convoy_rev: Signal<u64>,
    is_open: Signal<bool>,
    qty_signal: Signal<u16>,
) -> impl IntoElement {
    when(
        move || is_open.get(),
        move || {
            let (title, desc, qty_lbl, apply_lbl, cancel_lbl) = state.with(|s| {
                (
                    s.t("convoy.batch_materials_title"),
                    s.t("convoy.batch_materials_desc"),
                    s.t("convoy.col_quantity"),
                    s.t("convoy.plan.apply"),
                    s.t("action.cancel"),
                )
            });
            let number_labels = number_input_labels(state);
            ui_sheet(
                is_open,
                title.clone(),
                cancel_lbl.clone(),
                view()
                    .flex_col()
                    .w_full()
                    .gap_3()
                    .child(text(desc).text_xs().text_color(colors::TEXT_SECONDARY))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(text(qty_lbl).text_xs().text_color(colors::TEXT_PRIMARY))
                            .child(ui_number_input(
                                NumberInputProps::new(
                                    qty_signal,
                                    1u16,
                                    999u16,
                                    1u16,
                                    number_labels,
                                    move |v| {
                                        qty_signal.set(v);
                                        true
                                    },
                                )
                                .compact(),
                            )),
                    )
                    .child(
                        view()
                            .flex_row()
                            .justify_end()
                            .gap_2()
                            .child(ui_button(
                                cancel_lbl,
                                ButtonVariant::Secondary,
                                ButtonSize::Sm,
                                move || is_open.set(false),
                            ))
                            .child(ui_button(
                                apply_lbl,
                                ButtonVariant::Primary,
                                ButtonSize::Sm,
                                move || {
                                    let target_qty = qty_signal.get().clamp(1, 999);
                                    let result = state.with(|s| {
                                        let scope = ConvoyScopeData::load(s)
                                            .ok_or_else(|| s.t("convoy.scope.missing"))?;
                                        if !scope.convoy.write_capability.allows_write() {
                                            return Err(s.t("editor.readonly.read_only"));
                                        }
                                        let mut updates = BTreeMap::new();
                                        for slot in scope.slots(ConvoyPartition::Stacks) {
                                            if let Some(item) = &slot.item
                                                && !slot.stackability.is_unknown()
                                            {
                                                updates.insert(
                                                    slot.slot.index() as usize,
                                                    (item.item_id, target_qty),
                                                );
                                            }
                                        }
                                        if updates.is_empty() {
                                            return Err(s.t("status.no_pending_changes"));
                                        }
                                        s.apply_convoy_batch_slots(scope.file_id(), updates)
                                            .map(|_| ())
                                    });
                                    is_dirty.set(state.with(|s| s.is_dirty()));
                                    match result {
                                        Ok(()) => {
                                            is_open.set(false);
                                            feedback.success(
                                                state.with(|s| s.t("status.command_succeeded")),
                                            );
                                            convoy_rev.update(|r| *r = r.wrapping_add(1));
                                        }
                                        Err(error) => {
                                            tracing::warn!(%error, "batch convoy quantities failed");
                                            feedback.error(
                                                state.with(|s| s.t("status.command_failed")),
                                            );
                                        }
                                    }
                                },
                            )),
                    ),
                || {},
            )
        },
    )
}

fn render_rules_dialog(state: Stored<AppState>, is_open: Signal<bool>) -> impl IntoElement {
    when(
        move || is_open.get(),
        move || {
            let (title, body, close_lbl) = state.with(|s| {
                (
                    s.t("convoy.rules_title"),
                    s.t("convoy.rules_desc"),
                    s.t("action.close"),
                )
            });
            ui_sheet(
                is_open,
                title.clone(),
                close_lbl.clone(),
                view()
                    .flex_col()
                    .w_full()
                    .gap_3()
                    .child(text(body).text_xs().text_color(colors::TEXT_SECONDARY))
                    .child(view().flex_row().justify_end().child(ui_button(
                        close_lbl,
                        ButtonVariant::Primary,
                        ButtonSize::Sm,
                        move || is_open.set(false),
                    ))),
                || {},
            )
        },
    )
}

fn detail_grid(
    row: &ConvoyRow,
    extras: &str,
    stack_detail: &str,
    copy: &ConvoyText,
) -> impl IntoElement {
    let fields = [
        (copy.detail_name.clone(), row.name.clone()),
        (
            copy.detail_slot.clone(),
            copy.slot_template
                .replace("{slot}", &row.display_slot().to_string())
                .replace("{index}", &row.slot_index.to_string()),
        ),
        (copy.detail_quantity.clone(), row.quantity.to_string()),
        (copy.detail_extra.clone(), extras.to_owned()),
        (
            copy.detail_home.clone(),
            home_label(row.home, row.capacity, &copy.home_template),
        ),
        (copy.detail_stackability.clone(), stack_detail.to_owned()),
    ];
    view()
        .flex_col()
        .gap_1()
        .children(fields.into_iter().map(|(label, value)| {
            view()
                .flex_col()
                .gap_1()
                .child(text(label).text_xs().text_color(colors::TEXT_MUTED))
                .child(
                    text(value)
                        .text_xs()
                        .font_family("monospace")
                        .text_color(colors::TEXT_PRIMARY),
                )
        }))
}

fn readonly_line(
    state: Stored<AppState>,
    read_only: ReadOnlyState,
    detail: Option<String>,
) -> AnyElement {
    let row = state.with(|app| EditorLabels::new(&app.i18n).readonly_row(read_only));
    if let Some(detail) = detail {
        view()
            .flex_col()
            .gap_1()
            .child(row)
            .child(text(detail).text_xs().text_color(colors::TEXT_MUTED))
            .into_element()
    } else {
        row
    }
}

fn home_label(home: Option<StackHome>, capacity: Option<u16>, template: &str) -> String {
    match (home, capacity) {
        (Some(home), Some(capacity)) => template
            .replace("{slot}", &home.slot().saturating_add(1).to_string())
            .replace("{ordinal}", &home.ordinal().to_string())
            .replace("{capacity}", &capacity.to_string()),
        (Some(home), None) => format!("#{}", home.slot().saturating_add(1)),
        (None, _) => "—".to_owned(),
    }
}

fn badge_variant(kind: fefw_assets::ItemKind) -> crate::ui::BadgeVariant {
    use fefw_assets::ItemKind;
    match kind {
        ItemKind::Sword => crate::ui::BadgeVariant::Danger,
        ItemKind::Lance => crate::ui::BadgeVariant::Info,
        ItemKind::Axe => crate::ui::BadgeVariant::Warning,
        ItemKind::Bow => crate::ui::BadgeVariant::Accent,
        ItemKind::BlackMagic | ItemKind::WhiteMagic | ItemKind::DarkMagic => {
            crate::ui::BadgeVariant::Success
        }
        _ => crate::ui::BadgeVariant::Default,
    }
}

#[derive(Clone)]
struct ConvoyText {
    detail_title: String,
    detail_scope_line: String,
    detail_name: String,
    detail_slot: String,
    slot_template: String,
    detail_quantity: String,
    detail_extra: String,
    detail_home: String,
    home_template: String,
    detail_stackability: String,
}

impl ConvoyText {
    fn load(state: &AppState) -> Self {
        Self {
            detail_title: state.t("convoy.detail.title"),
            detail_scope_line: state.t("convoy.detail.scope_line"),
            detail_name: state.t("convoy.detail.name"),
            detail_slot: state.t("convoy.detail.slot"),
            slot_template: state.t("convoy.detail.slot_template"),
            detail_quantity: state.t("convoy.detail.quantity"),
            detail_extra: state.t("convoy.detail.extra"),
            detail_home: state.t("convoy.detail.home"),
            home_template: state.t("convoy.detail.home_template"),
            detail_stackability: state.t("convoy.detail.stackability"),
        }
    }
}

fn render_detail(state: &AppState, detail: ConvoyReasonDetail) -> Option<String> {
    let mut text = state.t(detail.key).to_string();
    if text == detail.key {
        return None;
    }
    for (name, value) in detail.placeholders {
        if name == "record" || name == "scope" {
            continue;
        }
        // A nested reason is carried as a locale key so the most specific sentence the catalog
        // supports is shown in the active language instead of a raw key.
        let resolved = match state.i18n.t_with_default(&value, &value).to_string() {
            translated if translated == value => value,
            translated => translated,
        };
        text = text.replace(&format!("{{{name}}}"), &resolved);
    }
    Some(text)
}

fn layout_detail_text(state: &AppState, detail: ConvoyLayoutDetail) -> Option<String> {
    render_detail(
        state,
        ConvoyReasonDetail {
            key: detail.key(),
            placeholders: detail.placeholders(),
        },
    )
}

fn item_display_name(state: &AppState, item_id: u32) -> String {
    let name = state.item_name(item_id);
    name.strip_prefix("IID_").unwrap_or(&name).to_string()
}

/// Resolves a convoy slot item name for a stored draft row.
pub(crate) fn convoy_slot_title(state: &AppState, slot_idx: usize) -> Option<String> {
    let save = state.active_save()?;
    let convoy = save.convoy().ok().flatten()?;
    let slot = convoy.slots.get(slot_idx).filter(|slot| !slot.is_empty())?;
    let item = slot.item.as_ref()?;
    Some(item_display_name(state, item.id))
}
