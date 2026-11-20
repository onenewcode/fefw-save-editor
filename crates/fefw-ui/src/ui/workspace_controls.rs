//! Compact workspace commands, navigation and the native save-slot selector.

use nsh_base::{ButtonElement, SelectEntry, SelectItem, SelectValue, button, select};
use nsh_core::prelude::*;

use crate::theme::{colors, motion};

/// A quiet 32pt command whose content and accessible name are supplied by its owner.
pub fn workspace_command(
    content: impl IntoElement + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    button()
        .flex_row()
        .items_center()
        .justify_center()
        .gap_2()
        .h(px(32.0))
        .px_2()
        .rounded_md()
        .bg(colors::TRANSPARENT)
        .text_color(colors::TEXT_SECONDARY)
        .transition_colors()
        .duration(move || {
            if reduce_motion() {
                0.0
            } else {
                motion::DUR_INSTANT
            }
        })
        .hover(|s| s.bg(colors::BG_BTN_GHOST_HOVER))
        .active(|s| {
            let s = s.bg(colors::BG_BTN_SECONDARY_ACTIVE);
            if reduce_motion() {
                s
            } else {
                s.scale(motion::SCALE_PRESS)
            }
        })
        .focus_visible(|s| s.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .disabled_style(|s| s.opacity(0.5))
        .on_press(move |_: &()| on_press())
        .child(content)
}

/// A selected workspace destination, distinct from a filled primary command.
pub fn workspace_destination(
    label: impl IntoReactive<SharedString> + 'static,
    selected: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    workspace_command(
        text(label)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors::TEXT_PRIMARY),
        on_press,
    )
    .bg(move || {
        if selected() {
            colors::BG_BTN_SECONDARY
        } else {
            colors::TRANSPARENT
        }
    })
    .hover(move |s| {
        if selected() {
            s
        } else {
            s.bg(colors::BG_BTN_GHOST_HOVER)
        }
    })
    .selected(selected)
}

/// A square, named command for familiar toolbar icons.
pub fn workspace_icon_button(
    label: impl Fn() -> Option<SharedString> + 'static,
    icon: impl IntoElement + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    workspace_command(icon, on_press)
        .w(px(32.0))
        .accessibility_label(label)
}

/// A native single-select with a styled trigger, popup and option states.
pub fn workspace_slot_select(
    label: impl Fn() -> Option<SharedString> + 'static,
    items: impl Fn() -> Vec<SelectItem> + 'static,
    value: impl Fn() -> Option<SharedString> + 'static,
    content: impl IntoElement + 'static,
    disabled: impl Fn() -> bool + 'static,
    on_change: impl Fn(&Option<SharedString>) + 'static,
) -> impl IntoElement {
    select()
        .disabled(disabled)
        .items(items)
        .value(move || SelectValue::Controlled(value()))
        .accessibility_label(label)
        .offset(px(4.0))
        .margin(px(8.0))
        .popup_style(|s| {
            s.min_w(px(220.0))
                .p_1()
                .rounded_md()
                .border_1()
                .border_color(colors::BORDER_DEFAULT)
                .bg(colors::BG_CARD)
                .shadow_md()
        })
        .item_style(|s| {
            s.px_3()
                .py_2()
                .rounded_sm()
                .text_color(colors::TEXT_PRIMARY)
                .selected(|s| s.bg(colors::BG_BTN_SECONDARY))
        })
        .item_class("focus:bg-muted")
        .render_item(|entry: &SelectEntry| text(entry.title.clone()).text_sm())
        .trigger(
            view()
                .h(px(32.0))
                .min_w(px(0.0))
                .px_3()
                .flex_row()
                .items_center()
                .gap_2()
                .rounded_md()
                .border_1()
                .border_color(colors::BORDER_DEFAULT)
                .bg(colors::BG_INPUT)
                .hover(|s| s.bg(colors::BG_BTN_GHOST_HOVER))
                .active(|s| s.bg(colors::BG_BTN_SECONDARY_ACTIVE))
                .focus_visible(|s| s.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
                .transition_colors()
                .duration(move || {
                    if reduce_motion() {
                        0.0
                    } else {
                        motion::DUR_INSTANT
                    }
                })
                .child(content),
        )
        .on_change(on_change)
}

/// A compact native tooltip for command scope, shortcuts and truncated identifiers.
pub fn workspace_tooltip(label: impl Fn() -> String + 'static) -> nsh_base::TooltipElement {
    nsh_base::tooltip()
        .px_2()
        .py_1()
        .max_w(px(420.0))
        .rounded_md()
        .bg(colors::BG_CARD)
        .border_1()
        .border_color(colors::BORDER_DEFAULT)
        .child(text(label).text_xs().text_color(colors::TEXT_PRIMARY))
}
