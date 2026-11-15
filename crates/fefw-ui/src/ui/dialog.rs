//! Accessible modal confirmation dialog for destructive and guarded actions.
//!
//! Follows NSH Design Guides:
//! - High-contrast modal backdrop (rgba(0, 0, 0, 0.65))
//! - Clear semantic hierarchy: Danger (destructive) vs Warning (advisory)
//! - Explicit confirmation flow preventing accidental data loss

use nsh_core::prelude::*;

use crate::theme::colors;
use crate::ui::{BadgeVariant, ButtonSize, ButtonVariant, ui_badge, ui_button};

/// A native short-form editor whose owner decides every dismissal.
pub fn editor_dialog(
    title: impl IntoReactive<SharedString> + 'static,
    on_cancel: impl Fn() + 'static,
) -> nsh_core::element::Modal {
    nsh_base::dialog()
        .label(title)
        .close_on_escape(false)
        .close_on_backdrop_press(false)
        .close_on_swipe(false)
        .on_cancel(move |_: &()| on_cancel())
        .animation(|| {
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
        .bg(colors::BG_APP)
}

/// Semantic category of the confirmation dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum DialogVariant {
    Danger,
    Warning,
    Info,
}

/// Configuration options for [`confirm_dialog`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub struct ConfirmDialogProps {
    pub title: String,
    pub message: String,
    pub variant: DialogVariant,
    pub badge_text: String,
    pub confirm_text: String,
    pub cancel_text: String,
}

/// Trait allowing either static props or dynamic closures for confirmation dialogs.
pub trait ConfirmDialogPropsProvider: 'static {
    fn get_props(&self) -> ConfirmDialogProps;
}

impl ConfirmDialogPropsProvider for ConfirmDialogProps {
    fn get_props(&self) -> ConfirmDialogProps {
        self.clone()
    }
}

impl<F: Fn() -> ConfirmDialogProps + 'static> ConfirmDialogPropsProvider for F {
    fn get_props(&self) -> ConfirmDialogProps {
        self()
    }
}

/// Renders a modal confirmation dialog over the active viewport.
#[allow(dead_code)]
pub fn confirm_dialog(
    is_open: Signal<bool>,
    props: impl ConfirmDialogPropsProvider,
    on_confirm: impl Fn() + 'static,
    on_cancel: impl Fn() + 'static,
) -> impl IntoElement {
    let confirm_cb = std::rc::Rc::new(on_confirm);
    let cancel_cb = std::rc::Rc::new(on_cancel);
    let provider = std::rc::Rc::new(props);
    let cancel_button = element_ref();

    when(move || is_open.get(), {
        let provider = provider.clone();
        move || {
            let props = provider.get_props();
            let (badge_variant, primary_btn_variant) = match props.variant {
                DialogVariant::Danger => (BadgeVariant::Danger, ButtonVariant::Danger),
                DialogVariant::Warning => (BadgeVariant::Warning, ButtonVariant::Primary),
                DialogVariant::Info => (BadgeVariant::Info, ButtonVariant::Primary),
            };
            let cancel_action = {
                let cb = cancel_cb.clone();
                move || {
                    is_open.set(false);
                    cb();
                }
            };
            let confirm_action = {
                let cb = confirm_cb.clone();
                move || {
                    is_open.set(false);
                    cb();
                }
            };

            let dismissed = cancel_action.clone();
            nsh_base::dialog()
                .label(props.title.clone())
                .close_on_escape(true)
                .close_on_backdrop_press(true)
                .close_on_swipe(false)
                .on_cancel(move |_: &()| dismissed())
                .on_open(move |_: &()| cancel_button.focus())
                .flex_1()
                .bg(colors::BACKDROP.opacity(0.65))
                .flex_col()
                .items_center()
                .justify_center()
                .p(px(16.0))
                .child(
                    view()
                        .flex_col()
                        .w(px(440.0))
                        .p(px(20.0))
                        .bg(colors::BG_CARD)
                        .rounded_lg()
                        .border(px(1.0))
                        .border_color(colors::BORDER_DEFAULT)
                        .gap(px(16.0))
                        // Header: Title + Badge
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            text(props.title.clone())
                                                .text_base()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(colors::TEXT_HEADING),
                                        )
                                        .child(ui_badge(props.badge_text.clone(), badge_variant)),
                                )
                                .child(
                                    ui_button(
                                        "✕",
                                        ButtonVariant::Ghost,
                                        ButtonSize::Sm,
                                        cancel_action.clone(),
                                    )
                                    .accessibility_label(props.cancel_text.clone()),
                                ),
                        )
                        // Body: Message description
                        .child(
                            text(props.message.clone())
                                .text_sm()
                                .text_color(colors::TEXT_SECONDARY),
                        )
                        // Footer: Action buttons
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_end()
                                .gap(px(8.0))
                                .child(
                                    ui_button(
                                        props.cancel_text.clone(),
                                        ButtonVariant::Secondary,
                                        ButtonSize::Md,
                                        cancel_action,
                                    )
                                    .element_ref(&cancel_button),
                                )
                                .child(ui_button(
                                    props.confirm_text.clone(),
                                    primary_btn_variant,
                                    ButtonSize::Md,
                                    confirm_action,
                                )),
                        ),
                )
        }
    })
}
