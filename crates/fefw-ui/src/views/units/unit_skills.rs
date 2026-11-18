//! Combat arts and passive skill list panel for character units.
//!
//! Follows NSH Design Guides:
//! - Six skill list slots grouped by their verified meaning (equipped, known, learned)
//! - Localized skill names from the active language catalog
//! - Editing replaces one existing entry inline: the target is the record identity plus list
//!   and entry indexes, so a misdirected edit can never create, reorder, or duplicate an entry
//! - No overlay is opened, so the dense desktop layout never loses its place

use std::time::Duration;

use nsh_core::keymap::When;
use nsh_core::prelude::*;

use fefw_core::app::workspace::{FileId, OpaqueRecordId};

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, card_panel, form_dialog,
    search_input_box_auto_focus_fluid, ui_badge, ui_button,
};

/// How many inline results to render at once.
const PICKER_RESULT_LIMIT: usize = 60;
/// The result list scrolls instead of growing the whole skill card.
const PICKER_RESULT_HEIGHT: f32 = 180.0;

/// One entry of a skill list.
#[derive(Clone)]
pub struct SkillEntryDisplay {
    /// The skill / combat art id stored in the record.
    pub skill_id: u32,
    /// The localized name, or an explicit id placeholder when the catalog cannot name it.
    pub name: String,
}

/// Converts full-width ASCII (used by the game's raw SID tags) to half-width.
fn halfwidth_ascii(text: &str) -> String {
    text.chars()
        .map(|character| {
            let code = character as u32;
            if (0xFF01..=0xFF5E).contains(&code) {
                char::from_u32(code - 0xFEE0).unwrap_or(character)
            } else if code == 0x3000 {
                ' '
            } else {
                character
            }
        })
        .collect()
}

/// Turns a raw catalog tag such as `SID_剣術ＬＶ１` into its readable form (`剣術LV1`).
///
/// The shipped catalog stores many combat arts under their SID/MJID identifiers; the tag itself
/// carries the localized words, so the prefix and the full-width ASCII are display artifacts.
fn clean_skill_name(name: &str) -> String {
    let stripped = name
        .strip_prefix("SID_")
        .or_else(|| name.strip_prefix("MJID_"))
        .unwrap_or(name);
    halfwidth_ascii(stripped)
        .replace('_', " ")
        .trim()
        .to_string()
}

/// Whether a catalog name is only an id placeholder rather than a real localized name.
fn is_unresolved_skill_name(name: &str) -> bool {
    let cleaned = clean_skill_name(name);
    cleaned.is_empty()
        || cleaned.starts_with("Skill 0x")
        || cleaned.starts_with("技能 0x")
        || cleaned.starts_with("スキル 0x")
}

/// Some extracted catalog rows store a tooltip/description instead of a short name. Treat those
/// as unnamed for the blank list, and flatten/truncate them when they do appear in a search, so a
/// row never renders a paragraph or a stray line break.
fn display_skill_name(name: &str) -> String {
    let flat = clean_skill_name(name)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if flat.chars().count() > 48 {
        let mut shortened: String = flat.chars().take(48).collect();
        shortened.push('…');
        shortened
    } else {
        flat
    }
}

/// A catalog name that is short enough to be a real skill name rather than a description blob.
fn is_short_skill_name(name: &str) -> bool {
    !name.contains('\n') && name.chars().count() <= 48
}

/// Catalog rows that carry a tooltip/description instead of a display name. They stay reachable
/// by id, but a text query must not flood the list with paragraphs that have no visible identity.
fn is_description_like(name: &str) -> bool {
    name.contains('\n')
        || name.contains('。')
        || name.contains('！')
        || name.contains('？')
        // Bracket-prefixed catalog strings are tooltip/description fragments, not display names.
        || name.trim_start().starts_with('[')
        || name.chars().count() > 48
        || name.trim_end().ends_with('.')
        || name.trim_end().ends_with('…')
}

/// One rendered skill list slot: its localized heading and resolved entries.
pub struct SkillListDisplay {
    /// Section index in the record, used to target add/remove edits.
    pub list_idx: usize,
    /// Localized slot heading, for example "Learned combat arts".
    pub title: String,
    /// Resolved skill entries, in record order.
    pub skills: Vec<SkillEntryDisplay>,
}

/// Learned lists (combat arts and passive skills) are the only ones an edit may grow or shrink.
///
/// The equipped lists have fixed slot counts the game enforces, so adding to them would produce a
/// record the game cannot load.
pub const LEARNED_SKILL_LIST_INDICES: [usize; 2] = [3, 5];

/// Which entry is currently being edited, or `None` when adding a new entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillTarget {
    /// The record the open editor belongs to; switching units closes a stale target.
    pub unit_idx: usize,
    pub record_id: Option<OpaqueRecordId>,
    pub list_idx: usize,
    /// The entry being replaced, or `None` for an append.
    pub entry_idx: Option<usize>,
    pub current_id: u32,
}

/// A pending "focus this row's Change button" request. The active file, unit and record identify
/// the row beyond `(list_idx, entry_idx)`, so a request cannot match a same-shaped row after
/// switching units or files (record ids are document-local).
pub type SkillFocusTarget = (Option<FileId>, usize, Option<OpaqueRecordId>, usize, usize);

/// Whether a pending restore request names exactly `(file, unit, record, list, entry)`.
fn focus_target_matches(
    requested: Option<SkillFocusTarget>,
    file_id: Option<FileId>,
    unit_idx: usize,
    record_id: Option<OpaqueRecordId>,
    list_idx: usize,
    entry_idx: Option<usize>,
) -> bool {
    requested
        == Some((
            file_id,
            unit_idx,
            record_id,
            list_idx,
            entry_idx.unwrap_or(usize::MAX),
        ))
}

/// Collects the unit's skill lists with localized headings and skill names.
///
/// Slots the record does not carry are omitted rather than shown empty, so an unparsed
/// section is never presented as a real empty list.
pub fn collect_skill_lists(state: &AppState, unit_idx: usize) -> Vec<SkillListDisplay> {
    let lists = state
        .save_file
        .as_ref()
        .and_then(|save| save.unit_at(unit_idx).ok())
        .map(|unit| unit.skill_lists)
        .unwrap_or_default();
    lists
        .into_iter()
        .enumerate()
        .filter(|(slot, skills)| !skills.is_empty() || LEARNED_SKILL_LIST_INDICES.contains(slot))
        .map(|(slot, skills)| SkillListDisplay {
            list_idx: slot,
            title: state.t(&format!("skill_lists.list_{slot}")),
            skills: skills
                .into_iter()
                .map(|skill_id| SkillEntryDisplay {
                    skill_id,
                    name: state.skill_name(skill_id),
                })
                .collect(),
        })
        .collect()
}

/// Renders the combat arts and skill lists panel for `unit_idx`.
///
/// `wide` lays the slots out in two columns; the narrow layout stacks them in one. The editing
/// state is owned by the caller so a press survives the re-render it triggers.
#[allow(clippy::too_many_arguments)]
pub fn render_unit_skills(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    unit_idx: usize,
    wide: bool,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
) -> impl IntoElement {
    let lists = state.with(|s| collect_skill_lists(s, unit_idx));
    let record_id = state.with(|s| s.unit_record_id(unit_idx));

    let (title_text, empty_text, count_template, edit_hint, edit_label) = state.with(|s| {
        (
            s.t("units.skills_title"),
            s.t("units.skills_empty"),
            s.t("units.skills_count"),
            s.t("units.skills_edit_hint"),
            s.t("units.skills_edit"),
        )
    });
    let total: usize = lists.iter().map(|list| list.skills.len()).sum();
    let subtitle = count_template.replace("{count}", &total.to_string());

    let body = if lists.is_empty() {
        view()
            .flex_col()
            .gap(px(6.0))
            .child(text(empty_text).text_xs().text_color(colors::TEXT_MUTED))
            .into_element()
    } else {
        let columns = if wide { 2 } else { 1 };
        // A real record can carry dozens of entries across its lists. The list area is bounded
        // and scrolls internally, so a long record never pushes the neighbouring panels (and the
        // carried items) below the fold.
        scroll()
            .flex_col()
            .gap(px(8.0))
            .max_h(px(if wide { 258.0 } else { 200.0 }))
            .child(when(move || total == 0, {
                let empty_text = empty_text.clone();
                move || {
                    text(empty_text.clone())
                        .text_xs()
                        .text_color(colors::TEXT_MUTED)
                }
            }))
            .child(
                view()
                    .grid()
                    .grid_cols(columns)
                    .w_full()
                    .gap(px(8.0))
                    .children(lists.into_iter().enumerate().map({
                        let edit_label = edit_label.clone();
                        move |(_, list)| {
                            let list_idx = list.list_idx;
                            let count = list.skills.len();
                            view()
                                .flex_col()
                                .min_w(px(0.0))
                                .gap(px(4.0))
                                .p(px(8.0))
                                .rounded_md()
                                .bg(colors::BG_CARD_SUBTLE)
                                .border(px(1.0))
                                .border_color(colors::BORDER_SUBTLE)
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .gap(px(6.0))
                                        .child(
                                            text(list.title)
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .truncate()
                                                .text_xs()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(colors::TEXT_SECONDARY),
                                        )
                                        .child(when(
                                            move || LEARNED_SKILL_LIST_INDICES.contains(&list_idx),
                                            move || {
                                                let add_label =
                                                    state.with(|s| s.t("units.skills_add"));
                                                ui_button(
                                                    add_label,
                                                    ButtonVariant::Secondary,
                                                    ButtonSize::Sm,
                                                    move || {
                                                        restore_focus.set(None);
                                                        query.set(String::new());
                                                        target.set(Some(SkillTarget {
                                                            unit_idx,
                                                            record_id,
                                                            list_idx,
                                                            entry_idx: None,
                                                            current_id: 0,
                                                        }));
                                                    },
                                                )
                                            },
                                        ))
                                        .child(ui_badge(count.to_string(), BadgeVariant::Default)),
                                )
                                .child(view().flex_col().gap(px(2.0)).children(
                                    list.skills.into_iter().enumerate().map({
                                        let edit_label = edit_label.clone();
                                        move |(entry_idx, entry)| {
                                            render_skill_row(
                                                state,
                                                status_text,
                                                is_dirty,
                                                unit_idx,
                                                record_id,
                                                target,
                                                query,
                                                restore_focus,
                                                list_idx,
                                                entry_idx,
                                                true,
                                                entry,
                                                edit_label.clone(),
                                            )
                                        }
                                    }),
                                ))
                        }
                    })),
            )
            .child(text(edit_hint).text_xs().text_color(colors::TEXT_MUTED))
            .into_element()
    };

    view()
        .flex_col()
        .w_full()
        .child(card_panel(title_text, Some(subtitle), body))
        .child(render_skill_picker_modal(
            state,
            status_text,
            is_dirty,
            record_id,
            target,
            query,
            restore_focus,
            unit_idx,
        ))
}

/// One skill entry row: its localized name, stored id, and its inline editor.
#[allow(clippy::too_many_arguments)]
fn render_skill_row(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    unit_idx: usize,
    record_id: Option<OpaqueRecordId>,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
    list_idx: usize,
    entry_idx: usize,
    can_modify: bool,
    entry: SkillEntryDisplay,
    edit_label: String,
) -> impl IntoElement {
    let current_id = entry.skill_id;
    let name_is_unresolved = is_unresolved_skill_name(&entry.name);
    // Only an entry the catalog cannot name shows its raw id, so nothing looks resolved that is not.
    let name = if name_is_unresolved {
        state.with(|s| {
            s.t("catalog.skill_id")
                .replace("{id}", &format!("0x{current_id:08X}"))
        })
    } else {
        display_skill_name(&entry.name)
    };
    let is_editing = target.get()
        == Some(SkillTarget {
            unit_idx,
            record_id,
            list_idx,
            entry_idx: Some(entry_idx),
            current_id,
        });
    let file_id = state.with(|s| s.current_file_id);
    let edit_ref = element_ref();
    // The picker is a modal now, so closing it does not reflow the row; focus the Change button
    // as soon as the restore request arrives instead of waiting for a layout pass.
    effect(move || {
        if focus_target_matches(
            restore_focus.get(),
            file_id,
            unit_idx,
            record_id,
            list_idx,
            Some(entry_idx),
        ) {
            restore_focus.set(None);
            // Deferred by a frame: the modal's teardown restores its own focus after this effect,
            // so focusing synchronously would be overwritten.
            let edit_ref = edit_ref;
            spawn(async move {
                timer(Duration::from_millis(0)).await;
                edit_ref.focus();
            });
        }
    });
    view()
        .flex_col()
        .w_full()
        .gap(px(2.0))
        .on_layout(move |_: &Bounds<Points>| {
            if focus_target_matches(
                restore_focus.get(),
                file_id,
                unit_idx,
                record_id,
                list_idx,
                Some(entry_idx),
            ) {
                restore_focus.set(None);
                edit_ref.focus();
            }
        })
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .min_w(px(0.0))
                .gap(px(6.0))
                .child(
                    view().flex_col().flex_1().min_w(px(0.0)).child(
                        text(name)
                            .min_w(px(0.0))
                            .truncate()
                            .text_xs()
                            .text_color(colors::TEXT_PRIMARY),
                    ), // The stored id stays internal: an unresolved row already renders the
                       // localized id placeholder, and a second hex line is redundant noise.
                )
                .child({
                    let change_button = ui_button(
                        if is_editing {
                            state.with(|s| s.t("action.cancel"))
                        } else {
                            edit_label
                        },
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || {
                            if is_editing {
                                restore_focus
                                    .set(Some((file_id, unit_idx, record_id, list_idx, entry_idx)));
                                target.set(None);
                            } else {
                                // Opening a picker cancels any restore request still waiting for
                                // layout, so it cannot steal focus from the new search field.
                                restore_focus.set(None);
                                query.set(String::new());
                                target.set(Some(SkillTarget {
                                    unit_idx,
                                    record_id,
                                    list_idx,
                                    entry_idx: Some(entry_idx),
                                    current_id,
                                }));
                            }
                        },
                    )
                    .element_ref(&edit_ref);
                    if can_modify {
                        view()
                            .flex_row()
                            .items_center()
                            .gap(px(2.0))
                            .child(
                                ui_button(
                                    "✕",
                                    ButtonVariant::DangerGhost,
                                    ButtonSize::Sm,
                                    move || {
                                        let Some(record_id) = record_id else { return };
                                        let outcome = state.with(|s| {
                                            s.remove_unit_skill(record_id, list_idx, entry_idx)
                                        });
                                        is_dirty.set(state.with(|s| s.is_dirty()));
                                        status_text.set(Some(match outcome {
                                        Ok(()) => {
                                            (state.with(|s| s.t("units.skills_updated")), false)
                                        }
                                        Err(error) => {
                                            tracing::warn!(%error, "failed to remove skill entry");
                                            (state.with(|s| s.t("units.skills_edit_failed")), true)
                                        }
                                    }));
                                        target.set(None);
                                    },
                                )
                                .accessibility_label({
                                    let label = state.with(|s| s.t("units.skills_delete"));
                                    move || Some(label.clone().into())
                                }),
                            )
                            .child(change_button)
                            .into_element()
                    } else {
                        change_button.into_element()
                    }
                }),
        )
}

/// Applies one picked skill id to the targeted entry and closes the picker.
#[allow(clippy::too_many_arguments)]
fn apply_skill_choice(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    record_id: Option<OpaqueRecordId>,
    target: Signal<Option<SkillTarget>>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
    unit_idx: usize,
    list_idx: usize,
    entry_idx: Option<usize>,
    skill_id: u32,
) {
    let Some(record_id) = record_id else { return };
    let outcome = match entry_idx {
        Some(entry_idx) => {
            state.with(|s| s.set_unit_skill(record_id, list_idx, entry_idx, skill_id))
        }
        None => state.with(|s| s.add_unit_skill(record_id, list_idx, skill_id)),
    };
    is_dirty.set(state.with(|s| s.is_dirty()));
    status_text.set(Some(match outcome {
        Ok(()) => (state.with(|s| s.t("units.skills_updated")), false),
        Err(error) => {
            tracing::warn!(%error, "failed to update skill entry");
            (state.with(|s| s.t("units.skills_edit_failed")), true)
        }
    }));
    let file_id = state.with(|s| s.current_file_id);
    restore_focus.set(Some((
        file_id,
        unit_idx,
        Some(record_id),
        list_idx,
        entry_idx.unwrap_or(usize::MAX),
    )));
    target.set(None);
}

/// One result row: pointer target plus arrow-key highlight, never an individual Tab stop.
fn picker_row(
    index: usize,
    name: String,
    id_text: Option<String>,
    highlighted: bool,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let text_color = if highlighted {
        colors::TEXT_PRIMARY
    } else {
        colors::TEXT_SECONDARY
    };
    let label = match &id_text {
        Some(id) => format!("{name} {id}"),
        None => name.clone(),
    };
    view()
        .w_full()
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .focusable(false)
        .role(AccessibilityRole::Button)
        .label(label)
        .test_id(&format!("skill-option-{index}"))
        // `selected` tracks the arrow-key highlight, the item Return will apply. The equipped
        // marker stays in the row label (✓ …), so both states are distinguishable.
        .accessibility_state(move || AccessibilityState {
            selected: highlighted,
            ..AccessibilityState::default()
        })
        .px(px(8.0))
        .py(px(3.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(if highlighted {
            colors::BORDER_DEFAULT
        } else {
            colors::TRANSPARENT
        })
        .bg(if highlighted {
            colors::BG_BTN_SECONDARY
        } else {
            colors::BG_HEADER
        })
        .hover(|style| style.bg(colors::BG_BTN_GHOST_HOVER))
        .active(|style| style.bg(colors::BG_BTN_SECONDARY_ACTIVE))
        .on_press(move |_: &()| on_press())
        .child(
            text(name)
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(text_color),
        )
        .child(match id_text {
            Some(id) => text(id)
                .flex_none()
                .text_xs()
                .font_family("monospace")
                .text_color(colors::TEXT_MUTED)
                .into_element(),
            None => view().into_element(),
        })
}

/// Modal skill search used by both `Change…` and the learned-list `Add…` action.
#[allow(clippy::too_many_arguments)]
fn render_skill_picker_modal(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    record_id: Option<OpaqueRecordId>,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
    unit_idx: usize,
) -> impl IntoElement {
    let title = state.with(|s| s.t("units.skills_picker_title"));
    let cancel = state.with(|s| s.t("action.cancel"));
    when(
        move || target.get().is_some(),
        move || {
            let title = title.clone();
            let cancel = cancel.clone();
            // Closing returns focus to the row whose button opened the modal.
            let close: std::rc::Rc<dyn Fn()> = std::rc::Rc::new({
                let target = target;
                let query = query;
                let restore = restore_focus;
                let state = state;
                move || {
                    if let Some(picked) = target.get() {
                        let file_id = state.with(|s| s.current_file_id);
                        restore.set(Some((
                            file_id,
                            unit_idx,
                            picked.record_id,
                            picked.list_idx,
                            picked.entry_idx.unwrap_or(usize::MAX),
                        )));
                    }
                    target.set(None);
                    query.set(String::new());
                }
            });
            let escape_close = close.clone();
            on_key_with(
                "escape",
                KeyOptions {
                    when: When::Always,
                    pass_through: false,
                    ..KeyOptions::default()
                },
                move |_| escape_close(),
            );
            let dialog_close = close.clone();
            form_dialog(title.clone(), move || dialog_close()).child(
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
                                text(title.clone())
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(colors::TEXT_HEADING),
                            )
                            .child(ui_button(
                                cancel.clone(),
                                ButtonVariant::Ghost,
                                ButtonSize::Sm,
                                {
                                    let close = close.clone();
                                    move || close()
                                },
                            )),
                    )
                    .child({
                        let picked = target.get();
                        let (list_idx, entry_idx, current_id) = picked
                            .map_or((0, None, 0), |t| (t.list_idx, t.entry_idx, t.current_id));
                        render_inline_picker(
                            state,
                            status_text,
                            is_dirty,
                            record_id,
                            target,
                            query,
                            restore_focus,
                            unit_idx,
                            list_idx,
                            entry_idx,
                            current_id,
                        )
                    }),
            )
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn render_inline_picker(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    record_id: Option<OpaqueRecordId>,
    target: Signal<Option<SkillTarget>>,
    query: Signal<String>,
    restore_focus: Signal<Option<SkillFocusTarget>>,
    unit_idx: usize,
    list_idx: usize,
    entry_idx: Option<usize>,
    current_id: u32,
) -> impl IntoElement {
    let (placeholder, empty_text, limit_text) = state.with(|s| {
        (
            s.t("units.skills_picker_search"),
            s.t("units.skills_picker_empty"),
            s.t("units.skills_picker_limit"),
        )
    });

    // Keyboard path: Up/Down moves a result highlight, Return chooses it, Escape closes. It
    // only runs while focus is inside this picker, so a Return that commits a field elsewhere
    // never edits a skill. Return does nothing until the user has moved the highlight.
    let picker_ref = element_ref();
    let picker_focused = signal(false);
    picker_ref.on_focus_in(move || picker_focused.set(true));
    picker_ref.on_focus_out(move || picker_focused.set(false));
    let highlight = signal(None::<usize>);
    let visible_entries = signal(Vec::<(u32, String, String)>::new());
    effect(move || {
        query.get();
        highlight.set(None);
    });
    {
        on_key_with(
            "down",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                if !picker_focused.get() {
                    return;
                }
                let len = visible_entries.get().len();
                if len > 0 {
                    highlight.update(|index| *index = Some(index.map_or(0, |i| (i + 1) % len)));
                }
            },
        );
        on_key_with(
            "up",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                if !picker_focused.get() {
                    return;
                }
                let len = visible_entries.get().len();
                if len > 0 {
                    highlight.update(|index| {
                        *index = Some(index.map_or(len - 1, |i| (i + len - 1) % len))
                    });
                }
            },
        );
    }
    {
        on_key_with(
            "return",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                let Some(index) = highlight.get() else {
                    return;
                };
                if !picker_focused.get() {
                    return;
                }
                if let Some((skill_id, _, _)) = visible_entries.get().get(index).cloned() {
                    apply_skill_choice(
                        state,
                        status_text,
                        is_dirty,
                        record_id,
                        target,
                        restore_focus,
                        unit_idx,
                        list_idx,
                        entry_idx,
                        skill_id,
                    );
                }
            },
        );
    }
    {
        let close_target = target;
        let close_query = query;
        on_key_with(
            "escape",
            KeyOptions {
                when: When::Always,
                pass_through: true,
                ..KeyOptions::default()
            },
            move |_| {
                if !picker_focused.get() {
                    return;
                }
                let file_id = state.with(|s| s.current_file_id);
                restore_focus.set(Some((
                    file_id,
                    unit_idx,
                    record_id,
                    list_idx,
                    entry_idx.unwrap_or(usize::MAX),
                )));
                close_target.set(None);
                close_query.set(String::new());
            },
        );
    }

    // Only the inner result list is reactive. The scroll container and the search field stay
    // stable so typing keeps focus, while the row set is replaced as the query changes.
    let results = {
        let picker_state = state;
        dynamic(move || {
            let raw = query.get().trim().to_lowercase();
            let hex_query = raw
                .strip_prefix("0x")
                .map(str::to_owned)
                .unwrap_or_else(|| raw.clone());
            let hex_mode = !hex_query.is_empty()
                && hex_query.chars().all(|c| c.is_ascii_hexdigit())
                && (raw.starts_with("0x") || hex_query.len() == 8);
            let mut entries: Vec<(u32, String, String)> = picker_state.with(|s| {
                s.known_skill_ids()
                    .into_iter()
                    .map(|id| {
                        let raw = s.skill_name(id);
                        let display = if is_unresolved_skill_name(&raw) {
                            s.t("catalog.skill_id")
                                .replace("{id}", &format!("0x{id:08X}"))
                        } else {
                            raw.clone()
                        };
                        (id, raw, display)
                    })
                    .filter(|(id, name, _)| {
                        if raw.is_empty() {
                            // A blank query lists short named skills only: dozens of "Skill 0x…"
                            // rows and description blobs are noise, while search still reaches
                            // them by name or id.
                            !is_unresolved_skill_name(name)
                                && !is_description_like(name)
                                && is_short_skill_name(name)
                        } else if hex_mode {
                            // Accept the same 0x…/uppercase spelling the rows display.
                            format!("{id:08x}").contains(&hex_query)
                        } else {
                            // Text search only matches actual short names; description-like rows
                            // are tooltips, not names, and are reached by id instead.
                            !is_unresolved_skill_name(name)
                                && !is_description_like(name)
                                && name.to_lowercase().contains(&raw)
                        }
                    })
                    .collect()
            });
            entries.sort_by(|a, b| {
                let a_name = a.1.to_lowercase();
                let b_name = b.1.to_lowercase();
                let a_prefix = !raw.is_empty() && a_name.starts_with(&raw);
                let b_prefix = !raw.is_empty() && b_name.starts_with(&raw);
                b_prefix.cmp(&a_prefix).then_with(|| a_name.cmp(&b_name))
            });
            let total = entries.len();
            let truncated = total > PICKER_RESULT_LIMIT;
            entries.truncate(PICKER_RESULT_LIMIT);
            let shown = entries.len();
            visible_entries.set(entries.clone());
            let highlighted = highlight.get().filter(|index| *index < shown);

            if entries.is_empty() {
                let note = empty_text.clone();
                return view()
                    .flex_col()
                    .w_full()
                    .child(text(note).text_xs().text_color(colors::TEXT_MUTED))
                    .into_element();
            }

            let list = view().flex_col().w_full().gap(px(1.0)).children(
                entries.into_iter().enumerate().map(
                    move |(index, (skill_id, raw_name, display))| {
                        let is_current = skill_id == current_id;
                        let unresolved = is_unresolved_skill_name(&raw_name);
                        let display = display_skill_name(&display);
                        let name = if is_current {
                            format!("✓ {display}")
                        } else {
                            display
                        };
                        // An unresolved placeholder already carries the id; do not repeat it.
                        let id_text = (!unresolved).then(|| format!("0x{skill_id:08X}"));
                        picker_row(
                            index,
                            name,
                            id_text,
                            highlighted == Some(index),
                            move || {
                                apply_skill_choice(
                                    state,
                                    status_text,
                                    is_dirty,
                                    record_id,
                                    target,
                                    restore_focus,
                                    unit_idx,
                                    list_idx,
                                    entry_idx,
                                    skill_id,
                                )
                            },
                        )
                    },
                ),
            );
            let note = truncated.then(|| {
                limit_text
                    .replace("{shown}", &shown.to_string())
                    .replace("{total}", &total.to_string())
            });
            view()
                .flex_col()
                .w_full()
                .gap(px(2.0))
                .child(match note {
                    Some(note) => text(note).text_xs().text_color(colors::TEXT_MUTED),
                    None => text("").text_xs(),
                })
                .child(
                    scroll()
                        .max_h(px(PICKER_RESULT_HEIGHT))
                        .flex_col()
                        .child(list),
                )
                .into_element()
        })
    };

    view()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .gap(px(4.0))
        .p(px(6.0))
        .rounded_md()
        .bg(colors::BG_INPUT)
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .element_ref(&picker_ref)
        .child(search_input_box_auto_focus_fluid(placeholder, query))
        .child(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(id: u64) -> Option<OpaqueRecordId> {
        Some(OpaqueRecordId(id))
    }

    #[test]
    fn focus_request_matches_only_the_same_file_unit_record_and_entry() {
        let pending = Some((Some(FileId(1)), 2, record(3), 4, 5));
        assert!(focus_target_matches(
            pending,
            Some(FileId(1)),
            2,
            record(3),
            4,
            Some(5)
        ));
        assert!(!focus_target_matches(
            pending,
            Some(FileId(9)),
            2,
            record(3),
            4,
            Some(5)
        ));
        assert!(!focus_target_matches(
            pending,
            Some(FileId(1)),
            7,
            record(3),
            4,
            Some(5)
        ));
        assert!(!focus_target_matches(
            pending,
            Some(FileId(1)),
            2,
            record(9),
            4,
            Some(5)
        ));
        assert!(!focus_target_matches(
            pending,
            Some(FileId(1)),
            2,
            record(3),
            8,
            Some(5)
        ));
        assert!(!focus_target_matches(
            pending,
            Some(FileId(1)),
            2,
            record(3),
            4,
            Some(9)
        ));
    }
    #[test]
    fn raw_sid_tags_become_readable_skill_names() {
        assert_eq!(clean_skill_name("SID_剣術ＬＶ１"), "剣術LV1");
        assert_eq!(clean_skill_name("MJID_弓術ＬＶ２"), "弓術LV2");
        assert_eq!(clean_skill_name("Battle Blow"), "Battle Blow");
        assert_eq!(display_skill_name("SID_剣術ＬＶ１"), "剣術LV1");
    }

    #[test]
    fn unresolved_names_are_only_placeholders_or_blank() {
        assert!(is_unresolved_skill_name(""));
        assert!(is_unresolved_skill_name("Skill 0x82DDB101"));
        assert!(is_unresolved_skill_name("技能 0x82DDB101"));
        assert!(!is_unresolved_skill_name("SID_剣術ＬＶ１"));
        assert!(!is_unresolved_skill_name("Battle Blow"));
    }
}
