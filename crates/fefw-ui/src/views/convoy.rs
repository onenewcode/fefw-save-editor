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

use crate::app::EditorTextContext;
use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, ConfirmDialogProps, DataTableLabels, DataTableProps, DialogVariant,
    NumberInputProps, ReadOnlyState, TableColumnDef, UnknownReason, card_panel,
    category_filter_bar, confirm_dialog, form_dialog, search_input_box_auto_focus_fluid,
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
    ConvoyViewStateKey, ConvoyViewStatePort, capability_reason_detail, missing_scope_detail,
    regular_quantity_anomaly_detail, stackability_detail, stackability_unknown_detail,
};

#[derive(Clone, PartialEq)]
enum PlanPreviewState {
    Ready {
        plan: Box<ConvoyPlanPreview>,
        affected: Vec<u32>,
        single_intent: bool,
    },
    Rejected(String),
}

/// Root-wired entry point.
///
/// The app root owns the per-file state and supplies it as [`ConvoyViewProps`]. The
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
        props,
    )
}

#[allow(clippy::too_many_arguments)]
fn convoy_pane_impl(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    _drafts_revision: Signal<u64>,
    compact: bool,
    search_query: Signal<String>,
    active_cat: Signal<usize>,
    current_page: Signal<usize>,
    page_size: Signal<usize>,
    sort_mode: Signal<usize>,
    props: ConvoyViewProps,
) -> impl IntoElement {
    let initial_partition = props.partition();
    let initial_selected_slot = props.selected_slot();
    let partition = signal(initial_partition);
    let selected_slot = signal(initial_selected_slot);
    let plan_preview = signal(None::<PlanPreviewState>);
    let copies = signal(1u16);
    let stack_amount = signal(1u16);
    let convoy_rev = signal(0u64);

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
        .gap(px(12.0))
        .child(dynamic(move || {
            let _ = convoy_rev.get();
            let Some(scope) = state.with(|s| ConvoyScopeData::load(s)) else {
                return view()
                    .flex_col()
                    .gap(px(12.0))
                    .child(card_panel(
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
                    ))
                    .into_element();
            };

            let copy = state.with(|s| ConvoyText::load(s));
            let scope_note = state.with(|s| s.t("convoy.scope.one_transporter").to_string());
            let readiness_state = scope.read_only_state();
            let scope_writable = scope.convoy.write_capability.allows_write();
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
                    ConvoyPartition::Regular => copy.partition_regular_range.clone(),
                    ConvoyPartition::Stacks => copy.partition_stacks_range.clone(),
                };
                let is_selected = move || partition.get() == candidate;
                let partition_props = props.clone();
                let summary_for_card = Rc::clone(&partition_summary);
                let capacity_copies = copy.clone();
                let capacity_text = move || {
                    let capacity = summary_for_card.capacity(candidate);
                    match candidate {
                        ConvoyPartition::Regular => capacity_copies
                            .capacity_regular
                            .replace("{occupied}", &capacity.occupied.to_string())
                            .replace("{total}", &capacity.total.to_string())
                            .replace("{free}", &capacity.free().to_string()),
                        ConvoyPartition::Stacks => capacity_copies
                            .capacity_stacks
                            .replace("{occupied}", &capacity.occupied.to_string())
                            .replace("{total}", &capacity.total.to_string()),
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
                            plan_preview.set(None);
                            partition_props.set_partition(candidate);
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
            let summary_copies = copy.clone();
            let summary = text(move || {
                let partition = partition.get();
                let capacity = summary_scope.capacity(partition);
                match partition {
                    ConvoyPartition::Regular => summary_copies
                        .summary_regular
                        .replace("{occupied}", &capacity.occupied.to_string())
                        .replace("{total}", &capacity.total.to_string())
                        .replace("{free}", &capacity.free().to_string()),
                    ConvoyPartition::Stacks => summary_copies
                        .summary_stacks
                        .replace("{occupied}", &capacity.occupied.to_string())
                        .replace("{total}", &capacity.total.to_string()),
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
            let category_bar =
                category_filter_bar(&category_labels, active_cat, Some(current_page));
            let sort_bar = category_filter_bar(&sort_labels, sort_mode, Some(current_page));
            let add_button = ui_button(
                copy.add_item.clone(),
                ButtonVariant::Primary,
                ButtonSize::Sm,
                move || {
                    add_picker_query.set(String::new());
                    add_picker_open.set(true);
                },
            )
            .disabled(!scope_writable);

            let stacks_capacity = scope.capacity(ConvoyPartition::Stacks);
            let batch_materials_button =
                when(move || partition.get() == ConvoyPartition::Stacks, {
                    let label = copy.batch_materials_action.clone();
                    move || {
                        ui_button(
                            label.clone(),
                            ButtonVariant::Secondary,
                            ButtonSize::Sm,
                            move || {
                                batch_materials_open.set(true);
                            },
                        )
                        .disabled(!scope_writable || stacks_capacity.occupied == 0)
                    }
                });
            let rules_button = ui_button(
                copy.rules_action.clone(),
                ButtonVariant::Ghost,
                ButtonSize::Sm,
                move || rules_open.set(true),
            );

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
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        text(scope_note).text_xs().text_color(colors::TEXT_MUTED),
                                    )
                                    .child(rules_button),
                            ),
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
                            .child(batch_materials_button)
                            .child(view().flex_none().child(add_button)),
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

            let (slot_width, name_width, category_width, qty_width, home_width, action_width) =
                if compact {
                    // The action column wraps its buttons onto extra lines instead of widening
                    // the table past the 800x600 minimum window.
                    (40.0, 92.0, 52.0, 44.0, 44.0, 124.0)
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
                TableColumnDef::fixed(copy.col_actions.clone(), action_width),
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
                            plan_preview.set(None);
                            press_props.set_selected_slot(Some(slot_index));
                        };
                        let qty_text = match row.home {
                            Some(_) => format!(
                                "{} / {}",
                                row.quantity,
                                row.capacity.unwrap_or(row.quantity)
                            ),
                            None => format!("×{}", row.quantity),
                        };
                        let has_extra = row.tag == 0x61;
                        let clear_allowed = scope_writable
                            && !row.quantity_anomaly
                            && !row.stackability.is_unknown();
                        let replace_allowed = scope_writable
                            && !row.quantity_anomaly
                            && !row.stackability.is_unknown()
                            && !(partition == ConvoyPartition::Regular && has_extra);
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
                                    view().w(px(name_width)).min_w(px(0.0)).child(
                                        text(row.name.clone())
                                            .truncate()
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(colors::TEXT_PRIMARY),
                                    ),
                                )
                                .child(view().w(px(category_width)).child(ui_badge(
                                    row.kind_label.clone(),
                                    badge_variant(row.kind),
                                )))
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
                                    view().flex_1().min_w(px(0.0)).child(
                                        text(if row.quantity_anomaly {
                                            row_copy
                                                .quantity_anomaly
                                                .replace("{quantity}", &row.quantity.to_string())
                                        } else {
                                            stackability_label(&row.stackability, &row_copy)
                                        })
                                        .text_xs()
                                        .truncate()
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
                                    let adjust_props = row_props.clone();
                                    let replace_label = if partition == ConvoyPartition::Stacks {
                                        row_copy.adjust_action.clone()
                                    } else {
                                        row_copy.replace_action.clone()
                                    };
                                    let current_row_qty = row.quantity;
                                    view()
                                        .w(px(action_width))
                                        .flex_row()
                                        .flex_wrap()
                                        .items_center()
                                        .gap(px(4.0))
                                        .child(ui_button(
                                            row_copy.details_action.clone(),
                                            ButtonVariant::Ghost,
                                            ButtonSize::Sm,
                                            move || {
                                                selected_slot.set(Some(slot_index));
                                                plan_preview.set(None);
                                                press_props.set_selected_slot(Some(slot_index));
                                            },
                                        ))
                                        .child(
                                            ui_button(
                                                replace_label,
                                                ButtonVariant::Ghost,
                                                ButtonSize::Sm,
                                                move || {
                                                    selected_slot.set(Some(slot_index));
                                                    adjust_props
                                                        .set_selected_slot(Some(slot_index));
                                                    if partition == ConvoyPartition::Stacks {
                                                        stack_amount.set(current_row_qty.max(1));
                                                    } else {
                                                        replace_query.set(String::new());
                                                        replace_target_slot.set(Some(slot_index));
                                                    }
                                                },
                                            )
                                            .disabled(!replace_allowed),
                                        )
                                        .child(
                                            ui_button(
                                                row_copy.clear_action.clone(),
                                                ButtonVariant::DangerGhost,
                                                ButtonSize::Sm,
                                                move || {
                                                    clear_confirm_slot.set(Some(slot_index));
                                                },
                                            )
                                            .disabled(!clear_allowed),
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
                    ReadOnlyState::ReadOnly {
                        reason: crate::ui::ReadOnlyReason::Capability {
                            action: "Write".to_owned(),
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
                let readonly =
                    readonly_line(state, capability, state.with(|s| render_detail(s, reason)));
                let plan_panel = plan_panel(
                    state,
                    status_text,
                    is_dirty,
                    convoy_rev,
                    &scope,
                    &row,
                    plan_preview,
                    copies,
                    stack_amount,
                    detail_copy.clone(),
                );
                card_panel(
                    detail_copy.detail_title.clone(),
                    Some(
                        detail_copy
                            .detail_scope_line
                            .replace("{scope}", &row.slot.scope().canonical())
                            .replace("{slot}", &row.slot_index.to_string())
                            .replace("{revision}", &scope.file.document_revision.0.to_string()),
                    ),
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
                .into_element()
        }))
        .child(render_add_item_dialog(
            state,
            status_text,
            is_dirty,
            convoy_rev,
            add_picker_open,
            add_picker_query,
            partition,
        ))
        .child(render_replace_slot_dialog(
            state,
            status_text,
            is_dirty,
            convoy_rev,
            replace_picker_open,
            replace_target_slot,
            replace_query,
        ))
        .child(render_clear_confirm_dialog(
            state,
            status_text,
            is_dirty,
            convoy_rev,
            clear_confirm_open,
            clear_confirm_slot,
            selected_slot,
        ))
        .child(render_batch_materials_dialog(
            state,
            status_text,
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
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    convoy_rev: Signal<u64>,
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
    let slot_index = row.slot_index;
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
                    ConvoyPlanPreview::set_stack(&file, &convoy, slot_index, stack_amount.get())
                }
            };
            plan_preview.set(Some(match result {
                Ok(plan) => PlanPreviewState::Ready {
                    affected: plan.affected_indexes(),
                    single_intent: plan.is_single_intent(),
                    plan: Box::new(plan),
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
                .accessibility_label(copy.set_qty_label.clone())
                .compact(),
            )
            .into_element()
        }
    };

    let input_label = match partition {
        ConvoyPartition::Regular => copy.copies_label.clone(),
        ConvoyPartition::Stacks => copy.set_qty_label.clone(),
    };
    let rule_text = match partition {
        ConvoyPartition::Regular => copy
            .plan_regular_rule
            .replace("{free}", &capacity.free().to_string())
            .replace("{max}", &max_regular.saturating_sub(1).to_string()),
        ConvoyPartition::Stacks => copy
            .plan_stack_rule
            .replace("{home}", &home_label(row.home, row.capacity))
            .replace("{max}", &row.capacity.unwrap_or(999).to_string()),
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
        move || {
            let Some(PlanPreviewState::Ready { plan, .. }) = plan_preview.get() else {
                return;
            };
            match execute_convoy_plan(state, plan.as_ref()) {
                Ok(()) => {
                    is_dirty.set(state.with(|s| s.is_dirty()));
                    plan_preview.set(None);
                    status_text.set(Some((
                        state.with(|s| s.t("status.command_succeeded")),
                        false,
                    )));
                    convoy_rev.update(|r| *r = r.wrapping_add(1));
                }
                Err(reason) => {
                    plan_preview.set(Some(PlanPreviewState::Rejected(reason.clone())));
                    status_text.set(Some((reason, true)));
                }
            }
        },
    )
    .disabled(move || !matches!(plan_preview.get(), Some(PlanPreviewState::Ready { .. })));

    let status_copy = copy.clone();
    let status = dynamic(move || match plan_preview.get() {
        None => text(status_copy.plan_idle.clone())
            .text_xs()
            .text_color(colors::TEXT_MUTED)
            .into_element(),
        Some(PlanPreviewState::Ready {
            affected,
            single_intent,
            ..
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
}

fn execute_convoy_plan(state: Stored<AppState>, plan: &ConvoyPlanPreview) -> Result<(), String> {
    state.with(|s| {
        let live = ConvoyScopeData::load(s).ok_or_else(|| s.t("convoy.scope.missing"))?;
        plan.validate_for(&live.file, &live.convoy)
            .map_err(|err| err.to_string())?;
        if let Some(intent) = plan.intent.clone() {
            s.submit_editor_intent(intent)
                .map(|_| ())
                .map_err(|err| err.to_string())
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

fn render_add_item_dialog(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    convoy_rev: Signal<u64>,
    is_open: Signal<bool>,
    query: Signal<String>,
    partition: Signal<ConvoyPartition>,
) -> impl IntoElement {
    let selected_item = signal(None::<u32>);
    let add_copies = signal(1u16);
    when(
        move || is_open.get(),
        move || {
            let (title, cancel_lbl, search_ph, apply_lbl, copies_lbl, qty_lbl) = state.with(|s| {
                (
                    localized(s, "convoy.add_picker_title", "Add Item to Convoy"),
                    s.t("action.cancel"),
                    s.t("units.inventory_search"),
                    localized(s, "convoy.plan.apply", "Apply"),
                    localized(s, "convoy.plan.copies", "Copies to add"),
                    localized(s, "convoy.plan.amount", "Amount to add"),
                )
            });
            let number_labels = number_input_labels(state);
            form_dialog(title.clone(), move || {
            selected_item.set(None);
            is_open.set(false);
        })
        .child(
            view()
                .flex_col()
                .w(relative(0.9))
                .max_w(px(580.0))
                .max_h(relative(0.85))
                .p(px(16.0))
                .gap(px(10.0))
                .bg(colors::BG_CARD)
                .rounded_lg()
                .border(px(1.0))
                .border_color(colors::BORDER_DEFAULT)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            text(title)
                                .text_base()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(ui_button(
                            cancel_lbl,
                            ButtonVariant::Ghost,
                            ButtonSize::Sm,
                            move || {
                                selected_item.set(None);
                                is_open.set(false);
                            },
                        )),
                )
                .child(search_input_box_auto_focus_fluid(search_ph, query))
                .child(dynamic(move || {
                    let q = query.get().trim().to_lowercase();
                    let active_part = partition.get();
                    let matches = state.with(|s| {
                        let scope = ConvoyScopeData::load(s);
                        let mut out = s
                            .known_item_ids()
                            .into_iter()
                            .filter_map(|id| {
                                let raw = s.item_name(id);
                                let name = raw.strip_prefix("IID_").unwrap_or(&raw).to_string();
                                let matches_q = q.is_empty()
                                    || name.to_lowercase().contains(&q)
                                    || format!("0x{id:08x}").contains(&q);
                                if !matches_q {
                                    return None;
                                }
                                let stackability = scope
                                    .as_ref()
                                    .and_then(|sc| sc.convoy.topology.as_ref())
                                    .map(|top| top.stackability(id))
                                    .unwrap_or(Stackability::Unknown {
                                        reason: fefw_core::domain::convoy_topology::StackabilityUnknownReason::MissingCatalogRule,
                                    });
                                let part_match = matches!(
                                    (&stackability, active_part),
                                    (Stackability::Regular, ConvoyPartition::Regular)
                                        | (Stackability::Stack { .. }, ConvoyPartition::Stacks)
                                );
                                Some((id, name, stackability, part_match))
                            })
                            .collect::<Vec<_>>();
                        out.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.1.cmp(&b.1)));
                        out.truncate(60);
                        out
                    });
                    scroll().max_h(px(210.0)).flex_col().gap(px(2.0)).children(
                        matches.into_iter().map(|(id, name, stack, _)| {
                            let is_known = !stack.is_unknown();
                            let rule_tag = match stack {
                                Stackability::Regular => "Regular".to_owned(),
                                Stackability::Stack { home, capacity } => {
                                    format!("Home #{} (cap {capacity})", home.slot() + 1)
                                }
                                Stackability::Unknown { .. } => "No stack rule".to_owned(),
                            };
                            let is_sel = move || selected_item.get() == Some(id);
                            ui_selectable_row(
                                is_sel,
                                format!("{name} 0x{id:08X} · {rule_tag}").into(),
                                move || {
                                    if is_known {
                                        add_copies.set(1);
                                        selected_item.set(Some(id));
                                    }
                                },
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .w_full()
                                    .gap(px(8.0))
                                    .child(
                                        text(name)
                                            .flex_1()
                                            .text_xs()
                                            .text_color(if is_known {
                                                colors::TEXT_PRIMARY
                                            } else {
                                                colors::TEXT_MUTED
                                            })
                                            .truncate(),
                                    )
                                    .child(text(rule_tag).text_xs().text_color(colors::TEXT_MUTED)),
                            )
                        }),
                    )
                }))
                .child(dynamic(move || {
                    let Some(item_id) = selected_item.get() else {
                        return view().into_element();
                    };
                    let preview_result = state.with(|s| {
                        let scope = ConvoyScopeData::load(s)
                            .ok_or_else(|| s.t("convoy.scope.missing"))?;
                        let rule = scope
                            .convoy
                            .topology
                            .as_ref()
                            .map(|top| top.stackability(item_id))
                            .unwrap_or(Stackability::Unknown {
                                reason: fefw_core::domain::convoy_topology::StackabilityUnknownReason::MissingCatalogRule,
                            });
                        let qty = add_copies.get().max(1);
                        let plan = match rule {
                            Stackability::Regular => {
                                ConvoyPlanPreview::add_regular(&scope.file, &scope.convoy, item_id, qty)
                            }
                            Stackability::Stack { .. } => {
                                ConvoyPlanPreview::add_stack(&scope.file, &scope.convoy, item_id, qty)
                            }
                            Stackability::Unknown { ref reason } => Err(PlanRejection::UnknownStackability {
                                item_id,
                                reason: reason.clone(),
                            }),
                        };
                        Ok::<_, String>((rule, plan))
                    });
                    match preview_result {
                        Err(err) => text(err).text_xs().text_color(colors::STATUS_ERROR).into_element(),
                        Ok((rule, plan)) => {
                            let is_regular = matches!(rule, Stackability::Regular);
                            let amount_label = if is_regular {
                                copies_lbl.clone()
                            } else {
                                qty_lbl.clone()
                            };
                            let (status_msg, valid_plan) = match plan {
                                Ok(p) => (
                                    format!(
                                        "Ready for slots: {}",
                                        p.affected_indexes()
                                            .iter()
                                            .map(|i| format!("#{}", i + 1))
                                            .collect::<Vec<_>>()
                                            .join(", ")
                                    ),
                                    Some(p),
                                ),
                                Err(e) => (e.to_string(), None),
                            };
                            let apply_plan = valid_plan.clone();
                            let apply_disabled = valid_plan.is_none();
                            view()
                                .flex_col()
                                .gap(px(6.0))
                                .p(px(8.0))
                                .rounded_md()
                                .bg(colors::BG_CARD_SUBTLE)
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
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
                                                move |v| {
                                                    add_copies.set(v);
                                                    true
                                                },
                                            )
                                            .compact(),
                                        )),
                                )
                                .child(
                                    text(status_msg).text_xs().text_color(if valid_plan.is_some() {
                                        colors::STATUS_SUCCESS
                                    } else {
                                        colors::STATUS_ERROR
                                    }),
                                )
                                .child(
                                    ui_button(
                                        apply_lbl.clone(),
                                        ButtonVariant::Primary,
                                        ButtonSize::Sm,
                                        move || {
                                            let Some(plan) = &apply_plan else {
                                                return;
                                            };
                                            match execute_convoy_plan(state, plan) {
                                                Ok(()) => {
                                                    is_dirty.set(state.with(|s| s.is_dirty()));
                                                    selected_item.set(None);
                                                    is_open.set(false);
                                                    status_text.set(Some((
                                                        state.with(|s| s.t("status.command_succeeded")),
                                                        false,
                                                    )));
                                                    convoy_rev.update(|r| *r = r.wrapping_add(1));
                                                }
                                                Err(e) => status_text.set(Some((e, true))),
                                            }
                                        },
                                    )
                                    .disabled(apply_disabled),
                                )
                                .into_element()
                        }
                    }
                })),
        )
        },
    )
}

fn render_replace_slot_dialog(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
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
            let (title, cancel_lbl, search_ph, apply_lbl) = state.with(|s| {
                (
                    localized(s, "convoy.replace_picker_title", "Replace Convoy Slot"),
                    s.t("action.cancel"),
                    s.t("units.inventory_search"),
                    localized(s, "convoy.plan.apply", "Apply"),
                )
            });
            form_dialog(title.clone(), move || {
                selected_item.set(None);
                target_slot.set(None);
            })
            .child(
                view()
                    .flex_col()
                    .w(relative(0.9))
                    .max_w(px(560.0))
                    .max_h(relative(0.85))
                    .p(px(16.0))
                    .gap(px(10.0))
                    .bg(colors::BG_CARD)
                    .rounded_lg()
                    .border(px(1.0))
                    .border_color(colors::BORDER_DEFAULT)
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                text(format!("{title} · #{}", slot_index + 1))
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(colors::TEXT_HEADING),
                            )
                            .child(ui_button(
                                cancel_lbl,
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                move || {
                                    selected_item.set(None);
                                    target_slot.set(None);
                                },
                            )),
                    )
                    .child(search_input_box_auto_focus_fluid(search_ph, query))
                    .child(dynamic(move || {
                        let q = query.get().trim().to_lowercase();
                        let matches = state.with(|s| {
                            let scope = ConvoyScopeData::load(s);
                            let mut out = s
                                .known_item_ids()
                                .into_iter()
                                .filter_map(|id| {
                                    let raw = s.item_name(id);
                                    let name = raw.strip_prefix("IID_").unwrap_or(&raw).to_string();
                                    let matches_q = q.is_empty()
                                        || name.to_lowercase().contains(&q)
                                        || format!("0x{id:08x}").contains(&q);
                                    if !matches_q {
                                        return None;
                                    }
                                    let is_regular = scope
                                        .as_ref()
                                        .and_then(|sc| sc.convoy.topology.as_ref())
                                        .is_some_and(|top| {
                                            matches!(top.stackability(id), Stackability::Regular)
                                        });
                                    is_regular.then_some((id, name))
                                })
                                .collect::<Vec<_>>();
                            out.sort_by(|a, b| a.1.cmp(&b.1));
                            out.truncate(60);
                            out
                        });
                        scroll().max_h(px(210.0)).flex_col().gap(px(2.0)).children(
                            matches.into_iter().map(|(id, name)| {
                                ui_selectable_row(
                                    move || selected_item.get() == Some(id),
                                    name.clone().into(),
                                    move || selected_item.set(Some(id)),
                                    text(name).text_xs().text_color(colors::TEXT_PRIMARY),
                                )
                            }),
                        )
                    }))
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
                            .map_err(|e| e.to_string())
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
                                        status_text.set(Some((
                                            state.with(|s| s.t("status.command_succeeded")),
                                            false,
                                        )));
                                        convoy_rev.update(|r| *r = r.wrapping_add(1));
                                    }
                                    Err(e) => status_text.set(Some((e, true))),
                                },
                            )
                            .into_element(),
                            Err(err) => text(err)
                                .text_xs()
                                .text_color(colors::STATUS_ERROR)
                                .into_element(),
                        }
                    })),
            )
            .into_element()
        },
    )
}

fn render_clear_confirm_dialog(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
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
                let title = localized(s, "convoy.clear_confirm_title", "Clear Convoy Slot?");
                let mut desc = localized(
                    s,
                    "convoy.clear_confirm_desc",
                    "Empties slot #{slot} while preserving the fixed 1329-slot layout.",
                )
                .replace("{slot}", &(slot_idx + 1).to_string());
                if let Some(scope) = ConvoyScopeData::load(s)
                    && let Some(slot) = scope.slot(slot_idx)
                    && slot.item.as_ref().is_some_and(|i| i.tag == 0x61)
                {
                    let extra_note = localized(
                        s,
                        "convoy.clear_extra_note",
                        "This slot contains 0x61 extended extra state that will also be cleared.",
                    );
                    desc = format!("{desc} {extra_note}");
                }
                ConfirmDialogProps {
                    title,
                    message: desc,
                    variant: DialogVariant::Warning,
                    badge_text: s.t("dialog.warning"),
                    confirm_text: localized(s, "convoy.action.clear", "Clear"),
                    cancel_text: s.t("action.cancel"),
                }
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
                    .map_err(|e| e.to_string())
            });
            match result {
                Ok(plan) => match execute_convoy_plan(state, &plan) {
                    Ok(()) => {
                        is_dirty.set(state.with(|s| s.is_dirty()));
                        if selected_slot.get() == Some(slot_idx) {
                            selected_slot.set(None);
                        }
                        status_text.set(Some((
                            state.with(|s| s.t("status.command_succeeded")),
                            false,
                        )));
                        convoy_rev.update(|r| *r = r.wrapping_add(1));
                    }
                    Err(e) => status_text.set(Some((e, true))),
                },
                Err(e) => status_text.set(Some((e, true))),
            }
        },
        move || {
            clear_slot.set(None);
        },
    )
}

fn render_batch_materials_dialog(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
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
                localized(s, "convoy.batch_materials_title", "Batch Set Held Stacks"),
                localized(
                    s,
                    "convoy.batch_materials_desc",
                    "Sets quantity (1–999) for all currently held fixed-home stack slots (999..=1328). Empty slots are untouched.",
                ),
                localized(s, "convoy.col_quantity", "Quantity"),
                localized(s, "convoy.plan.apply", "Apply"),
                s.t("action.cancel"),
            )
        });
            let number_labels = number_input_labels(state);
            form_dialog(title.clone(), move || is_open.set(false)).child(
                view()
                    .flex_col()
                    .w(relative(0.9))
                    .max_w(px(440.0))
                    .p(px(16.0))
                    .gap(px(12.0))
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
                    .child(text(desc).text_xs().text_color(colors::TEXT_SECONDARY))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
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
                            .gap(px(8.0))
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
                                            status_text.set(Some((
                                                state.with(|s| s.t("status.command_succeeded")),
                                                false,
                                            )));
                                            convoy_rev.update(|r| *r = r.wrapping_add(1));
                                        }
                                        Err(e) => status_text.set(Some((e, true))),
                                    }
                                },
                            )),
                    ),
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
                localized(s, "convoy.rules_title", "Convoy Format-Safety Rules"),
                localized(
                    s,
                    "convoy.rules_desc",
                    "Regular partition (slots 0–998): 1 item per slot; slots with anomalous quantities (!= 1) or 0x61 extended extra bytes block replacement (clear first). Materials & Stacks (slots 999–1328): fixed homes up to 999 per item. Uninitialized (0) or non-1329 layouts stay read-only.",
                ),
                s.t("action.close"),
            )
        });
            form_dialog(title.clone(), move || is_open.set(false)).child(
                view()
                    .flex_col()
                    .w(relative(0.9))
                    .max_w(px(460.0))
                    .p(px(16.0))
                    .gap(px(12.0))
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
                    .child(text(body).text_xs().text_color(colors::TEXT_SECONDARY))
                    .child(view().flex_row().justify_end().child(ui_button(
                        close_lbl,
                        ButtonVariant::Primary,
                        ButtonSize::Sm,
                        move || is_open.set(false),
                    ))),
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
    partition_regular_range: String,
    partition_stacks_range: String,
    capacity_regular: String,
    capacity_stacks: String,
    summary_regular: String,
    summary_stacks: String,
    col_actions: String,
    plan_regular_rule: String,
    plan_stack_rule: String,
    no_selection: String,
    detail_title: String,
    detail_scope_line: String,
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
    batch_materials_action: String,
    rules_action: String,
    copies_label: String,
    set_qty_label: String,
    preview: String,
    apply: String,
    plan_idle: String,
    plan_ready: String,
    plan_rejected: String,
    rejection_note: String,
    single_intent_note: String,
    batch_request_note: String,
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
            partition_regular_range: localized(
                state,
                "convoy.partition.regular_range",
                "0..=998 · one copy per slot",
            ),
            partition_stacks_range: localized(
                state,
                "convoy.partition.stacks_range",
                "999..=1328 · fixed home stacks",
            ),
            capacity_regular: localized(
                state,
                "convoy.partition.regular_capacity",
                "{occupied} / {total} occupied · {free} free",
            ),
            capacity_stacks: localized(
                state,
                "convoy.partition.stacks_capacity",
                "{occupied} / {total} held · fixed homes",
            ),
            summary_regular: localized(
                state,
                "convoy.partition.regular_summary",
                "{occupied} / {total} · {free} free",
            ),
            summary_stacks: localized(
                state,
                "convoy.partition.stacks_summary",
                "{occupied} / {total} held · fixed homes",
            ),
            col_actions: localized(state, "convoy.col_actions", "Actions"),
            plan_regular_rule: localized(
                state,
                "convoy.plan.regular_rule",
                "{free} free · at most {max} copies in one request",
            ),
            plan_stack_rule: localized(
                state,
                "convoy.plan.stack_rule",
                "Home {home} · set exact quantity 1..={max}",
            ),
            no_selection: localized(
                state,
                "convoy.detail.no_selection",
                "Select a row to inspect its raw identity and plan preview.",
            ),
            detail_title: localized(state, "convoy.detail.title", "Slot details"),
            detail_scope_line: localized(
                state,
                "convoy.detail.scope_line",
                "{scope} · 0-based slot {slot} · snapshot r{revision}",
            ),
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
            add_item: localized(state, "convoy.add_item", "Add Item…"),
            batch_materials_action: localized(
                state,
                "convoy.batch_materials_btn",
                "Batch Materials…",
            ),
            rules_action: localized(state, "convoy.rules_btn", "Rules…"),
            copies_label: localized(state, "convoy.plan.copies", "Copies to add"),
            set_qty_label: localized(state, "convoy.plan.set_qty", "Set quantity"),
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
                "Ready to submit via single slot intent.",
            ),
            batch_request_note: localized(
                state,
                "convoy.plan.batch_request",
                "Ready to submit atomically across planned slots.",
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
    let save = state.save_file.as_ref()?;
    let convoy = save.convoy().ok().flatten()?;
    let slot = convoy.slots.get(slot_idx).filter(|slot| !slot.is_empty())?;
    let item = slot.item.as_ref()?;
    Some(item_display_name(state, item.id))
}
