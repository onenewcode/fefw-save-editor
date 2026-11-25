//! Unit editing with a virtual roster, retained inspector sections and catalog sheets.

pub mod new_unit;
pub mod roster_list;
pub mod unit_growth;
pub mod unit_inventory;
pub mod unit_masteries;
pub mod unit_overview;
pub mod unit_skills;
pub mod unit_stats;

use crate::application::workspace::{FieldId, OpaqueRecordId};
use nsh_core::prelude::*;

use crate::state::{AppState, DocumentViewState, FeedbackStore, PreferencesStore};
use crate::theme::colors;
use crate::ui::{
    ButtonSize, ButtonVariant, DraftCallback, SelectItem, ui_button, ui_resizable,
    ui_resizable_panel, workspace_slot_select,
};
use unit_growth::{UnitSection, render_unit_section_nav};
use unit_inventory::render_unit_inventory;
use unit_masteries::render_unit_masteries;
use unit_overview::render_unit_overview;
use unit_skills::render_unit_skills;

pub(crate) fn unit_draft(
    state: Stored<AppState>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    record_id: Option<OpaqueRecordId>,
    field_id: &str,
) -> (Option<SharedString>, DraftCallback) {
    let key = state.with(|app| {
        Some(format!(
            "unit:{}:{}:{field_id}",
            app.current_file_id?.0, record_id?.0
        ))
    });
    super::numeric_draft(
        state,
        is_dirty,
        Some(drafts_revision),
        key,
        record_id,
        FieldId::new(field_id),
        "units.invalid_draft",
    )
}

/// Builds the unit pane once for a document; viewport changes only update layout bindings.
pub fn units_pane(
    state: Stored<AppState>,
    feedback: FeedbackStore,
    document: DocumentViewState,
    dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let selected = document.selected_unit;
    let active = document.unit_section;
    let compact = computed(|| window().width.0 < 920.0);
    let roster_expanded = signal(false);
    let revision = signal(0usize);
    let modal_open = signal(false);
    let skill_target = signal(None::<unit_skills::SkillTarget>);
    let skill_query = signal(String::new());
    let skill_focus = signal(None::<unit_skills::SkillFocusTarget>);
    let item_target = signal(None::<unit_inventory::ItemTarget>);
    let item_query = signal(String::new());
    let item_focus = signal(None::<unit_inventory::ItemFocusTarget>);
    effect(move || {
        selected.get();
        skill_target.set(None);
        skill_focus.set(None);
        item_target.set(None);
        item_focus.set(None);
    });
    let roster = roster_list::render_roster_list(
        state,
        feedback,
        document,
        dirty,
        drafts_revision,
        revision,
        modal_open,
    );
    let inspector = view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .gap_2()
        .child(render_unit_section_nav(state, active))
        .child(
            scroll()
                .test_id("unit-detail-scroll")
                .flex_1()
                .min_h(px(0.0))
                .child(dynamic(move || {
                    let index = selected.get();
                    revision.get();
                    untracked(|| {
                        let available = state.with(|app| {
                            app.active_save()
                                .is_some_and(|save| index < save.unit_count())
                        });
                        if !available {
                            return view()
                                .p_4()
                                .child(
                                    text(move || preferences.text("units.empty_roster_title"))
                                        .text_sm(),
                                )
                                .child(
                                    text(move || preferences.text("units.empty_roster_desc"))
                                        .text_xs(),
                                )
                                .child(
                                    text(move || preferences.text("units.empty_roster_hint"))
                                        .text_xs(),
                                )
                                .into_element();
                        }
                        view()
                            .flex_col()
                            .w_full()
                            .gap_3()
                            .child(dynamic(move || match active.get() {
                                UnitSection::Profile => view()
                                    .flex_col()
                                    .w_full()
                                    .max_w(px(crate::theme::layout::FORM_MAX_WIDTH))
                                    .gap_3()
                                    .child(render_unit_overview(
                                        state,
                                        feedback,
                                        dirty,
                                        drafts_revision,
                                        index,
                                        modal_open,
                                    ))
                                    .child(render_unit_masteries(
                                        state,
                                        feedback,
                                        dirty,
                                        drafts_revision,
                                        revision,
                                        index,
                                        true,
                                    ))
                                    .into_element(),
                                UnitSection::Inventory => render_unit_inventory(
                                    state,
                                    feedback,
                                    index,
                                    true,
                                    item_target,
                                    item_query,
                                    revision,
                                    dirty,
                                    item_focus,
                                )
                                .into_element(),
                                UnitSection::Skills => render_unit_skills(
                                    state,
                                    feedback,
                                    dirty,
                                    index,
                                    false,
                                    skill_target,
                                    skill_query,
                                    skill_focus,
                                )
                                .into_element(),
                            }))
                            .into_element()
                    })
                })),
        );
    let quick_select = view()
        .flex_row()
        .items_center()
        .gap_2()
        .w_full()
        .style_when(move || !compact.get(), |style| style.hidden())
        .child(
            view().flex_1().min_w(px(0.0)).child(workspace_slot_select(
                move || Some(preferences.text("units.roster_title").into()),
                move || {
                    revision.get();
                    preferences.language.get();
                    state.with(|app| {
                        app.active_save()
                            .and_then(|save| save.units().ok())
                            .map(|units| {
                                units
                                    .iter()
                                    .enumerate()
                                    .map(|(index, unit)| {
                                        SelectItem::new(
                                            index.to_string(),
                                            app.unit_name(unit.person_id, Some(index)),
                                        )
                                    })
                                    .collect()
                            })
                            .unwrap_or_default()
                    })
                },
                move || Some(selected.get().to_string().into()),
                text(move || {
                    revision.get();
                    preferences.language.get();
                    let index = selected.get();
                    state.with(|app| {
                        app.active_save()
                            .and_then(|save| save.unit_at(index).ok())
                            .map(|unit| app.unit_name(unit.person_id, Some(index)))
                            .unwrap_or_else(|| preferences.text("units.empty_roster_title"))
                    })
                })
                .text_xs()
                .truncate(),
                move || modal_open.get(),
                move |next| {
                    if let Some(index) = next.as_ref().and_then(|value| value.parse::<usize>().ok())
                    {
                        selected.set(index);
                        state.with(|app| app.selected_unit_idx = index);
                    }
                },
            )),
        )
        .child(ui_button(
            move || preferences.text("units.roster_title"),
            ButtonVariant::Secondary,
            ButtonSize::Sm,
            move || roster_expanded.set(!roster_expanded.get()),
        ));
    view()
        .flex_col()
        .flex_1()
        .w_full()
        .h_full()
        .min_h(px(0.0))
        .gap_2()
        .child(quick_select)
        .child(
            ui_resizable()
                .axis(move || {
                    if compact.get() {
                        nsh_core::geometry::Axis::Vertical
                    } else {
                        nsh_core::geometry::Axis::Horizontal
                    }
                })
                .disabled(compact)
                .child(
                    ui_resizable_panel()
                        .visible(move || !compact.get() || roster_expanded.get())
                        .size(move || {
                            Some(px(if compact.get() {
                                230.0
                            } else {
                                document.unit_split.get()
                            }))
                        })
                        .min_size(px(crate::theme::layout::ROSTER_MIN_WIDTH))
                        .max_size(Some(px(crate::theme::layout::ROSTER_MAX_WIDTH)))
                        .on_resize(move |size: &Points| {
                            if !compact.get_untracked() {
                                document.unit_split.set(size.0);
                                if preferences.persist_roster_width(size.0).is_err() {
                                    feedback.error(
                                        preferences.text("settings.config_save_session_only"),
                                    );
                                }
                            }
                        })
                        .child(roster),
                )
                .child(
                    ui_resizable_panel().child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .min_h(px(0.0))
                            .p_2()
                            .child(inspector),
                    ),
                ),
        )
        .bg(colors::BG_APP)
}
