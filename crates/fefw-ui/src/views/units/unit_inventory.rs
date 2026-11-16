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

/// Renders the 6-slot carried items panel for `unit_idx`.
pub fn render_unit_inventory(
    state: Stored<AppState>,
    _status_text: Signal<Option<(String, bool)>>,
    unit_idx: usize,
    _compact: bool,
) -> impl IntoElement {
    let empty_slot_lbl = state.with(|s| s.t("units.empty_slot"));
    let empty_lbl_clone = empty_slot_lbl.clone();

    let items_data = state.with(|s| {
        s.save_file
            .as_ref()
            .and_then(|f| f.unit_at(unit_idx).ok())
            .map(|u| u.items)
            .map(|items| {
                items
                    .into_iter()
                    .enumerate()
                    .map(|(slot_idx, item)| {
                        let name = if item.id == 0 {
                            empty_slot_lbl.clone()
                        } else {
                            s.item_name(item.id)
                        };
                        let is_forged = item.tag == 0x61;
                        (slot_idx, item.id, name, is_forged)
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });

    let (title_text, slot_template, forged_label, item_label) = state.with(|s| {
        (
            s.t("units.inventory_title"),
            s.t("units.slot_number"),
            s.t("units.forged_badge"),
            s.t("catalog.item_id"),
        )
    });
    let columns = 3;

    card_panel(
        title_text,
        None::<String>,
        view()
            .grid()
            .grid_cols(columns)
            .w_full()
            .gap(px(6.0))
            .children((0..6).map(|slot_num| {
                let slot_template = slot_template.clone();
                let forged_label = forged_label.clone();
                let item_label = item_label.clone();
                let item_opt = items_data.iter().find(|(s, _, _, _)| *s == slot_num);

                let (is_empty, is_forged, item_id) = match item_opt {
                    Some((_, id, _, forged)) => (*id == 0, *forged, *id),
                    None => (true, false, 0),
                };

                let display_name = if is_empty {
                    empty_lbl_clone.clone()
                } else {
                    item_opt.map(|(_, _, n, _)| n.clone()).unwrap_or_default()
                };
                // An item the catalog cannot name falls back to "Item 0x…", which is why its id
                // must stay visible exactly then.
                let name_is_unresolved = display_name.starts_with("Item 0x")
                    || display_name.starts_with("道具 0x")
                    || display_name.starts_with("アイテム 0x");

                view()
                    .min_w(px(0.0))
                    .p(px(6.0))
                    .rounded_md()
                    .bg(colors::BG_CARD_SUBTLE)
                    .border(px(1.0))
                    .border_color(colors::BORDER_SUBTLE)
                    .flex_col()
                    .gap(px(3.0))
                    // Header: Slot Badge + Forge Status
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(ui_badge(
                                slot_template.replace("{number}", &(slot_num + 1).to_string()),
                                BadgeVariant::Default,
                            ))
                            .child(when(
                                move || is_forged,
                                move || ui_badge(forged_label.clone(), BadgeVariant::Accent),
                            )),
                    )
                    // Item Name & ID
                    .child(
                        view()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                text(display_name)
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(if is_empty {
                                        colors::TEXT_MUTED
                                    } else {
                                        colors::TEXT_PRIMARY
                                    }),
                            )
                            // A raw item id is an implementation value, not something a player
                            // reads: the localized name already identifies the item, and the id
                            // beside every card only adds noise. Only an unnamed item keeps its
                            // hex identity, so nothing looks resolved that is not.
                            .child(when(
                                move || is_empty || name_is_unresolved,
                                move || {
                                    text(if is_empty {
                                        "--".to_string()
                                    } else {
                                        item_label.replace("{id}", &format!("{item_id:#010x}"))
                                    })
                                    .text_xs()
                                    .text_color(colors::TEXT_MUTED)
                                },
                            )),
                    )
            })),
    )
}
