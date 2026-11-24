//! Reusable Card & Surface Panel Component.

use nsh_core::prelude::*;

use crate::theme::colors;

pub fn card_panel(
    title: impl Into<String> + 'static,
    subtitle: Option<impl Into<String> + 'static>,
    content: impl IntoElement + 'static,
) -> impl IntoElement {
    let t = title.into();
    let mut header = view()
        .flex_col()
        .gap(px(2.0))
        .pb(px(8.0))
        .border_b(px(1.0))
        .border_color(colors::BORDER_SUBTLE)
        .child(
            text(t)
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(colors::TEXT_HEADING),
        );

    if let Some(sub) = subtitle {
        header = header.child(text(sub.into()).text_xs().text_color(colors::TEXT_MUTED));
    }

    view()
        .flex_col()
        .p(px(14.0))
        .bg(colors::BG_CARD)
        .rounded_lg()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .gap(px(10.0))
        .child(header)
        .child(content)
}

pub fn card_panel_with_action(
    title: impl Into<String> + 'static,
    subtitle: Option<impl Into<String> + 'static>,
    action: impl IntoElement + 'static,
    content: impl IntoElement + 'static,
) -> impl IntoElement {
    let t = title.into();
    let mut title_col = view().flex_col().gap(px(2.0)).child(
        text(t)
            .text_sm()
            .font_weight(FontWeight::BOLD)
            .text_color(colors::TEXT_HEADING),
    );

    if let Some(sub) = subtitle {
        title_col = title_col.child(text(sub.into()).text_xs().text_color(colors::TEXT_MUTED));
    }

    let header = view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .pb(px(8.0))
        .border_b(px(1.0))
        .border_color(colors::BORDER_SUBTLE)
        .child(title_col)
        .child(action);

    view()
        .flex_col()
        .p(px(14.0))
        .bg(colors::BG_CARD)
        .rounded_lg()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .gap(px(10.0))
        .child(header)
        .child(content)
}
