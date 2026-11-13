//! Segmented control and selectable option components following NSH Design Guides.
//!
//! Follows NSH Design Guides & Impeccable Design Standards:
//! - Persistent selection state with elevated surface and subtle border
//! - Transparent rest state against subtle container surface
//! - Avoids misusing focus ring (`BORDER_FOCUS`) for selection state
//! - Fluid hover and active feedback

use nsh_core::prelude::*;

use crate::theme::colors;

/// Container wrapper for segmented control groups.
pub fn segmented_container() -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(4.0))
        .p(px(3.0))
        .rounded_md()
        .bg(colors::BG_CARD_SUBTLE)
        .border(px(1.0))
        .border_color(colors::BORDER_SUBTLE)
}

/// A single segment item inside a segmented control.
pub fn segmented_item(
    is_selected: impl Fn() -> bool + 'static + Copy,
    content: impl IntoElement + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .flex_1()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(6.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(move || {
            if is_selected() {
                colors::BORDER_DEFAULT
            } else {
                colors::TRANSPARENT
            }
        })
        .bg(move || {
            if is_selected() {
                colors::BG_CARD
            } else {
                colors::TRANSPARENT
            }
        })
        .active(|s| s.bg(colors::BG_BTN_PRIMARY_ACTIVE))
        .child(content)
        .on_press(move |_: &()| on_press())
}
