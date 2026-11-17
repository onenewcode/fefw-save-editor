//! Selectable list rows for master lists and pickers.
//!
//! One pressable surface owns the row's border, surface, hover wash, pressed feedback, focus
//! ring, selection state, and accessible name, so every list behaves the same way.

use nsh_base::button;
use nsh_core::prelude::*;

use crate::theme::colors;

/// A full-width row that reports selection and runs `on_press`.
///
/// The selected row keeps its stronger border and surface; hovering an unselected row adds the
/// quiet ghost wash, and hovering a selected row changes nothing.
pub fn ui_selectable_row(
    is_selected: impl Fn() -> bool + 'static + Copy,
    accessible_label: SharedString,
    on_press: impl Fn() + 'static,
    content: impl IntoElement + 'static,
) -> impl IntoElement {
    button()
        .w_full()
        .p(px(8.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(move || {
            if is_selected() {
                colors::BORDER_DEFAULT
            } else {
                colors::BORDER_SUBTLE
            }
        })
        .bg(move || {
            if is_selected() {
                colors::BG_CARD_SUBTLE
            } else {
                colors::BG_CARD
            }
        })
        .hover(move |style| {
            if is_selected() {
                style
            } else {
                style.bg(colors::BG_BTN_GHOST_HOVER)
            }
        })
        .active(|style| style.bg(colors::BG_BTN_GHOST_HOVER))
        .focus_visible(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .accessibility_label(accessible_label)
        .selected(is_selected)
        .on_press(move |_: &()| on_press())
        .child(content)
}
