//! Reusable Text & Search Input Component.

use nsh_base::input;
use nsh_core::prelude::*;

use crate::theme::colors;

pub fn search_input_box(
    placeholder_text: impl Into<String>,
    val_signal: Signal<String>,
) -> impl IntoElement {
    let ph: String = placeholder_text.into();
    view()
        .flex_row()
        .items_center()
        .w(px(260.0))
        .px(px(10.0))
        .py(px(5.0))
        .bg(colors::BG_INPUT)
        .rounded_md()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .gap(px(6.0))
        .child(
            text("⌕")
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(colors::TEXT_MUTED),
        )
        .child(
            input()
                .flex_1()
                .placeholder(ph)
                .text_sm()
                .text_color(colors::TEXT_PRIMARY)
                .value(move || val_signal.get())
                .on_change(move |new_val: &str| val_signal.set(new_val.to_string())),
        )
}
