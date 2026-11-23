//! Native modal editors and platform-ordered confirmations.

use nsh_core::prelude::*;

use crate::theme::colors;

/// A modal editor with native focus containment and Escape dismissal.
pub fn editor_dialog(
    title: impl IntoReactive<SharedString> + 'static,
    on_cancel: impl Fn() + 'static,
) -> nsh_core::element::Modal {
    nsh_base::dialog()
        .label(title)
        .close_on_escape(true)
        .close_on_backdrop_press(false)
        .close_on_swipe(false)
        .on_cancel(move |_: &()| on_cancel())
        .editor_shell(0.65)
}

/// Form content shares the native modal lifecycle and caller-owned cancellation.
pub fn form_dialog(
    title: impl IntoReactive<SharedString> + 'static,
    on_cancel: impl Fn() + 'static,
) -> nsh_core::element::Modal {
    editor_dialog(title, on_cancel)
}

/// Confirmation semantics determine the native result button's role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogVariant {
    Danger,
    Warning,
    Info,
}

/// Localized copy consumed at the moment a confirmation opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmDialogProps {
    pub title: String,
    pub message: String,
    pub variant: DialogVariant,
    pub confirm_text: String,
    pub cancel_text: String,
}

/// Accepts static copy or a current-state projection for a native confirmation.
pub trait ConfirmDialogPropsProvider: 'static {
    fn get_props(&self) -> ConfirmDialogProps;
}

impl ConfirmDialogPropsProvider for ConfirmDialogProps {
    fn get_props(&self) -> ConfirmDialogProps {
        self.clone()
    }
}

impl<Provider: Fn() -> ConfirmDialogProps + 'static> ConfirmDialogPropsProvider for Provider {
    fn get_props(&self) -> ConfirmDialogProps {
        self()
    }
}

impl ConfirmDialogProps {
    /// Standard confirmation copy: one result verb and a shared cancel label.
    pub fn localized(
        title: String,
        message: String,
        variant: DialogVariant,
        confirm_text: String,
        text: impl Fn(&str) -> String,
    ) -> Self {
        Self {
            title,
            message,
            variant,
            confirm_text,
            cancel_text: text("action.cancel"),
        }
    }
}

/// Shared native modal chrome, applied in place so callers keep their own composition.
pub trait ModalChrome: Sized {
    /// Reduced-motion-aware fade, centering, inset and one backdrop opacity.
    fn editor_shell(self, backdrop_opacity: f32) -> Self;
}

impl ModalChrome for nsh_core::element::Modal {
    fn editor_shell(self, backdrop_opacity: f32) -> Self {
        self.animation(|| {
            if reduce_motion() {
                ModalAnimation::None
            } else {
                ModalAnimation::Fade
            }
        })
        .flex_1()
        .items_center()
        .justify_center()
        .p(px(16.0))
        .bg(colors::BACKDROP.opacity(backdrop_opacity))
    }
}

/// Opens one platform confirmation; the owning action supplies the current identity and result.
pub fn confirm_dialog(
    open: Signal<bool>,
    props: impl ConfirmDialogPropsProvider,
    on_confirm: impl Fn() + 'static,
    on_cancel: impl Fn() + 'static,
) -> View {
    super::alert_dialog::ui_alert_dialog(open, props, on_confirm, on_cancel)
}
