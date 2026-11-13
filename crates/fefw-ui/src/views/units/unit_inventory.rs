//! 6-Slot Carried Items Inventory Panel for character units.
//!
//! Follows NSH Design Guides:
//! - Catalog resolution for localized weapon/item names
//! - Clear visual tagging for Standard vs Forged items (0x41 vs 0x61)
//! - Compact grid layout displaying all 6 carried inventory slots

use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::colors;
use crate::ui::{BadgeVariant, card_panel, ui_badge};

/// Renders the 6-slot carried items panel for the active character.
pub fn render_unit_inventory(
    state: Stored<AppState>,
    _status_text: Signal<Option<(String, bool)>>,
    selected_unit: Signal<usize>,
) -> impl IntoElement {
    let idx = selected_unit.get();
    let items_data = state.with(|s| {
        let cat = s.catalog.read().ok();
        s.save_file
            .as_ref()
            .and_then(|f| f.units().ok())
            .and_then(|u| u.get(idx).map(|unit| unit.items.clone()))
            .map(|items| {
                items
                    .into_iter()
                    .enumerate()
                    .map(|(slot_idx, item)| {
                        let name = cat
                            .as_ref()
                            .map(|c| c.item_name(item.id).to_string())
                            .unwrap_or_else(|| {
                                if item.id == 0 {
                                    "Empty Slot".to_string()
                                } else {
                                    format!("Item {:#010x}", item.id)
                                }
                            });
                        let is_forged = item.tag == 0x61;
                        (slot_idx, item.id, name, is_forged)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });

    card_panel(
        "Carried Equipment & Items",
        Some("6 inventory slots carried directly by the unit on the battlefield."),
        view()
            .flex_row()
            .flex_wrap()
            .gap(px(8.0))
            .children((0..6).map(|slot_num| {
                let item_opt = items_data.iter().find(|(s, _, _, _)| *s == slot_num);

                let (is_empty, is_forged, item_id) = match item_opt {
                    Some((_, id, _, forged)) => (*id == 0, *forged, *id),
                    None => (true, false, 0),
                };

                let display_name = if is_empty {
                    "Empty Slot".to_string()
                } else {
                    item_opt.map(|(_, _, n, _)| n.clone()).unwrap_or_default()
                };

                view()
                    .w(px(220.0))
                    .p(px(8.0))
                    .rounded_md()
                    .bg(colors::BG_CARD_SUBTLE)
                    .border(px(1.0))
                    .border_color(colors::BORDER_SUBTLE)
                    .flex_col()
                    .gap(px(4.0))
                    // Header: Slot Badge + Forge Status
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(ui_badge(
                                format!("Slot #{}", slot_num + 1),
                                BadgeVariant::Default,
                            ))
                            .child(when(
                                move || is_forged,
                                move || ui_badge("FORGED", BadgeVariant::Accent),
                            )),
                    )
                    // Item Name & ID
                    .child(
                        view()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                text(display_name)
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if is_empty {
                                        colors::TEXT_MUTED
                                    } else {
                                        colors::TEXT_PRIMARY
                                    }),
                            )
                            .child(
                                text(if is_empty {
                                    "--".to_string()
                                } else {
                                    format!("IID: {item_id:#010x}")
                                })
                                .text_xs()
                                .text_color(colors::TEXT_MUTED),
                            ),
                    )
            })),
    )
}
