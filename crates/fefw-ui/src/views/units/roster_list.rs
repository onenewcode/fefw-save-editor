//! Left Master Column: Dynamic Character Roster List with real-time filtering and unit lifecycle actions.
//!
//! Follows NSH Design Guides:
//! - High-density unit item cards with level, localized class, and active selection state
//! - Real-time client-side filter by character name or class
//! - Integrated actions: New Unit, Clone Selected, Delete Unit (guarded by ConfirmDialog)

use nsh_base::button;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, ConfirmDialogProps, DialogVariant, confirm_dialog,
    search_input_box, ui_badge, ui_button,
};

/// Renders the left Master roster list column (fixed width 280px).
pub fn render_roster_list(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    selected_unit: Signal<usize>,
    search_text: Signal<String>,
) -> impl IntoElement {
    let confirm_delete_open = signal(false);

    let units_meta = state.with(|s| {
        let cat = s.catalog.read().ok();
        s.save_file
            .as_ref()
            .and_then(|f| f.units().ok())
            .map(|units| {
                units
                    .into_iter()
                    .enumerate()
                    .map(|(idx, u)| {
                        let name = cat
                            .as_ref()
                            .map(|c| c.unit_name(u.person_id).to_string())
                            .unwrap_or_else(|| format!("Unit #{}", idx + 1));
                        let class_name = cat
                            .as_ref()
                            .map(|c| c.job_name(u.active_class).to_string())
                            .unwrap_or_else(|| "Unknown".to_string());
                        (idx, name, class_name, u.level, u.hp, u.max_hp)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });

    let total_count = units_meta.len();

    let query = search_text.get().to_lowercase();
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

    view()
        .flex_col()
        .w(px(280.0))
        .h_full()
        .bg(colors::BG_CARD)
        .rounded_lg()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .p(px(12.0))
        .gap(px(10.0))
        // 1. Header & Unit Count
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("Character Roster")
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_HEADING),
                )
                .child(ui_badge(format!("{total_count} Units"), BadgeVariant::Default)),
        )
        // 2. Search Input Box
        .child(search_input_box("Filter name or class...", search_text))
        // 3. Scrollable Roster Items List
        .child(
            scroll()
                .flex_1()
                .gap(px(6.0))
                .children(filtered.into_iter().map(
                    |(idx, name, class_name, level, hp, max_hp)| {
                        button()
                            .w_full()
                            .p(px(8.0))
                            .rounded_md()
                            .border(px(1.0))
                            .border_color(move || {
                                if selected_unit.get() == idx {
                                    colors::BORDER_FOCUS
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
                            .active(move |s| s.bg(colors::BG_BTN_GHOST_HOVER))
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
                                                    ),
                                            )
                                            .child(
                                                text(format!("Lv.{level} {class_name}"))
                                                    .text_xs()
                                                    .text_color(colors::TEXT_MUTED),
                                            ),
                                    )
                                    .child(
                                        text(format!("HP {hp}/{max_hp}"))
                                            .text_xs()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(colors::TEXT_SECONDARY),
                                    ),
                            )
                    },
                )),
        )
        // 4. Action Cluster: New Unit / Clone Selected / Delete Unit
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .pt(px(6.0))
                .border_t(px(1.0))
                .border_color(colors::BORDER_SUBTLE)
                // New Unit
                .child(ui_button(
                    "+ New",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        state.with(|s| {
                            if let Some(save) = &mut s.save_file {
                                let tmpl_idx = s.selected_unit_idx;
                                match save.new_unit(tmpl_idx, 0x12345678, 0x87654321) {
                                    Ok(()) => {
                                        s.is_dirty = true;
                                        let new_count = save.units().map(|u| u.len()).unwrap_or(1);
                                        let new_idx = new_count.saturating_sub(1);
                                        s.selected_unit_idx = new_idx;
                                        selected_unit.set(new_idx);
                                        status_text.set(Some((
                                            format!("Created new unit #{new_count}"),
                                            false,
                                        )));
                                    }
                                    Err(e) => {
                                        status_text.set(Some((
                                            format!("Failed to create unit: {e}"),
                                            true,
                                        )));
                                    }
                                }
                            }
                        });
                    },
                ))
                // Clone Selected Unit
                .child(ui_button(
                    "⎘ Clone",
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        state.with(|s| {
                            if let Some(save) = &mut s.save_file {
                                let idx = s.selected_unit_idx;
                                let snapshot = save.clone();
                                let tmpl = match save.units().ok().and_then(|u| u.get(idx).cloned()) {
                                    Some(t) => t,
                                    None => return,
                                };
                                match save.copy_unit_from(&snapshot, &tmpl, None) {
                                    Ok(()) => {
                                        s.is_dirty = true;
                                        let new_count = save.units().map(|u| u.len()).unwrap_or(1);
                                        let new_idx = new_count.saturating_sub(1);
                                        s.selected_unit_idx = new_idx;
                                        selected_unit.set(new_idx);
                                        status_text.set(Some((
                                            format!("Cloned unit #{} to #{}", idx + 1, new_count),
                                            false,
                                        )));
                                    }
                                    Err(e) => {
                                        status_text.set(Some((
                                            format!("Failed to clone unit: {e}"),
                                            true,
                                        )));
                                    }
                                }
                            }
                        });
                    },
                ))
                // Delete Selected Unit
                .child(ui_button(
                    "✕ Del",
                    ButtonVariant::Danger,
                    ButtonSize::Sm,
                    move || {
                        confirm_delete_open.set(true);
                    },
                )),
        )
        // Guarded Confirmation Dialog for Deletion
        .child(confirm_dialog(
            confirm_delete_open,
            ConfirmDialogProps {
                title: "Delete Character Unit?",
                message: "Are you sure you want to delete the selected unit from this save? All stats, items, and flags for this character will be removed.",
                variant: DialogVariant::Danger,
                confirm_text: "Delete Unit",
                cancel_text: "Cancel",
            },
            move || {
                state.with(|s| {
                    if let Some(save) = &mut s.save_file {
                        let idx = s.selected_unit_idx;
                        match save.remove_unit(idx) {
                            Ok(()) => {
                                s.is_dirty = true;
                                let new_idx = idx.saturating_sub(1);
                                s.selected_unit_idx = new_idx;
                                selected_unit.set(new_idx);
                                status_text.set(Some((
                                    format!("Deleted unit #{}", idx + 1),
                                    false,
                                )));
                            }
                            Err(e) => {
                                status_text.set(Some((
                                    format!("Failed to delete unit: {e}"),
                                    true,
                                )));
                            }
                        }
                    }
                });
            },
            move || {},
        ))
}
