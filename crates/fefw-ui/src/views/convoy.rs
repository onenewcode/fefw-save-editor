//! Convoy storage view over the typed scope/topology read model.
//!
//! The single main Transporter scope is presented as two physical partitions of
//! one warehouse: regular one-per-slot instances (`0..=998`) and fixed-home
//! stacks (`999..=1328`). Slots keep their `SlotKey` through search, sorting and
//! paging. This W1 view is read-only: the catalog bridge is not yet wired into
//! the composition root, and no legacy clear/repair/Max-All writer is retained.

use std::rc::Rc;

use nsh_core::prelude::*;

use fefw_core::domain::convoy_topology::{StackHome, Stackability};

use crate::app::EditorTextContext;
use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, DataTableLabels, DataTableProps, EvidenceReason, NumberInputProps,
    ReadOnlyState, TableColumnDef, UnknownReason, card_panel, category_filter_bar,
    search_input_box_with_change, ui_badge, ui_button, ui_data_table, ui_number_input,
    ui_readonly_state_with_localizer, ui_selectable_row,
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
    ConvoyLayoutDetail, ConvoyPartition, ConvoyReasonDetail, ConvoyScopeData, ConvoyViewProps,
    ConvoyViewStateKey, ConvoyViewStatePort, capability_reason_detail, display_topology,
    missing_scope_detail, regular_quantity_anomaly_detail, stackability_detail,
    stackability_unknown_detail,
};

#[derive(Clone, PartialEq, Eq)]
enum PlanPreviewState {
    Ready {
        affected: Vec<u32>,
        single_intent: bool,
    },
    Rejected(String),
}

/// Compatibility entry point used until WP00 injects root per-file state.
///
/// The partition and selected slot come from a feature-local temporary store.
/// This is explicitly a handoff path, not the per-file state owner.
#[allow(clippy::too_many_arguments)]
pub fn convoy_pane(
    state: Stored<AppState>,
    _status_text: Signal<Option<(String, bool)>>,
    _is_dirty: Signal<bool>,
    _drafts_revision: Signal<u64>,
    compact: bool,
    search_query: Signal<String>,
    active_cat: Signal<usize>,
    current_page: Signal<usize>,
    page_size: Signal<usize>,
    sort_mode: Signal<usize>,
) -> impl IntoElement {
    let props = state.with(|s| ConvoyViewProps::temporary(s));
    convoy_pane_impl(
        state,
        _status_text,
        _is_dirty,
        _drafts_revision,
        compact,
        search_query,
        active_cat,
        current_page,
        page_size,
        sort_mode,
        props,
    )
}

/// Root-wired entry point for WP00.
///
/// WP00 owns the per-file state and supplies it as [`ConvoyViewProps`]. The
/// view only reads and writes through the injected port.
#[allow(clippy::too_many_arguments)]
pub fn convoy_pane_with_state(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    compact: bool,
    search_query: Signal<String>,
    active_cat: Signal<usize>,
    current_page: Signal<usize>,
    page_size: Signal<usize>,
    sort_mode: Signal<usize>,
    props: ConvoyViewProps,
) -> impl IntoElement {
    convoy_pane_impl(
        state,
        status_text,
        is_dirty,
        drafts_revision,
        compact,
        search_query,
        active_cat,
        current_page,
        page_size,
        sort_mode,
        Some(props),
    )
}

#[allow(clippy::too_many_arguments)]
fn convoy_pane_impl(
    state: Stored<AppState>,
    _status_text: Signal<Option<(String, bool)>>,
    _is_dirty: Signal<bool>,
    _drafts_revision: Signal<u64>,
    compact: bool,
    search_query: Signal<String>,
    active_cat: Signal<usize>,
    current_page: Signal<usize>,
    page_size: Signal<usize>,
    sort_mode: Signal<usize>,
    props: Option<ConvoyViewProps>,
) -> impl IntoElement {
    let Some(scope) = state.with(|s| ConvoyScopeData::load(s)) else {
        return view().flex_col().gap(px(12.0)).child(card_panel(
            state.with(|s| s.t("convoy.title")),
            Some(state.with(|s| s.t("convoy.desc"))),
            view().child(readonly_line(
                state,
                ReadOnlyState::Unknown {
                    reason: UnknownReason::MissingMetadata {
                        subject: "Convoy".to_owned(),
                    },
                },
                state.with(|s| render_detail(s, missing_scope_detail())),
            )),
        ));
    };

    let initial_partition = props
        .as_ref()
        .map_or(ConvoyPartition::Regular, ConvoyViewProps::partition);
    let initial_selected_slot = props.as_ref().and_then(ConvoyViewProps::selected_slot);
    let partition = signal(initial_partition);
    let selected_slot = signal(initial_selected_slot);
    let plan_preview = signal(None::<PlanPreviewState>);
    let copies = signal(1u16);
    let stack_amount = signal(1u16);

    let copy = state.with(|s| ConvoyText::load(s));
    let scope_note = state.with(|s| s.t("convoy.scope.one_transporter").to_string());
    let readiness_state = scope.read_only_state();
    let readiness = readonly_line(
        state,
        readiness_state,
        state.with(|s| layout_detail_text(s, scope.layout_detail())),
    );

    let partition_summary = Rc::new(scope.clone());
    let mut partition_bar = view().flex_row().w_full().gap(px(8.0));
    for candidate in ConvoyPartition::ALL {
        let label = match candidate {
            ConvoyPartition::Regular => copy.partition_regular.clone(),
            ConvoyPartition::Stacks => copy.partition_stacks.clone(),
        };
        let range = match candidate {
            ConvoyPartition::Regular => "0..=998 · one copy per slot",
            ConvoyPartition::Stacks => "999..=1328 · fixed home stacks",
        };
        let is_selected = move || partition.get() == candidate;
        let partition_props = props.clone();
        let summary_for_card = Rc::clone(&partition_summary);
        let capacity_text = move || {
            let capacity = summary_for_card.capacity(candidate);
            match candidate {
                ConvoyPartition::Regular => format!(
                    "{} / {} occupied · {} free",
                    capacity.occupied,
                    capacity.total,
                    capacity.free()
                ),
                ConvoyPartition::Stacks => format!(
                    "{} / {} held · fixed homes",
                    capacity.occupied, capacity.total
                ),
            }
        };
        partition_bar = partition_bar.child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_col()
                .gap(px(2.0))
                .p(px(10.0))
                .rounded_lg()
                .border(px(1.0))
                .border_color(move || {
                    if is_selected() {
                        colors::BORDER_FOCUS
                    } else {
                        colors::BORDER_DEFAULT
                    }
                })
                .bg(move || {
                    if is_selected() {
                        colors::BG_CARD_SUBTLE
                    } else {
                        colors::BG_CARD
                    }
                })
                .role(AccessibilityRole::Radio)
                .accessibility_state(move || AccessibilityState {
                    selected: is_selected(),
                    ..AccessibilityState::default()
                })
                .label(label.clone())
                .on_press(move |_: &()| {
                    partition.set(candidate);
                    current_page.set(0);
                    if let Some(props) = &partition_props {
                        props.set_partition(candidate);
                    }
                })
                .child(
                    text(label)
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_PRIMARY),
                )
                .child(text(range).text_xs().text_color(colors::TEXT_MUTED))
                .child(
                    text(capacity_text)
                        .text_xs()
                        .text_color(colors::TEXT_SECONDARY),
                ),
        );
    }

    let summary_scope = scope.clone();
    let summary = text(move || {
        let partition = partition.get();
        let capacity = summary_scope.capacity(partition);
        match partition {
            ConvoyPartition::Regular => format!(
                "{} / {} · {} free",
                capacity.occupied,
                capacity.total,
                capacity.free(),
            ),
            ConvoyPartition::Stacks => format!(
                "{} / {} held · fixed homes",
                capacity.occupied, capacity.total,
            ),
        }
    })
    .text_xs()
    .font_weight(FontWeight::MEDIUM)
    .text_color(colors::TEXT_MUTED);

    let category_labels = state.with(|s| {
        [
            s.t("convoy.cat_all"),
            s.t("convoy.cat_swords"),
            s.t("convoy.cat_lances"),
            s.t("convoy.cat_axes"),
            s.t("convoy.cat_bows"),
            s.t("convoy.cat_magic"),
            s.t("convoy.cat_consumables"),
            localized(s, "convoy.cat_other", "Other"),
        ]
    });
    let sort_labels = state.with(|s| {
        vec![
            s.t("convoy.sort_slot"),
            s.t("convoy.sort_name"),
            localized(s, "convoy.sort_category", "Category"),
            localized(s, "convoy.sort_quantity", "Quantity"),
        ]
    });
    let category_bar = category_filter_bar(&category_labels, active_cat, Some(current_page));
    let sort_bar = category_filter_bar(&sort_labels, sort_mode, Some(current_page));
    let add_button = ui_button(
        copy.add_item.clone(),
        ButtonVariant::Secondary,
        ButtonSize::Sm,
        || {},
    )
    .disabled(true)
    .accessibility_label(copy.add_item_reason.clone());

    let top_panel = card_panel(
        copy.title.clone(),
        Some(copy.desc.clone()),
        view()
            .flex_col()
            .gap(px(10.0))
            .child(readiness)
            .child(partition_bar)
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(summary)
                    .child(text(scope_note).text_xs().text_color(colors::TEXT_MUTED)),
            )
            .child(
                view()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(if compact { 180.0 } else { 260.0 }))
                            .child(search_input_box_with_change(
                                copy.search_placeholder.clone(),
                                search_query,
                                move |_| current_page.set(0),
                            )),
                    )
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(if compact { 220.0 } else { 320.0 }))
                            .child(category_bar),
                    )
                    .child(
                        view()
                            .flex_none()
                            .min_w(px(if compact { 180.0 } else { 240.0 }))
                            .child(sort_bar),
                    )
                    .child(view().flex_none().child(add_button)),
            )
            .child(
                text(
                    "Plan preview only. Applying convoy changes is disabled until the typed \
                     ConvoyPlan command and version evidence are connected.",
                )
                .text_xs()
                .text_color(colors::TEXT_MUTED),
            ),
    );

    let all_rows = Rc::new(state.with(|s| {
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
    }));

    let (slot_width, name_width, category_width, qty_width, home_width, action_width) = if compact {
        (62.0, 150.0, 80.0, 68.0, 74.0, 180.0)
    } else {
        (78.0, 220.0, 100.0, 80.0, 92.0, 210.0)
    };
    let columns = vec![
        TableColumnDef::fixed(copy.col_slot.clone(), slot_width),
        TableColumnDef::fixed(copy.col_name.clone(), name_width),
        TableColumnDef::fixed(copy.col_category.clone(), category_width),
        TableColumnDef::fixed(copy.col_qty.clone(), qty_width),
        TableColumnDef::fixed(copy.col_home.clone(), home_width),
        TableColumnDef::flex(copy.col_status.clone()),
        TableColumnDef::fixed("Actions".to_owned(), action_width),
    ];

    let table_rows = Rc::clone(&all_rows);
    let table_copy = copy.clone();
    let table_props = props.clone();
    let table = dynamic(move || {
        let partition = partition.get();
        let category = ConvoyCategory::from_index(active_cat.get());
        let query = search_query.get();
        let order = ConvoyOrder::from_index(sort_mode.get());
        let rows: Vec<ConvoyRow> = table_rows
            .iter()
            .filter(|row| row.partition == partition)
            .cloned()
            .collect();
        let mut rows = filter_rows(&rows, &query, category);
        sort_rows(&mut rows, order);
        let labels = DataTableLabels {
            empty_message: table_copy.empty_filter.clone(),
            summary_template: table_copy.summary_template.clone(),
            rows: table_copy.rows.clone(),
            page_template: table_copy.page_template.clone(),
            first: table_copy.first.clone(),
            previous: table_copy.previous.clone(),
            next: table_copy.next.clone(),
            last: table_copy.last.clone(),
        };
        let row_copy = table_copy.clone();
        let row_props = table_props.clone();
        ui_data_table(DataTableProps {
            columns: columns.clone(),
            items: rows,
            current_page,
            page_size,
            labels,
            row_key: Box::new(|row: &ConvoyRow| row.identity()),
            render_row: Box::new(move |row: &ConvoyRow, _row_idx: usize| {
                let slot_index = row.slot_index;
                let is_selected = move || selected_slot.get() == Some(slot_index);
                let label = format!(
                    "#{} · {} · {} · 0x{:08X}{}",
                    row.display_slot(),
                    row.name,
                    row.kind_label,
                    row.item_id,
                    if row.quantity_anomaly {
                        " · quantity anomaly"
                    } else {
                        ""
                    },
                );
                let press_props = row_props.clone();
                let on_press = move || {
                    selected_slot.set(Some(slot_index));
                    if let Some(props) = &press_props {
                        props.set_selected_slot(Some(slot_index));
                    }
                };
                let qty_text = match row.home {
                    Some(_) => format!(
                        "{} / {}",
                        row.quantity,
                        row.capacity.unwrap_or(row.quantity)
                    ),
                    None => format!("×{}", row.quantity),
                };
                view().child(ui_selectable_row(
                    is_selected,
                    label.into(),
                    on_press,
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            view().w(px(slot_width)).child(
                                text(format!("#{:03}", row.display_slot()))
                                    .text_xs()
                                    .font_family("monospace")
                                    .text_color(colors::TEXT_MUTED),
                            ),
                        )
                        .child(
                            view().w(px(name_width)).child(
                                text(row.name.clone())
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(colors::TEXT_PRIMARY),
                            ),
                        )
                        .child(
                            view()
                                .w(px(category_width))
                                .child(ui_badge(row.kind_label.clone(), badge_variant(row.kind))),
                        )
                        .child(
                            view().w(px(qty_width)).child(
                                text(qty_text)
                                    .text_xs()
                                    .font_family("monospace")
                                    .text_color(colors::TEXT_PRIMARY),
                            ),
                        )
                        .child(
                            view().w(px(home_width)).child(
                                text(home_label(row.home, row.capacity))
                                    .text_xs()
                                    .font_family("monospace")
                                    .text_color(colors::TEXT_MUTED),
                            ),
                        )
                        .child(
                            view().flex_1().child(
                                text(if row.quantity_anomaly {
                                    row_copy.quantity_anomaly.clone()
                                } else {
                                    stackability_label(&row.stackability, &row_copy)
                                })
                                .text_xs()
                                .text_color(
                                    if row.quantity_anomaly {
                                        colors::STATUS_WARNING
                                    } else {
                                        colors::TEXT_MUTED
                                    },
                                ),
                            ),
                        )
                        .child({
                            let press_props = row_props.clone();
                            let replace_label = if partition == ConvoyPartition::Stacks {
                                row_copy.adjust_action.clone()
                            } else {
                                row_copy.replace_action.clone()
                            };
                            view()
                                .w(px(action_width))
                                .flex_row()
                                .items_center()
                                .gap(px(4.0))
                                .child(ui_button(
                                    row_copy.details_action.clone(),
                                    ButtonVariant::Ghost,
                                    ButtonSize::Sm,
                                    move || {
                                        selected_slot.set(Some(slot_index));
                                        if let Some(props) = &press_props {
                                            props.set_selected_slot(Some(slot_index));
                                        }
                                    },
                                ))
                                .child(
                                    ui_button(
                                        replace_label,
                                        ButtonVariant::Ghost,
                                        ButtonSize::Sm,
                                        || {},
                                    )
                                    .disabled(true)
                                    .accessibility_label(
                                        "Gated write capability: inventory plan required",
                                    ),
                                )
                                .child(
                                    ui_button(
                                        row_copy.clear_action.clone(),
                                        ButtonVariant::Ghost,
                                        ButtonSize::Sm,
                                        || {},
                                    )
                                    .disabled(true)
                                    .accessibility_label(
                                        "Gated write capability: inventory plan required",
                                    ),
                                )
                        }),
                ))
            }),
        })
        .into_element()
    });

    let detail_rows = Rc::clone(&all_rows);
    let detail_copy = copy.clone();
    let details = dynamic(move || {
        let partition = partition.get();
        let selected = selected_slot
            .get()
            .and_then(|index| row_for_slot(&detail_rows, index))
            .filter(|row| row.partition == partition);
        let Some(row) = selected else {
            return view()
                .p(px(10.0))
                .child(
                    text(detail_copy.no_selection.clone())
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                )
                .into_element();
        };
        let row = row.clone();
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
            ReadOnlyState::EvidenceRequired {
                reason: EvidenceReason::Scope {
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
        let readonly = readonly_line(state, capability, state.with(|s| render_detail(s, reason)));
        let plan_panel = plan_panel(
            state,
            &scope,
            &row,
            plan_preview,
            copies,
            stack_amount,
            detail_copy.clone(),
        );
        card_panel(
            detail_copy.detail_title.clone(),
            Some(format!(
                "{} · 0-based slot {} · snapshot r{}",
                row.slot.scope().canonical(),
                row.slot_index,
                scope.file.document_revision.0,
            )),
            view()
                .flex_col()
                .gap(px(8.0))
                .child(readonly)
                .child(detail_grid(&row, &extras, &stack_detail, &detail_copy))
                .child(plan_panel),
        )
        .into_element()
    });

    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(12.0))
        .child(top_panel)
        .child(view().flex_1().min_h(px(0.0)).child(table))
        .child(details)
}

fn plan_panel(
    state: Stored<AppState>,
    scope: &ConvoyScopeData,
    row: &ConvoyRow,
    plan_preview: Signal<Option<PlanPreviewState>>,
    copies: Signal<u16>,
    stack_amount: Signal<u16>,
    copy: ConvoyText,
) -> impl IntoElement {
    let file = scope.file.clone();
    let convoy = scope.convoy.clone();
    let item_id = row.item_id;
    let partition = row.partition;
    let capacity = scope.capacity(partition);
    let max_regular: u16 = capacity
        .free()
        .saturating_add(1)
        .clamp(1, u32::from(u16::MAX))
        .try_into()
        .unwrap_or(u16::MAX);
    let max_stack = row.capacity.unwrap_or(999).max(1);
    let number_labels = number_input_labels(state);

    let preview = {
        let file = file.clone();
        let convoy = convoy.clone();
        move || {
            let result = match partition {
                ConvoyPartition::Regular => {
                    ConvoyPlanPreview::add_regular(&file, &convoy, item_id, copies.get())
                }
                ConvoyPartition::Stacks => {
                    ConvoyPlanPreview::add_stack(&file, &convoy, item_id, stack_amount.get())
                }
            };
            plan_preview.set(Some(match result {
                Ok(plan) => PlanPreviewState::Ready {
                    affected: plan.affected_indexes(),
                    single_intent: plan.is_single_intent(),
                },
                Err(rejection) => PlanPreviewState::Rejected(rejection.to_string()),
            }));
        }
    };

    let input = match partition {
        ConvoyPartition::Regular => {
            let preview = preview.clone();
            ui_number_input(
                NumberInputProps::new(
                    copies,
                    1u16,
                    max_regular.max(1),
                    1u16,
                    number_labels,
                    move |_| {
                        preview();
                        true
                    },
                )
                .accessibility_label(copy.copies_label.clone())
                .compact(),
            )
            .into_element()
        }
        ConvoyPartition::Stacks => {
            let preview = preview.clone();
            ui_number_input(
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
                .accessibility_label(copy.amount_label.clone())
                .compact(),
            )
            .into_element()
        }
    };

    let input_label = match partition {
        ConvoyPartition::Regular => copy.copies_label.clone(),
        ConvoyPartition::Stacks => copy.amount_label.clone(),
    };
    let rule_text = match partition {
        ConvoyPartition::Regular => format!(
            "{} free · at most {} copies in one request",
            capacity.free(),
            max_regular.saturating_sub(1),
        ),
        ConvoyPartition::Stacks => format!(
            "Home {} · stack capacity {}",
            home_label(row.home, row.capacity),
            row.capacity.unwrap_or(999),
        ),
    };
    let preview_button = ui_button(
        copy.preview.clone(),
        ButtonVariant::Secondary,
        ButtonSize::Sm,
        preview,
    );
    let apply_button = ui_button(
        copy.apply.clone(),
        ButtonVariant::Primary,
        ButtonSize::Sm,
        || {},
    )
    .disabled(true);

    let status_copy = copy.clone();
    let status = dynamic(move || match plan_preview.get() {
        None => text(status_copy.plan_idle.clone())
            .text_xs()
            .text_color(colors::TEXT_MUTED)
            .into_element(),
        Some(PlanPreviewState::Ready {
            affected,
            single_intent,
        }) => view()
            .flex_col()
            .gap(px(2.0))
            .child(
                text(format!(
                    "{} {}",
                    status_copy.plan_ready.clone(),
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
                    status_copy.single_intent_note.clone()
                } else {
                    status_copy.batch_request_note.clone()
                })
                .text_xs()
                .text_color(colors::TEXT_MUTED),
            )
            .into_element(),
        Some(PlanPreviewState::Rejected(reason)) => view()
            .flex_col()
            .gap(px(2.0))
            .child(
                text(format!("{} {reason}", status_copy.plan_rejected.clone()))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::STATUS_ERROR),
            )
            .child(
                text(status_copy.rejection_note.clone())
                    .text_xs()
                    .text_color(colors::TEXT_MUTED),
            )
            .into_element(),
    });

    view()
        .flex_col()
        .gap(px(6.0))
        .p(px(8.0))
        .rounded_md()
        .bg(colors::BG_CARD_SUBTLE)
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(
                    text(copy.plan_title.clone())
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
        .child(
            text(copy.execution_note.clone())
                .text_xs()
                .text_color(colors::TEXT_MUTED),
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
        (copy.detail_iid.clone(), row.hex_id()),
        (
            copy.detail_slot.clone(),
            format!("{} (0-based {})", row.display_slot(), row.slot_index),
        ),
        (copy.detail_quantity.clone(), row.quantity.to_string()),
        (copy.detail_tag.clone(), format!("0x{:02X}", row.tag)),
        (copy.detail_extra.clone(), extras.to_owned()),
        (copy.detail_home.clone(), home_label(row.home, row.capacity)),
        (copy.detail_stackability.clone(), stack_detail.to_owned()),
    ];
    view()
        .flex_col()
        .gap(px(3.0))
        .children(fields.into_iter().map(|(label, value)| {
            view()
                .flex_row()
                .justify_between()
                .gap(px(12.0))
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
) -> impl IntoElement {
    let labels = state.with(|s| EditorTextContext::new(&s.i18n).readonly_state_labels(&read_only));
    let localizer = state.with(|s| EditorTextContext::new(&s.i18n).readonly_state_localizer());
    let mut row = view()
        .flex_col()
        .gap(px(2.0))
        .child(ui_readonly_state_with_localizer(
            read_only,
            labels,
            Some(localizer),
        ));
    if let Some(detail) = detail {
        row = row.child(text(detail).text_xs().text_color(colors::TEXT_MUTED));
    }
    row
}

fn home_label(home: Option<StackHome>, capacity: Option<u16>) -> String {
    match (home, capacity) {
        (Some(home), Some(capacity)) => format!(
            "#{} (ordinal {}, cap {capacity})",
            home.slot().saturating_add(1),
            home.ordinal()
        ),
        (Some(home), None) => format!("#{}", home.slot().saturating_add(1)),
        (None, _) => "—".to_owned(),
    }
}

fn stackability_label(stackability: &Stackability, copy: &ConvoyText) -> String {
    match stackability {
        Stackability::Regular => copy.regular_rule.clone(),
        Stackability::Stack { .. } => copy.stack_rule.clone(),
        Stackability::Unknown { .. } => copy.unknown_rule.clone(),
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
    title: String,
    desc: String,
    search_placeholder: String,
    col_slot: String,
    col_name: String,
    col_category: String,
    col_qty: String,
    col_home: String,
    col_status: String,
    details_action: String,
    replace_action: String,
    adjust_action: String,
    clear_action: String,
    empty_filter: String,
    summary_template: String,
    rows: String,
    page_template: String,
    first: String,
    previous: String,
    next: String,
    last: String,
    partition_regular: String,
    partition_stacks: String,
    no_selection: String,
    detail_title: String,
    detail_name: String,
    detail_iid: String,
    detail_slot: String,
    detail_quantity: String,
    detail_tag: String,
    detail_extra: String,
    detail_home: String,
    detail_stackability: String,
    regular_rule: String,
    stack_rule: String,
    unknown_rule: String,
    quantity_anomaly: String,
    plan_title: String,
    add_item: String,
    add_item_reason: String,
    copies_label: String,
    amount_label: String,
    preview: String,
    apply: String,
    plan_idle: String,
    plan_ready: String,
    plan_rejected: String,
    rejection_note: String,
    single_intent_note: String,
    batch_request_note: String,
    execution_note: String,
}

impl ConvoyText {
    fn load(state: &AppState) -> Self {
        Self {
            title: state.t("convoy.title"),
            desc: state.t("convoy.desc"),
            search_placeholder: state.t("convoy.search_placeholder"),
            col_slot: state.t("convoy.col_slot"),
            col_name: state.t("convoy.col_name"),
            col_category: state.t("convoy.col_category"),
            col_qty: localized(state, "convoy.col_quantity", "Qty / Copies"),
            col_home: localized(state, "convoy.col_home", "Home"),
            col_status: localized(state, "convoy.col_status", "Rule"),
            details_action: localized(state, "convoy.action.details", "Details"),
            replace_action: localized(state, "convoy.action.replace", "Replace"),
            adjust_action: localized(state, "convoy.action.adjust", "Adjust"),
            clear_action: localized(state, "convoy.action.clear", "Clear"),
            empty_filter: state.t("convoy.empty_filter"),
            summary_template: state.t("table.summary"),
            rows: state.t("table.rows"),
            page_template: state.t("table.page"),
            first: state.t("table.first"),
            previous: state.t("table.previous"),
            next: state.t("table.next"),
            last: state.t("table.last"),
            partition_regular: localized(state, "convoy.partition.regular", "Equipment & Items"),
            partition_stacks: localized(state, "convoy.partition.stacks", "Materials & Supplies"),
            no_selection: localized(
                state,
                "convoy.detail.no_selection",
                "Select a row to inspect its raw identity and plan preview.",
            ),
            detail_title: localized(state, "convoy.detail.title", "Slot details"),
            detail_name: localized(state, "convoy.detail.name", "Name"),
            detail_iid: localized(state, "convoy.detail.iid", "Raw IID"),
            detail_slot: localized(state, "convoy.detail.slot", "Slot"),
            detail_quantity: localized(state, "convoy.detail.quantity", "Quantity"),
            detail_tag: localized(state, "convoy.detail.tag", "Tag"),
            detail_extra: localized(state, "convoy.detail.extra", "Extra bytes"),
            detail_home: localized(state, "convoy.detail.home", "Fixed home"),
            detail_stackability: localized(state, "convoy.detail.stackability", "Stack rule"),
            regular_rule: localized(state, "convoy.rule.regular", "Regular instance"),
            stack_rule: localized(state, "convoy.rule.stack", "Fixed stack"),
            unknown_rule: localized(state, "convoy.rule.unknown", "Rule unknown"),
            quantity_anomaly: localized(state, "convoy.rule.quantity_anomaly", "Quantity anomaly"),
            plan_title: localized(state, "convoy.plan.title", "Plan preview"),
            add_item: localized(state, "convoy.add_item", "Add item"),
            add_item_reason: localized(
                state,
                "convoy.add_item.reason",
                "Add item is disabled until the complete catalog picker is wired; raw IID entry is not offered.",
            ),
            copies_label: localized(state, "convoy.plan.copies", "Copies to add"),
            amount_label: localized(state, "convoy.plan.amount", "Amount to add"),
            preview: localized(state, "convoy.plan.preview", "Preview"),
            apply: localized(state, "convoy.plan.apply", "Apply"),
            plan_idle: localized(state, "convoy.plan.idle", "No preview generated yet."),
            plan_ready: localized(state, "convoy.plan.ready", "Ready for"),
            plan_rejected: localized(state, "convoy.plan.rejected", "Rejected:"),
            rejection_note: localized(
                state,
                "convoy.plan.rejection_note",
                "The complete request was rejected; no slot was changed.",
            ),
            single_intent_note: localized(
                state,
                "convoy.plan.single_intent",
                "One typed target exists, but execution remains disabled.",
            ),
            batch_request_note: localized(
                state,
                "convoy.plan.batch_request",
                "An atomic batch ConvoyPlan target is required from WP02.",
            ),
            execution_note: localized(
                state,
                "convoy.plan.execution_disabled",
                "Apply is disabled: no verified convoy writer or atomic ConvoyPlan command is connected.",
            ),
        }
    }
}

fn localized(state: &AppState, key: &str, default: &str) -> String {
    state.i18n.t_with_default(key, default).to_string()
}

fn render_detail(state: &AppState, detail: ConvoyReasonDetail) -> Option<String> {
    let mut text = state.t(detail.key).to_string();
    if text == detail.key {
        return None;
    }
    for (name, value) in detail.placeholders {
        text = text.replace(&format!("{{{name}}}"), &value);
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
    let save = state.save_file.as_ref()?;
    let convoy = save.convoy().ok().flatten()?;
    let slot = convoy.slots.get(slot_idx).filter(|slot| !slot.is_empty())?;
    let item = slot.item.as_ref()?;
    Some(item_display_name(state, item.id))
}
