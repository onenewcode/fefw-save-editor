//! Reusable Card & Surface Panel Component.

use nsh_core::prelude::*;

use crate::theme::colors;

/// Groups dense form fields under one heading without adding a second enclosing surface.
pub fn form_section_with_action(
    title: impl IntoReactive<SharedString> + 'static,
    subtitle: impl IntoReactive<SharedString> + 'static,
    action: impl IntoElement + 'static,
    content: impl IntoElement + 'static,
) -> impl IntoElement {
    view()
        .flex_col()
        .min_w(px(0.0))
        .gap_2()
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .pb_2()
                .border_b_1()
                .border_color(colors::BORDER_SUBTLE)
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1()
                        .child(
                            text(title)
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(text(subtitle).text_xs().text_color(colors::TEXT_MUTED)),
                )
                .child(action),
        )
        .child(content)
}

fn card_surface(
    header: impl IntoElement + 'static,
    content: impl IntoElement + 'static,
) -> impl IntoElement {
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

fn card_title_column(
    title: impl IntoReactive<SharedString> + 'static,
    subtitle: Option<impl IntoReactive<SharedString> + 'static>,
) -> impl IntoElement {
    let mut column = view()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .gap(px(2.0))
        .child(
            text(title)
                .text_base()
                .font_weight(FontWeight::BOLD)
                .text_color(colors::TEXT_HEADING),
        );
    if let Some(sub) = subtitle {
        column = column.child(text(sub).text_xs().text_color(colors::TEXT_MUTED));
    }
    column
}

pub fn card_panel(
    title: impl IntoReactive<SharedString> + 'static,
    subtitle: Option<impl IntoReactive<SharedString> + 'static>,
    content: impl IntoElement + 'static,
) -> impl IntoElement {
    card_surface(
        view()
            .flex_col()
            .min_w(px(0.0))
            .gap(px(2.0))
            .pb(px(8.0))
            .border_b(px(1.0))
            .border_color(colors::BORDER_SUBTLE)
            .child(card_title_column(title, subtitle)),
        content,
    )
}

pub fn card_panel_with_action(
    title: impl IntoReactive<SharedString> + 'static,
    subtitle: Option<impl IntoReactive<SharedString> + 'static>,
    action: impl IntoElement + 'static,
    content: impl IntoElement + 'static,
) -> impl IntoElement {
    card_surface(
        view()
            .flex_row()
            .flex_wrap()
            .min_w(px(0.0))
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .pb(px(8.0))
            .border_b(px(1.0))
            .border_color(colors::BORDER_SUBTLE)
            .child(card_title_column(title, subtitle))
            .child(action),
        content,
    )
}
