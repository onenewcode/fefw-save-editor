//! Styled Button Component for FEFW Save Editor UI Design System.

use nsh_base::{ButtonElement, button, theme};
use nsh_core::prelude::*;

use crate::theme::{colors, motion};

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
    button_chrome(variant, size)
        .on_press(move |_: &()| on_press())
        .child(button_label(label, variant))
}

/// A button whose leading icon precedes its label, for a branded action (the GitHub link)
/// or another action that is easier to recognize by its mark. The icon and label share the
/// button's hover, pressed, focus and disabled states; the caller colors the icon and may
/// append a trailing glyph.
pub fn ui_button_with_icon(
    icon: impl IntoElement + 'static,
    label: impl IntoReactive<SharedString> + 'static,
    variant: ButtonVariant,
    size: ButtonSize,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    button_chrome(variant, size)
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .on_press(move |_: &()| on_press())
        .child(icon)
        .child(button_label(label, variant))
}

fn button_label(
    label: impl IntoReactive<SharedString> + 'static,
    variant: ButtonVariant,
) -> impl IntoElement {
    let text_col = move || button_foreground(variant);
    text(label)
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .text_color(text_col)
        .text_center()
}

fn button_foreground(variant: ButtonVariant) -> AdaptiveColor {
    match variant {
        ButtonVariant::Primary => theme().primary_foreground,
        ButtonVariant::Danger => token("destructive-foreground", colors::TEXT_ON_DANGER),
        ButtonVariant::Secondary => theme().secondary_foreground,
        ButtonVariant::Ghost => theme().muted_foreground,
        ButtonVariant::DangerGhost => theme().destructive,
    }
}

fn button_chrome(variant: ButtonVariant, size: ButtonSize) -> ButtonElement {
    let (px_val, py_val) = match size {
        ButtonSize::Sm => (px(8.0), px(3.0)),
        ButtonSize::Md => (px(12.0), px(6.0)),
        ButtonSize::Lg => (px(18.0), px(10.0)),
    };

    let bg_normal = move || match variant {
        ButtonVariant::Primary => theme().primary,
        ButtonVariant::Secondary => theme().secondary,
        ButtonVariant::Danger => token("destructive-fill", colors::BG_BTN_DANGER),
        ButtonVariant::Ghost | ButtonVariant::DangerGhost => colors::TRANSPARENT,
    };

    let bg_active = move || match variant {
        ButtonVariant::Primary => token("primary-active", colors::BG_BTN_PRIMARY_ACTIVE),
        ButtonVariant::Secondary => token("secondary-active", colors::BG_BTN_SECONDARY_ACTIVE),
        ButtonVariant::Danger => token("destructive-active", colors::BG_BTN_DANGER_ACTIVE),
        ButtonVariant::Ghost => token("accent-active", colors::BG_BTN_GHOST_ACTIVE),
        ButtonVariant::DangerGhost => token(
            "destructive-ghost-active",
            colors::BG_BTN_DANGER_GHOST_ACTIVE,
        ),
    };

    button()
        .px(px_val)
        .py(py_val)
        .rounded_md()
        .border(px(1.0))
        .border_color(move || match variant {
            ButtonVariant::Primary => theme().primary,
            ButtonVariant::Danger => token("destructive-fill", colors::BG_BTN_DANGER),
            ButtonVariant::Ghost | ButtonVariant::DangerGhost => colors::TRANSPARENT,
            _ => theme().input,
        })
        .bg(bg_normal)
        .text_color(move || button_foreground(variant))
        .hover(move |style| {
            style.bg(move || match variant {
                ButtonVariant::Primary => token("primary-hover", colors::BG_BTN_PRIMARY_HOVER),
                ButtonVariant::Secondary => {
                    token("secondary-hover", colors::BG_BTN_SECONDARY_HOVER)
                }
                ButtonVariant::Danger => token("destructive-hover", colors::BG_BTN_DANGER_HOVER),
                ButtonVariant::Ghost => theme().accent,
                ButtonVariant::DangerGhost => {
                    token("destructive-ghost-hover", colors::BG_BTN_DANGER_GHOST_HOVER)
                }
            })
        })
        .active(move |style| {
            style.bg(bg_active).scale(move || {
                if reduce_motion() {
                    1.0
                } else {
                    motion::SCALE_PRESS
                }
            })
        })
        .focus_visible(|style| style.outline(px(2.0)).outline_color(move || theme().ring))
        .disabled_style(move |style| style.bg(bg_normal).scale(1.0).opacity(0.5))
}

fn token(name: &str, fallback: AdaptiveColor) -> AdaptiveColor {
    theme().color(name).unwrap_or(fallback)
}

/// A square Ghost icon button for a header close or another familiar symbol.
///
/// The icon inherits the button's foreground; the caller supplies the drawn asset and the
/// accessible name. The 28pt frame keeps the icon a pointer target while the dialog header
/// stays compact.
pub fn ui_icon_button(
    accessible_label: impl IntoReactive<SharedString> + 'static,
    icon: impl IntoElement + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    let accessible_label: Prop<SharedString> = accessible_label.into_reactive().into();
    button()
        .size(px(28.0))
        .items_center()
        .justify_center()
        .rounded_md()
        .border(px(1.0))
        .border_color(colors::TRANSPARENT)
        .bg(colors::TRANSPARENT)
        .hover(|style| style.bg(move || theme().accent))
        .active(|style| {
            style
                .bg(move || token("accent-active", colors::BG_BTN_GHOST_ACTIVE))
                .scale(move || {
                    if reduce_motion() {
                        1.0
                    } else {
                        motion::SCALE_ICON_PRESS
                    }
                })
        })
        .focus_visible(|style| style.outline(px(2.0)).outline_color(move || theme().ring))
        .disabled_style(|style| style.bg(colors::TRANSPARENT).scale(1.0).opacity(0.5))
        .role(AccessibilityRole::Button)
        .accessibility_label(move || Some(accessible_label.get()))
        .on_press(move |_: &()| on_press())
        .child(icon)
}
