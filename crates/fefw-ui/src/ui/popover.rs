//! Anchored metadata surface with native dismissal and focus restoration.

use nsh_base::{PopoverElement, popover, theme};
use nsh_core::prelude::*;

use crate::theme::motion;

/// Supplies the common floating surface without changing native popover behavior.
pub fn ui_popover() -> PopoverElement {
    popover()
        .offset(px(4.0))
        .margin(px(8.0))
        .popup_style(|style| {
            style
                .max_w(px(380.0))
                .p_3()
                .gap_2()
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
