//! Segmented control and selectable option components following NSH Design Guides.
//!
//! Follows NSH Design Guides & Impeccable Design Standards:
//! - Persistent selection state with elevated surface and subtle border
//! - Transparent rest state against subtle container surface
//! - Avoids misusing focus ring (`BORDER_FOCUS`) for selection state
//! - Fluid hover and active feedback

use nsh_base::button;
use nsh_core::prelude::*;

use crate::theme::colors;

/// Container wrapper for segmented control groups.
pub fn segmented_container() -> View {
    view()
        .flex_row()
        .flex_wrap()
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
    button()
        .flex_1()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(6.0))
        .min_w(px(72.0))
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
        .hover(|style| style.bg(colors::BG_BTN_SECONDARY_HOVER))
        .active(|s| s.bg(colors::BG_BTN_PRIMARY_ACTIVE))
        .focus_visible(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .selected(is_selected)
        .role(AccessibilityRole::Radio)
        .child(content)
        .on_press(move |_: &()| on_press())
}

/// Surface treatment of a navigation pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavPillVariant {
    /// Quiet pill on a subtle container: the selected item takes the card surface.
    Surface,
    /// Filled pill on the sidebar: the selected item takes the active fill and its content
    /// supplies the contrasting text color.
    Filled,
}

/// A navigation pill for a persistent view switcher.
///
/// `compact` gives every pill an equal share of the row so a narrow window wraps into a
/// stable grid instead of ragged label widths.
pub fn nav_pill(
    is_selected: impl Fn() -> bool + 'static + Copy,
    variant: NavPillVariant,
    compact: bool,
    content: impl IntoElement + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let mut pill = button()
        .flex_row()
        .items_center()
        .justify_center()
        .px(px(10.0))
        .py(px(5.0))
        .rounded_md();
    pill = match variant {
        NavPillVariant::Surface => pill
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
            }),
        NavPillVariant::Filled => pill.bg(move || {
            if is_selected() {
                colors::BG_BTN_ACTIVE
            } else {
                colors::BG_SIDEBAR
            }
        }),
    };
    pill = pill
        .hover(move |style| {
            if is_selected() {
                style
            } else {
                style.bg(colors::BG_BTN_SECONDARY_HOVER)
            }
        })
        .active(|style| style.bg(colors::BG_BTN_PRIMARY_ACTIVE))
        .focus_visible(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .selected(is_selected)
        .on_press(move |_: &()| on_press())
        .child(content);
    if compact {
        pill = pill.flex_1().min_w(px(104.0));
    }
    pill
}

/// A radio chip whose selected state carries a filled color (campaign settings, modes).
pub fn choice_chip(
    label: impl IntoReactive<SharedString> + 'static,
    is_selected: impl Fn() -> bool + 'static + Copy,
    active_bg: nsh_core::element::AdaptiveColor,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .px(px(10.0))
        .py(px(4.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(move || {
            if is_selected() {
                colors::BG_BTN_PRIMARY_HOVER
            } else {
                colors::BORDER_DEFAULT
            }
        })
        .bg(move || {
            if is_selected() {
                active_bg
            } else {
                colors::BG_BTN_SECONDARY
            }
        })
        .active(|style| style.bg(colors::BG_BTN_PRIMARY_ACTIVE))
        .role(AccessibilityRole::Radio)
        .selected(is_selected)
        .focus_visible(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .on_press(move |_: &()| on_press())
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if is_selected() {
                        colors::TEXT_ON_PRIMARY
                    } else {
                        colors::TEXT_SECONDARY
                    }
                }),
        )
}
