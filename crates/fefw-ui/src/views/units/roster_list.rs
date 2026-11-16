//! Left Master Column: Dynamic Character Roster List with real-time filtering and unit lifecycle actions.
//!
//! Follows NSH Design Guides:
//! - High-density unit item cards with level, localized class, and active selection state
//! - Real-time client-side filter by character name or class
//! - Lifecycle actions sit above the list: add a real catalog character or delete the selection
//!   behind a confirmation
//! - The add flow chooses a character that exists in the game catalog instead of inventing one

use std::rc::Rc;

use nsh_base::button;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, confirm_dialog,
    search_input_box, ui_badge, ui_button,
};
use crate::views::units::new_unit::new_unit_dialog;

#[derive(Debug)]
enum RosterMutationResult {
    Applied {
        message: String,
        selected_index: usize,
    },
    Failed {
        message: String,
    },
}

/// Renders the left Master roster list column (fixed width 280px).
#[allow(clippy::too_many_arguments)]
pub fn render_roster_list(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    selected_unit: Signal<usize>,
    search_text: Signal<String>,
    is_dirty: Signal<bool>,
    compact: bool,
    roster_rev: Signal<usize>,
    drafts_revision: Signal<u64>,
) -> impl IntoElement {
    let confirm_delete_open = signal(false);
    let new_unit_open = signal(false);
    let (
        roster_title,
        filter_ph,
        new_unit_lbl,
        del_unit_lbl,
        del_dlg_title,
        del_dlg_desc,
        cancel_lbl,
        units_template,
    ) = state.with(|s| {
        (
            s.t("units.roster_title"),
            s.t("units.filter_placeholder"),
            s.t("units.new_unit"),
            s.t("units.delete_unit"),
            s.t("units.delete_dialog_title"),
            s.t("units.delete_dialog_desc"),
            s.t("action.cancel"),
            s.t("units.units_count"),
        )
    });

    let new_unit_action: Rc<dyn Fn()> = Rc::new(move || {
        let blocked = state.with(|s| match s.save_file.as_ref() {
            None => Some(s.t("units.new_unit_no_save")),
            Some(file) if file.unit_count() == 0 => Some(s.t("units.new_unit_empty_roster")),
            Some(_) => None,
        });
        if let Some(message) = blocked {
            status_text.set(Some((message, true)));
        } else {
            new_unit_open.set(true);
        }
    });
    let delete_unit_action: Rc<dyn Fn()> = Rc::new(move || {
        let blocked = state.with(|s| match s.save_file.as_ref() {
            None => Some(s.t("units.delete_no_save")),
            Some(file) if file.unit_count() == 0 => Some(s.t("units.delete_empty_roster")),
            Some(_) => None,
        });
        if let Some(message) = blocked {
            status_text.set(Some((message, true)));
        } else {
            confirm_delete_open.set(true);
        }
    });
    let mut panel = view()
        .flex_col()
        .bg(colors::BG_CARD)
        .rounded_lg()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .p(px(12.0))
        .gap(px(10.0));
    panel = if compact {
        panel.w_full().h(px(230.0))
    } else {
        panel.w(px(280.0)).h_full()
    };
    panel
        // 1. Header & Unit Count
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(roster_title)
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_HEADING),
                )
                .child(ui_badge(
                    move || {
                        let _ = roster_rev.get();
                        state.with(|s| {
                            let count = s.save_file.as_ref().map_or(0, |f| f.unit_count());
                            units_template.replace("{count}", &count.to_string())
                        })
                    },
                    BadgeVariant::Default,
                )),
        )
        // 2. Search Input Box; a zero-unit roster has nothing to filter. The dynamic region
        // re-checks the shared roster revision, so deleting the last unit removes it.
        .child(dynamic(move || {
            let _ = roster_rev.get();
            let has_units =
                state.with(|s| s.save_file.as_ref().is_some_and(|f| f.unit_count() > 0));
            if has_units {
                search_input_box(filter_ph.clone(), search_text).into_element()
            } else {
                view().into_element()
            }
        }))
        // 3. Lifecycle actions sit beside the list they affect, not below a long scroll area.
        .child(
            view()
                .flex_row()
                .items_center()
                .w_full()
                .gap(px(6.0))
                .child(
                    ui_button(
                        new_unit_lbl,
                        ButtonVariant::Secondary,
                        ButtonSize::Sm,
                        move || new_unit_action(),
                    )
                    .flex_1(),
                )
                .child(ui_button(
                    del_unit_lbl.clone(),
                    ButtonVariant::DangerGhost,
                    ButtonSize::Sm,
                    move || delete_unit_action(),
                )),
        )
        // 4. Dynamic Scrollable Roster Items List
        .child(scroll().flex_1().gap(px(6.0)).child(dynamic(move || {
            let _ = roster_rev.get();
            let query = search_text.get().to_lowercase();

            let units_meta = state.with(|s| {
                s.save_file
                    .as_ref()
                    .and_then(|f| f.units().ok())
                    .map(|units| {
                        units
                            .into_iter()
                            .enumerate()
                            .map(|(idx, u)| {
                                let name = s.unit_name(u.person_id, Some(idx));
                                let class_name = s.job_name(u.active_class);
                                (idx, name, class_name, u.level, u.hp, u.max_hp)
                            })
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            });

            let filtered = units_meta
                .into_iter()
                .filter(|(idx, name, class_name, _, _, _)| {
                    if query.is_empty() {
                        return true;
                    }
                    name.to_lowercase().contains(&query)
                        || class_name.to_lowercase().contains(&query)
                        || format!("#{}", idx + 1).contains(&query)
                })
                .collect::<Vec<_>>();

            let mut list = view().flex_col().gap(px(6.0));
            for (idx, name, class_name, level, hp, max_hp) in filtered {
                let is_fallen = hp == 0;
                let row_label = format!("#{idx:02} {name} · Lv.{level} {class_name}");
                list = list.child(
                    button()
                        .w_full()
                        .p(px(8.0))
                        .rounded_md()
                        .border(px(1.0))
                        .border_color(move || {
                            if selected_unit.get() == idx {
                                colors::BORDER_DEFAULT
                            } else {
                                colors::BORDER_SUBTLE
                            }
                        })
                        .bg(move || {
                            if selected_unit.get() == idx {
                                colors::BG_CARD_SUBTLE
                            } else {
                                colors::BG_CARD
                            }
                        })
                        .hover(move |style| {
                            if selected_unit.get() == idx {
                                style
                            } else {
                                style.bg(colors::BG_BTN_GHOST_HOVER)
                            }
                        })
                        .active(move |s| s.bg(colors::BG_BTN_GHOST_HOVER))
                        .focus_visible(|style| {
                            style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS)
                        })
                        .accessibility_label(row_label)
                        .on_press(move |_: &()| {
                            selected_unit.set(idx);
                            state.with(|s| s.selected_unit_idx = idx);
                        })
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .w_full()
                                .child(
                                    view()
                                        .flex_col()
                                        .gap(px(2.0))
                                        .child(
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(6.0))
                                                .child(
                                                    text(format!("#{:02}", idx + 1))
                                                        .text_xs()
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_color(move || {
                                                            if selected_unit.get() == idx {
                                                                colors::TEXT_ACCENT
                                                            } else {
                                                                colors::TEXT_MUTED
                                                            }
                                                        }),
                                                )
                                                .child(
                                                    text(name)
                                                        .text_sm()
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(move || {
                                                            if selected_unit.get() == idx {
                                                                colors::TEXT_HEADING
                                                            } else {
                                                                colors::TEXT_PRIMARY
                                                            }
                                                        }),
                                                )
                                                .child(when(
                                                    move || selected_unit.get() == idx,
                                                    move || {
                                                        ui_badge(
                                                            move || {
                                                                state.with(|s| s.t("units.current"))
                                                            },
                                                            BadgeVariant::Accent,
                                                        )
                                                    },
                                                )),
                                        )
                                        .child(
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(6.0))
                                                .child(
                                                    text(
                                                        state
                                                            .with(|s| s.t("units.level_class"))
                                                            .replace("{level}", &level.to_string())
                                                            .replace("{class}", &class_name),
                                                    )
                                                    .text_xs()
                                                    .text_color(colors::TEXT_MUTED),
                                                )
                                                .child(when(
                                                    move || is_fallen,
                                                    move || {
                                                        ui_badge(
                                                            move || {
                                                                state.with(|s| s.t("units.fallen"))
                                                            },
                                                            BadgeVariant::Danger,
                                                        )
                                                    },
                                                )),
                                        ),
                                )
                                .child(
                                    text(state.with(|s| {
                                        if max_hp == 0 {
                                            s.t("units.hp_only").replace("{hp}", &hp.to_string())
                                        } else {
                                            s.t("units.hp_pair")
                                                .replace("{hp}", &hp.to_string())
                                                .replace("{max}", &max_hp.to_string())
                                        }
                                    }))
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(
                                        if is_fallen {
                                            colors::STATUS_ERROR
                                        } else {
                                            colors::TEXT_SECONDARY
                                        },
                                    ),
                                ),
                        ),
                );
            }
            list
        })))
        // Guarded Confirmation Dialog for Deletion, naming the source file and record.
        .child(confirm_dialog(
            confirm_delete_open,
            {
                let title = del_dlg_title.clone();
                let desc = del_dlg_desc.clone();
                let confirm_text = del_unit_lbl.clone();
                let cancel_text = cancel_lbl.clone();
                move || {
                    let (file, unit) = state.with(|s| {
                        let file = s
                            .current_file_name()
                            .unwrap_or_else(|| s.t("units.roster_title"));
                        let unit = s
                            .save_file
                            .as_ref()
                            .and_then(|save| save.unit_at(s.selected_unit_idx).ok())
                            .map(|record| s.unit_name(record.person_id, Some(s.selected_unit_idx)))
                            .unwrap_or_default();
                        (file, unit)
                    });
                    ConfirmDialogProps {
                        title: title.clone(),
                        message: desc.replace("{file}", &file).replace("{unit}", &unit),
                        variant: DialogVariant::Danger,
                        badge_text: state.with(|s| s.t("dialog.danger")),
                        confirm_text: confirm_text.clone(),
                        cancel_text: cancel_text.clone(),
                    }
                }
            },
            move || {
                let (result, dirty) = state.with(|s| {
                    let success_message = s.t("units.units_deleted");
                    let result = s
                        .unit_record_id(s.selected_unit_idx)
                        .ok_or_else(|| s.t("units.units_mutation_failed"))
                        .and_then(|record_id| s.delete_unit(record_id));
                    let result = match result {
                        Ok(selected_index) => RosterMutationResult::Applied {
                            message: success_message,
                            selected_index,
                        },
                        Err(error) => {
                            tracing::warn!(%error, "failed to delete unit");
                            RosterMutationResult::Failed {
                                message: s.t("units.units_mutation_failed"),
                            }
                        }
                    };
                    (result, s.is_dirty())
                });
                publish_roster_mutation(
                    result,
                    dirty,
                    selected_unit,
                    status_text,
                    is_dirty,
                    roster_rev,
                    drafts_revision,
                );
            },
            move || {},
        ))
        // New-record dialog: character and class are chosen from the real game catalog.
        .child(new_unit_dialog(
            state,
            status_text,
            is_dirty,
            new_unit_open,
            selected_unit,
            roster_rev,
        ))
}

fn publish_roster_mutation(
    result: RosterMutationResult,
    dirty: bool,
    selected_unit: Signal<usize>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    roster_rev: Signal<usize>,
    drafts_revision: Signal<u64>,
) {
    match result {
        RosterMutationResult::Applied {
            message,
            selected_index,
        } => {
            selected_unit.set(selected_index);
            status_text.set(Some((message, false)));
        }
        RosterMutationResult::Failed { message } => {
            status_text.set(Some((message, true)));
        }
    }
    is_dirty.set(dirty);
    roster_rev.update(|revision| *revision = revision.wrapping_add(1));
    drafts_revision.update(|revision| *revision = revision.wrapping_add(1));
}
