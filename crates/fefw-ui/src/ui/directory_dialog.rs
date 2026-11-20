//! Accessible in-app path entry: the folder chooser's fallback where the platform has no
//! file dialogs.

use std::rc::Rc;

use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, text_input, ui_button};

/// Localized copy for a [`directory_dialog`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryDialogProps {
    pub title: String,
    pub description: String,
    pub path_label: String,
    pub placeholder: String,
    pub confirm_text: String,
    pub cancel_text: String,
}

/// Renders a path-entry dialog with explicit confirmation and cancellation.
pub fn directory_dialog(
    open: Signal<bool>,
    path: Signal<String>,
    error: Signal<Option<String>>,
    props: impl Fn() -> DirectoryDialogProps + 'static,
    on_confirm: impl Fn() + 'static,
    on_cancel: impl Fn() + 'static,
) -> impl IntoElement {
    let props = Rc::new(props);
    let confirm = Rc::new(on_confirm);
    let cancel = Rc::new(on_cancel);
    let path_input = element_ref();

    when(
        move || open.get(),
        move || {
            let props = (*props)();
            let confirm_action = {
                let callback = confirm.clone();
                move || callback()
            };
            let cancel_action = {
                let callback = cancel.clone();
                move || callback()
            };
            let cancel_on_escape = cancel_action.clone();
            let cancel_for_escape = cancel_action.clone();
            // The app-level Escape hook consumes Escape for numeric drafts; this newer
            // binding is the single close path, with the native default disabled.
            on_key_with(
                "escape",
                KeyOptions {
                    when: When::Always,
                    pass_through: false,
                    ..KeyOptions::default()
                },
                move |_| cancel_for_escape(),
            );

            nsh_base::dialog()
                .label(props.title.clone())
                .close_on_escape(false)
                .close_on_backdrop_press(false)
                .close_on_swipe(false)
                .on_cancel(move |_: &()| cancel_on_escape())
                .on_open(move |_: &()| path_input.focus())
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
                .bg(colors::BACKDROP.opacity(0.65))
                .child(
                    view()
                        .flex_col()
                        .w_full()
                        .max_w(px(520.0))
                        .p(px(20.0))
                        .gap(px(14.0))
                        .rounded_lg()
                        .border(px(1.0))
                        .border_color(colors::BORDER_DEFAULT)
                        .bg(colors::BG_CARD)
                        .child(
                            text(props.title)
                                .text_base()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(props.description)
                                .text_sm()
                                .text_color(colors::TEXT_MUTED),
                        )
                        .child(
                            text_input(props.path_label, props.placeholder, path)
                                .element_ref(&path_input)
                                .on_submit({
                                    let callback = confirm_action.clone();
                                    move |_: &str| callback()
                                }),
                        )
                        .child(when(
                            move || error.get().is_some(),
                            move || {
                                text(error.get().unwrap_or_default())
                                    .text_xs()
                                    .text_color(colors::TEXT_DANGER)
                            },
                        ))
                        .child(
                            view()
                                .flex_row()
                                .justify_end()
                                .gap(px(8.0))
                                .child(ui_button(
                                    props.cancel_text,
                                    ButtonVariant::Secondary,
                                    ButtonSize::Md,
                                    cancel_action,
                                ))
                                .child(ui_button(
                                    props.confirm_text,
                                    ButtonVariant::Primary,
                                    ButtonSize::Md,
                                    confirm_action,
                                )),
                        ),
                )
        },
    )
}
