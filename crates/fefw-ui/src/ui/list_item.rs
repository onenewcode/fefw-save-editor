//! Selectable list rows for master lists and pickers.
//!
//! One pressable surface owns the row's border, surface, hover wash, pressed feedback, focus
//! ring, selection state, and accessible name, so every list behaves the same way.

use nsh_base::{ButtonElement, button, theme};
use nsh_core::prelude::*;

use crate::theme::colors;

/// A full-width row that reports selection and runs `on_press`.
///
/// Selection retains its surface and leading indicator independently of hover and press.
pub fn ui_selectable_row(
    is_selected: impl Fn() -> bool + 'static + Copy,
    accessible_label: impl IntoReactive<SharedString> + 'static,
    on_press: impl Fn() + 'static,
    content: impl IntoElement + 'static,
) -> impl IntoElement {
    selectable_row(is_selected, accessible_label, on_press, content).p(px(8.0))
}

/// A selectable table cell surface that uses its parent's fixed row height and insets.
pub fn ui_dense_selectable_row(
    is_selected: impl Fn() -> bool + 'static + Copy,
    accessible_label: impl IntoReactive<SharedString> + 'static,
    on_press: impl Fn() + 'static,
    content: impl IntoElement + 'static,
) -> impl IntoElement {
    selectable_row(is_selected, accessible_label, on_press, content)
        .h_full()
        .p(px(0.0))
}

fn selectable_row(
    is_selected: impl Fn() -> bool + 'static + Copy,
    accessible_label: impl IntoReactive<SharedString> + 'static,
    on_press: impl Fn() + 'static,
    content: impl IntoElement + 'static,
) -> ButtonElement {
    let accessible_label: Prop<SharedString> = accessible_label.into_reactive().into();
    button()
        .w_full()
        .min_w(px(0.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(colors::TRANSPARENT)
        .bg(move || {
            if is_selected() {
                theme().sidebar_accent
            } else {
                colors::TRANSPARENT
            }
        })
        .hover(move |style| {
            style.bg(move || {
                if is_selected() {
                    theme().sidebar_accent
                } else {
                    theme().accent
                }
            })
        })
        .active(|style| {
            style.bg(move || {
                theme()
                    .color("accent-active")
                    .unwrap_or(colors::BG_BTN_GHOST_ACTIVE)
            })
        })
        .focus_visible(|style| style.outline(px(2.0)).outline_color(move || theme().ring))
        .accessibility_label(move || Some(accessible_label.get()))
        .selected(is_selected)
        .on_press(move |_: &()| on_press())
        .child(view().w_full().min_w(px(0.0)).child(content))
        .child(
            view()
                .absolute()
                .left(px(0.0))
                .top(px(6.0))
                .bottom(px(6.0))
                .w(px(2.0))
                .rounded_sm()
                .bg(move || {
                    if is_selected() {
                        theme().primary
                    } else {
                        colors::TRANSPARENT
                    }
                }),
        )
}
