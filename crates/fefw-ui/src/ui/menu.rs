//! Shared native row-action menu and menu-item presentation.

use nsh_base::{MenuElement, MenuItemElement, menu, menu_item, theme};
use nsh_core::prelude::*;

use crate::theme::motion;

/// A native anchored menu; callers supply its named trigger and action items.
pub fn ui_menu() -> MenuElement {
    menu()
        .offset(px(4.0))
        .margin(px(8.0))
        .popup_style(|style| {
            style
                .min_w(px(160.0))
                .p_1()
                .rounded_lg()
                .bg(move || theme().popover)
                .text_color(move || theme().popover_foreground)
                .border_1()
                .border_color(move || theme().border)
                .shadow_md()
                .transition_opacity()
                .duration(move || {
                    if reduce_motion() {
                        0.0
                    } else {
                        motion::DUR_INSTANT
                    }
                })
        })
        .popup_starting_style(|style| {
            style.opacity(move || if reduce_motion() { 1.0_f32 } else { 0.0_f32 })
        })
        .popup_ending_style(|style| {
            style.opacity(move || if reduce_motion() { 1.0_f32 } else { 0.0_f32 })
        })
}

/// A compact menu item with native keyboard, disabled and selection behavior.
pub fn ui_menu_item() -> MenuItemElement {
    menu_item()
        .px_3()
        .py_2()
        .rounded_md()
        .text_sm()
        .text_color(move || theme().foreground)
        .hover(|style| style.bg(move || theme().accent))
        .focus(|style| style.bg(move || theme().accent))
        .active(|style| style.bg(move || theme().sidebar_accent))
        .disabled_style(|style| style.opacity(0.5))
}
