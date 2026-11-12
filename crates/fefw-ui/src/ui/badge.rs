//! Semantic Status & Tag Badge Component.

use nsh_core::prelude::*;

use crate::theme::colors;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeVariant {
    Default,
    Success,
    Warning,
    Danger,
    Info,
    Accent,
}

pub fn ui_badge(label: impl Into<String> + 'static, variant: BadgeVariant) -> impl IntoElement {
    let lbl = label.into();
    let (bg_col, text_col) = match variant {
        BadgeVariant::Default => (colors::BG_CARD_SUBTLE, colors::TEXT_SECONDARY),
        BadgeVariant::Success => (colors::BG_CARD_SUBTLE, colors::STATUS_SUCCESS),
        BadgeVariant::Warning => (colors::BG_CARD_SUBTLE, colors::STATUS_WARNING),
        BadgeVariant::Danger => (colors::BG_CARD_SUBTLE, colors::STATUS_ERROR),
        BadgeVariant::Info => (colors::BG_CARD_SUBTLE, colors::STATUS_INFO),
        BadgeVariant::Accent => (colors::BG_CARD_SUBTLE, colors::ACCENT_GOLD),
    };

    view()
        .px(px(6.0))
        .py(px(2.0))
        .rounded_sm()
        .bg(bg_col)
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .child(
            text(lbl)
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(text_col),
        )
}
