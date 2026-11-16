//! Styled Button Component for FEFW Save Editor UI Design System.

use nsh_base::{ButtonElement, button};
use nsh_core::prelude::*;

use crate::theme::colors;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonVariant {
    Primary,
    Secondary,
    Danger,
    Ghost,
    /// A destructive secondary action: no filled red surface, error-colored text, and a
    /// neutral hover wash. It still opens a confirmation before anything is written.
    DangerGhost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ButtonSize {
    Sm,
    Md,
    Lg,
}

pub fn ui_button(
    label: impl IntoReactive<SharedString> + 'static,
    variant: ButtonVariant,
    size: ButtonSize,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    let (px_val, py_val, is_sm) = match size {
        ButtonSize::Sm => (px(8.0), px(3.0), true),
        ButtonSize::Md => (px(12.0), px(6.0), false),
        ButtonSize::Lg => (px(18.0), px(10.0), false),
    };

    let bg_normal = match variant {
        ButtonVariant::Primary => colors::BG_BTN_PRIMARY,
        ButtonVariant::Secondary => colors::BG_BTN_SECONDARY,
        ButtonVariant::Danger => colors::BG_BTN_DANGER,
        ButtonVariant::Ghost => colors::BG_HEADER,
        ButtonVariant::DangerGhost => colors::TRANSPARENT,
    };

    let bg_active = match variant {
        ButtonVariant::Primary => colors::BG_BTN_PRIMARY_ACTIVE,
        ButtonVariant::Secondary => colors::BG_BTN_SECONDARY_ACTIVE,
        ButtonVariant::Danger => colors::BG_BTN_DANGER_ACTIVE,
        ButtonVariant::Ghost => colors::BG_BTN_GHOST_HOVER,
        ButtonVariant::DangerGhost => colors::BG_BTN_SECONDARY_ACTIVE,
    };

    let text_col = match variant {
        ButtonVariant::Primary => colors::TEXT_ON_PRIMARY,
        ButtonVariant::Danger => colors::TEXT_ON_DANGER,
        ButtonVariant::Secondary => colors::TEXT_PRIMARY,
        ButtonVariant::Ghost => colors::TEXT_SECONDARY,
        ButtonVariant::DangerGhost => colors::TEXT_DANGER,
    };

    let txt = if is_sm {
        text(label)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(text_col)
    } else {
        text(label)
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(text_col)
    };

    button()
        .px(px_val)
        .py(py_val)
        .rounded_md()
        .border(px(1.0))
        .border_color(match variant {
            ButtonVariant::Primary => colors::BG_BTN_PRIMARY_HOVER,
            ButtonVariant::Danger => colors::BG_BTN_DANGER_HOVER,
            ButtonVariant::Ghost | ButtonVariant::DangerGhost => colors::TRANSPARENT,
            _ => colors::BORDER_DEFAULT,
        })
        .bg(bg_normal)
        .hover(move |style| {
            style.bg(match variant {
                ButtonVariant::Primary => colors::BG_BTN_PRIMARY_HOVER,
                ButtonVariant::Secondary => colors::BG_BTN_SECONDARY_HOVER,
                ButtonVariant::Danger => colors::BG_BTN_DANGER_HOVER,
                ButtonVariant::Ghost => colors::BG_BTN_GHOST_HOVER,
                ButtonVariant::DangerGhost => colors::BG_BTN_SECONDARY_HOVER,
            })
        })
        .active(move |s| s.bg(bg_active))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .disabled_style(|s| s.opacity(0.5))
        .on_press(move |_: &()| on_press())
        .child(txt)
}
