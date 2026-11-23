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

pub trait BadgeVariantProvider: 'static {
    fn get_variant(&self) -> BadgeVariant;
}

impl BadgeVariantProvider for BadgeVariant {
    fn get_variant(&self) -> BadgeVariant {
        *self
    }
}

impl<F: Fn() -> BadgeVariant + 'static> BadgeVariantProvider for F {
    fn get_variant(&self) -> BadgeVariant {
        self()
    }
}

pub fn ui_badge(
    label: impl IntoReactive<SharedString> + 'static,
    variant: impl BadgeVariantProvider,
) -> impl IntoElement {
    let variant = std::rc::Rc::new(variant);
    let text_col = move || match variant.get_variant() {
        BadgeVariant::Default => colors::TEXT_SECONDARY,
        BadgeVariant::Success => colors::STATUS_SUCCESS,
        BadgeVariant::Warning => colors::STATUS_WARNING,
        BadgeVariant::Danger => colors::STATUS_ERROR,
        BadgeVariant::Info => colors::STATUS_INFO,
        BadgeVariant::Accent => colors::ACCENT_GOLD,
    };

    view()
        .px(px(6.0))
        .py(px(2.0))
        .rounded_sm()
        .bg(colors::BG_CARD_SUBTLE)
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .child(
            text(label)
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(text_col),
        )
}
