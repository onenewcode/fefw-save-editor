//! Native roving tabs with a reduced-motion-aware brass selection indicator.

use nsh_base::{TabElement, TabsElement, tab, tabs, theme};
use nsh_core::prelude::*;

/// Builds a one-row tab list whose native indicator follows the selected tab.
pub fn ui_tabs() -> TabsElement {
    tabs()
        .flex_row()
        .w_full()
        .min_w(px(0.0))
        .indicator_class("bottom-0 h-[2px] bg-primary")
        .border_b(px(1.0))
        .border_color(move || theme().border)
}

/// Builds one tab; its owner controls selection and the associated content.
pub fn ui_tab(
    label: impl IntoReactive<SharedString> + 'static,
    selected: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> TabElement {
    tab()
        .selected(selected)
        .on_press(move |_: &()| on_press())
        .flex_1()
        .min_w(px(0.0))
        .px_2()
        .py_1p5()
        .items_center()
        .justify_center()
        .hover(|style| style.bg(move || theme().accent))
        .active(|style| style.bg(move || theme().sidebar_accent))
        .focus_visible(|style| style.outline(px(2.0)).outline_color(move || theme().ring))
        .child(
            text(label)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if selected() {
                        theme().foreground
                    } else {
                        theme().muted_foreground
                    }
                }),
        )
}
