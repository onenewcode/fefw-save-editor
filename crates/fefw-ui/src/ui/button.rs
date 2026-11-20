//! Styled Button Component for FEFW Save Editor UI Design System.

use nsh_base::{ButtonElement, button};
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
        .child(button_label(label, variant, size))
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
        .child(button_label(label, variant, size))
}

fn button_label(
    label: impl IntoReactive<SharedString> + 'static,
    variant: ButtonVariant,
    size: ButtonSize,
) -> impl IntoElement {
    let text_col = match variant {
        ButtonVariant::Primary => colors::TEXT_ON_PRIMARY,
        ButtonVariant::Danger => colors::TEXT_ON_DANGER,
        ButtonVariant::Secondary => colors::TEXT_PRIMARY,
        ButtonVariant::Ghost => colors::TEXT_SECONDARY,
        ButtonVariant::DangerGhost => colors::TEXT_DANGER,
    };
    if size == ButtonSize::Sm {
        text(label)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(text_col)
            .text_center()
    } else {
        text(label)
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(text_col)
            .text_center()
    }
}

fn button_chrome(variant: ButtonVariant, size: ButtonSize) -> ButtonElement {
    let (px_val, py_val) = match size {
        ButtonSize::Sm => (px(8.0), px(3.0)),
        ButtonSize::Md => (px(12.0), px(6.0)),
        ButtonSize::Lg => (px(18.0), px(10.0)),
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
        ButtonVariant::DangerGhost => colors::BG_BTN_DANGER_GHOST_ACTIVE,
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
                ButtonVariant::DangerGhost => colors::BG_BTN_DANGER_GHOST_HOVER,
            })
        })
        .active(move |s| {
            let mut s = s.bg(bg_active);
            if !reduce_motion() {
                s = s.scale(motion::SCALE_PRESS);
            }
            s
        })
        .focus_visible(|s| s.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .disabled_style(|s| s.opacity(0.5))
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
        .bg(colors::BG_HEADER)
        .hover(|style| style.bg(colors::BG_BTN_GHOST_HOVER))
        .active(|style| {
            let mut s = style.bg(colors::BG_BTN_GHOST_HOVER);
            if !reduce_motion() {
                s = s.scale(motion::SCALE_ICON_PRESS);
            }
            s
        })
        .focus_visible(|s| s.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .role(AccessibilityRole::Button)
        .accessibility_label(move || Some(accessible_label.get()))
        .on_press(move |_: &()| on_press())
        .child(icon)
}

/// A Ghost icon button kept out of the Tab order. The new-record dialog uses it for the
/// header close so the dialog's keyboard stops stay search -> Cancel -> Add; pointer
/// activation and the Button accessibility role are unchanged (screen readers unverified).
pub fn ui_unfocusable_icon_button(
    accessible_label: impl Into<SharedString> + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    let accessible_label: SharedString = accessible_label.into();
    view()
        .focusable(false)
        .role(AccessibilityRole::Button)
        .label(accessible_label)
        .px(px(8.0))
        .py(px(3.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(colors::TRANSPARENT)
        .bg(colors::BG_HEADER)
        .hover(|style| style.bg(colors::BG_BTN_GHOST_HOVER))
        .active(|style| {
            let mut s = style.bg(colors::BG_BTN_GHOST_HOVER);
            if !reduce_motion() {
                s = s.scale(motion::SCALE_ICON_PRESS);
            }
            s
        })
        .on_press(move |_: &()| on_press())
        .child(
            text("✕")
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::TEXT_SECONDARY),
        )
}

/// A bordered toolbar chip: icon plus label, quiet surface, focus ring, pressed feedback.
/// Returns the button element so callers can attach an `ElementRef` for focus return.
pub fn ui_chip(
    content: impl IntoElement + 'static,
    on_press: impl Fn() + 'static,
) -> ButtonElement {
    button()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .px(px(8.0))
        .py(px(3.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .bg(colors::BG_CARD_SUBTLE)
        .active(|style| style.bg(colors::BG_BTN_PRIMARY_ACTIVE))
        .focus_visible(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .on_press(move |_: &()| on_press())
        .child(content)
}
