//! Compact workspace commands, navigation and the native save-slot selector.

use nsh_base::{ButtonElement, SelectEntry, SelectItem, SelectValue, button, select, theme};
use nsh_core::prelude::*;

use crate::theme::{colors, layout, motion};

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
        .h(px(layout::CONTROL_HEIGHT))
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
    icon: impl IntoElement + 'static,
    selected: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    workspace_command(
        view()
            .flex_row()
            .items_center()
            .gap_2()
            .min_w(px(0.0))
            .child(
                view()
                    .flex_none()
                    .text_color(move || {
                        if selected() {
                            colors::TEXT_HEADING
                        } else {
                            colors::TEXT_MUTED
                        }
                    })
                    .child(icon),
            )
            .child(
                text(label)
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::TEXT_PRIMARY)
                    .min_w(px(0.0))
                    .truncate(),
            ),
        on_press,
    )
    .h(px(layout::NAV_ROW_HEIGHT))
    .justify_start()
    .px_2()
    .bg(move || {
        if selected() {
            colors::BG_SELECTION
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
    .active(|style| style.bg(colors::BG_BTN_GHOST_ACTIVE))
    .selected(selected)
    .child(
        view()
            .absolute()
            .left(px(0.0))
            .top_2()
            .bottom_2()
            .w(px(2.0))
            .rounded_sm()
            .bg(move || {
                if selected() {
                    theme().primary
                } else {
                    colors::TRANSPARENT
                }
            }),
    )
}

/// A square, named command for familiar toolbar icons.
pub fn workspace_icon_button(
    label: impl Fn() -> Option<SharedString> + Copy + 'static,
    icon: impl IntoElement + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    workspace_command(icon, on_press)
        .w(px(layout::CONTROL_HEIGHT))
        .accessibility_label(label)
        .child(workspace_tooltip(move || {
            label().map(|label| label.to_string()).unwrap_or_default()
        }))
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
        .cover(Some(false))
        .offset(px(4.0))
        .margin(px(8.0))
        .popup_style(|s| {
            s.p_1()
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
                .selected(|s| s.bg(colors::BG_SELECTION))
        })
        .item_class("focus:bg-muted hover:bg-muted active:bg-selection")
        .render_item(|entry: &SelectEntry| {
            let title = entry.title.clone();
            text(entry.title.clone())
                .text_sm()
                .min_w(px(0.0))
                .truncate()
                .tooltip(workspace_tooltip(move || title.to_string()))
        })
        .trigger(
            view()
                .min_h(px(layout::CONTROL_HEIGHT))
                .min_w(px(0.0))
                .px_3()
                .py_1()
                .flex_row()
                .items_center()
                .gap_2()
                .rounded_md()
                .border_1()
                .border_color(colors::BORDER_DEFAULT)
                .bg(colors::BG_INPUT)
                .hover(|s| s.bg(colors::BG_BTN_GHOST_HOVER))
                .active(|s| s.bg(colors::BG_BTN_SECONDARY_ACTIVE))
                .app_class("aria-expanded:bg-selection")
                .disabled_style(|s| s.bg(colors::BG_INPUT).opacity(0.5))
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

/// A compact native tooltip for command scope and truncated identifiers.
pub fn workspace_tooltip(label: impl Fn() -> String + 'static) -> nsh_base::TooltipElement {
    nsh_base::tooltip()
        .px_2()
        .py_1()
        .max_w(px(420.0))
        .rounded_md()
        .bg(move || theme().popover)
        .border_1()
        .border_color(colors::BORDER_DEFAULT)
        .shadow_md()
        .child(text(label).text_xs().text_color(colors::TEXT_PRIMARY))
}
