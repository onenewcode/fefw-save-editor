//! Accessible in-app path entry: the folder chooser's fallback where the platform has no
//! file dialogs.

use std::rc::Rc;

use nsh_core::prelude::*;

use crate::theme::colors;
use crate::ui::dialog::ModalChrome;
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
    when(
        move || open.get(),
        move || {
            let path_input = element_ref();
            let path_focused = signal(false);
            path_input.on_focus_in(move || path_focused.set(true));
            path_input.on_focus_out(move || path_focused.set(false));
            let cancel_focused = Rc::clone(&cancel);
            effect(move || {
                if path_focused.get() {
                    let cancel_focused = Rc::clone(&cancel_focused);
                    on_key_with(
                        "escape",
                        KeyOptions {
                            when: nsh_core::keymap::When::Always,
                            ..KeyOptions::default()
                        },
                        move |_| cancel_focused(),
                    );
                }
            });
            let provider = Rc::clone(&props);
            let props = computed(move || provider());
            let confirm_action = {
                let callback = confirm.clone();
                move || callback()
            };
            let cancel_action = {
                let callback = cancel.clone();
                move || callback()
            };
            let cancel_on_escape = cancel_action.clone();

            nsh_base::dialog()
                .label(move || props.get().title)
                .close_on_escape(true)
                .close_on_backdrop_press(false)
                .close_on_swipe(false)
                .on_cancel(move |_: &()| cancel_on_escape())
                .on_open(move |_: &()| path_input.focus())
                .editor_shell(0.65)
                .child(
                    view()
                        .flex_col()
                        .w_full()
                        .max_w(px(520.0))
                        .p(px(20.0))
                        .gap(px(14.0))
                        .rounded(move || {
                            px(nsh_base::theme().number("radius-overlay").unwrap_or(10.0))
                        })
                        .border(px(1.0))
                        .border_color(colors::BORDER_DEFAULT)
                        .bg(colors::BG_CARD)
                        .child(
                            text(move || props.get().title)
                                .text_base()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_HEADING),
                        )
                        .child(
                            text(move || props.get().description)
                                .text_sm()
                                .text_color(colors::TEXT_MUTED),
                        )
                        .child(
                            text_input(
                                move || props.get().path_label,
                                move || props.get().placeholder,
                                path,
                            )
                            .element_ref(&path_input)
                            .on_submit({
                                let callback = confirm_action.clone();
                                move |_: &str| callback()
                            }),
                        )
                        .child(when(
                            move || error.get().is_some(),
                            move || {
                                text(move || error.get().unwrap_or_default())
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
                                    move || props.get().cancel_text,
                                    ButtonVariant::Secondary,
                                    ButtonSize::Md,
                                    cancel_action,
                                ))
                                .child(ui_button(
                                    move || props.get().confirm_text,
                                    ButtonVariant::Primary,
                                    ButtonSize::Md,
                                    confirm_action,
                                )),
                        ),
                )
        },
    )
}
