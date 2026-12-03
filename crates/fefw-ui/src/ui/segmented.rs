//! Segmented control and selectable option components following NSH Design Guides.
//!
//! Follows NSH Design Guides & Impeccable Design Standards:
//! - The chosen option carries the app's filled selection (same `BG_BTN_ACTIVE` as the
//!   workspace tabs), so selection is legible at rest in both appearances instead of a
//!   faint outline that reads like an input boundary.
//! - Transparent rest state against a recessed track; hover stays quieter than selection.
//! - Avoids misusing focus ring (`BORDER_FOCUS`) for selection state
//! - Fluid hover, pressed scale, and a 120ms color transition (instant under reduced motion)

use nsh_base::{RadioGroupElement, button, radio, radio_group};
use nsh_core::prelude::*;

use crate::theme::{colors, motion};

/// Container wrapper for segmented control groups.
pub fn segmented_container() -> View {
    segmented_track(view())
}

/// A segmented radio group with native arrow navigation and one Tab stop.
pub fn segmented_radio_group() -> RadioGroupElement {
    segmented_track(radio_group())
}

fn segmented_track<E: Styled>(element: E) -> E {
    element
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(4.0))
        .p(px(3.0))
        .rounded_md()
        .bg(colors::BG_CONTROL_TRACK)
        .border(px(1.0))
        .border_color(colors::BORDER_SUBTLE)
}

/// A single segment item inside a segmented control.
pub fn segmented_item(
    is_selected: impl Fn() -> bool + 'static + Copy,
    content: impl IntoElement + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    segment_chrome(button(), is_selected)
        .flex_none()
        .selected(is_selected)
        .role(AccessibilityRole::Radio)
        .child(content)
        .on_press(move |_: &()| on_press())
}

/// A styled native radio; its group owns arrow navigation and checked semantics.
pub fn segmented_radio(
    is_selected: impl Fn() -> bool + 'static + Copy,
    content: impl IntoElement + 'static,
    on_select: impl Fn() + 'static,
) -> impl IntoElement {
    segmented_radio_with_variant(
        is_selected,
        SegmentedRadioVariant::Filled,
        content,
        on_select,
    )
}

/// How the selected segment reads at rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SegmentedRadioVariant {
    /// The filled primary selection used by navigation-like controls.
    #[default]
    Filled,
    /// A raised neutral surface for a preference choice that is not a primary action.
    Surface,
}

/// A styled native radio with the selected state's surface chosen by the caller.
pub fn segmented_radio_with_variant(
    is_selected: impl Fn() -> bool + 'static + Copy,
    variant: SegmentedRadioVariant,
    content: impl IntoElement + 'static,
    on_select: impl Fn() + 'static,
) -> impl IntoElement {
    segment_chrome(radio().checked(is_selected), is_selected)
        .flex_1()
        .on_change(move |_: &bool| on_select())
        .child(view().flex_1().min_w(px(0.0)).child(content))
        .style_when(
            move || matches!(variant, SegmentedRadioVariant::Surface) && is_selected(),
            |style| style.border_color(colors::BORDER_DEFAULT).shadow_sm(),
        )
        .bg(move || {
            if is_selected() {
                segment_background(variant)
            } else {
                colors::TRANSPARENT
            }
        })
        .hover(move |style| {
            style.bg(move || {
                if is_selected() {
                    segment_background(variant)
                } else {
                    colors::BG_CONTROL_HOVER
                }
            })
        })
        .active(move |style| {
            style.bg(move || {
                if is_selected() {
                    segment_active_background(variant)
                } else {
                    colors::BG_CONTROL_HOVER
                }
            })
        })
}

fn segment_background(variant: SegmentedRadioVariant) -> nsh_core::element::AdaptiveColor {
    match variant {
        SegmentedRadioVariant::Filled => colors::BG_BTN_ACTIVE,
        SegmentedRadioVariant::Surface => colors::BG_POPOVER,
    }
}

fn segment_active_background(variant: SegmentedRadioVariant) -> nsh_core::element::AdaptiveColor {
    match variant {
        SegmentedRadioVariant::Filled => colors::BG_BTN_PRIMARY_ACTIVE,
        SegmentedRadioVariant::Surface => colors::BG_POPOVER,
    }
}

fn segment_chrome<E: Styled + ComponentBuilder>(
    element: E,
    is_selected: impl Fn() -> bool + 'static + Copy,
) -> E {
    element
        .min_w(px(0.0))
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(px(10.0))
        .py(px(6.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(colors::TRANSPARENT)
        .bg(move || {
            if is_selected() {
                colors::BG_BTN_ACTIVE
            } else {
                colors::TRANSPARENT
            }
        })
        .transition_colors()
        .duration(move || {
            if reduce_motion() {
                0.0
            } else {
                motion::DUR_INSTANT
            }
        })
        .hover(move |style| {
            style.bg(move || {
                if is_selected() {
                    colors::BG_BTN_ACTIVE
                } else {
                    colors::BG_CONTROL_HOVER
                }
            })
        })
        .active(move |style| {
            style
                .bg(move || {
                    if is_selected() {
                        colors::BG_BTN_PRIMARY_ACTIVE
                    } else {
                        colors::BG_CONTROL_HOVER
                    }
                })
                .scale(move || {
                    if reduce_motion() {
                        1.0
                    } else {
                        motion::SCALE_PRESS
                    }
                })
        })
        .focus_visible(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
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
            style.bg(move || match (variant, is_selected()) {
                (NavPillVariant::Filled, true) => colors::BG_BTN_ACTIVE,
                (NavPillVariant::Surface, true) => colors::BG_CARD,
                (_, false) => colors::BG_BTN_SECONDARY_HOVER,
            })
        })
        .active(move |style| {
            style.bg(move || match (variant, is_selected()) {
                (NavPillVariant::Filled, true) => colors::BG_BTN_PRIMARY_ACTIVE,
                _ => colors::BG_BTN_SECONDARY_ACTIVE,
            })
        })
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
        .hover(move |style| {
            style.bg(move || {
                if is_selected() {
                    active_bg
                } else {
                    colors::BG_BTN_SECONDARY_HOVER
                }
            })
        })
        .active(move |style| {
            style.bg(move || {
                if is_selected() {
                    active_bg
                } else {
                    colors::BG_BTN_SECONDARY_ACTIVE
                }
            })
        })
        .role(AccessibilityRole::Radio)
        .selected(is_selected)
        .focus_visible(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .on_press(move |_: &()| on_press())
        .child(
            text(label)
                .text_sm()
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
