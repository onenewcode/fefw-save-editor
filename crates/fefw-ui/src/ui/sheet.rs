//! Right-edge inspectors with native dismissal and reduced-motion-aware transitions.

use std::rc::Rc;

use nsh_base::{SheetEvent, sheet, theme};
use nsh_core::prelude::*;

use crate::ui::{icon_close, ui_icon_button};

/// Renders an owner-controlled inspector. Its content owns any internal scrolling.
pub fn ui_sheet(
    open: Signal<bool>,
    title: impl IntoReactive<SharedString> + 'static,
    close_label: impl IntoReactive<SharedString> + 'static,
    content: impl IntoElement + 'static,
    on_close: impl Fn() + 'static,
) -> impl IntoElement {
    let title: Prop<SharedString> = title.into_reactive().into();
    let close_label: Prop<SharedString> = close_label.into_reactive().into();
    let dismiss = Rc::new(move || {
        open.set(false);
        on_close();
    });
    let content_ref = element_ref();
    let content_focused = signal(false);
    content_ref.on_focus_in(move || content_focused.set(true));
    content_ref.on_focus_out(move || content_focused.set(false));
    effect({
        let dismiss = Rc::clone(&dismiss);
        move || {
            if open.get() && content_focused.get() {
                let dismiss = Rc::clone(&dismiss);
                on_key_with(
                    "escape",
                    KeyOptions {
                        when: nsh_core::keymap::When::Always,
                        over_focused: true,
                        ..KeyOptions::default()
                    },
                    move |_| dismiss(),
                );
            }
        }
    });
    let close = Rc::clone(&dismiss);
    sheet()
        .open(move || Some(open.get()))
        .accessibility_label(move || Some(title.get()))
        .side(Placement::Right)
        .close_on_escape(true)
        .close_on_backdrop_press(true)
        .close_on_swipe(false)
        .backdrop_class("bg-background/60")
        .popup_style(|style| {
            style
                .w(move || {
                    px(if window().width.0 < 920.0 {
                        340.0
                    } else if window().width.0 < 1160.0 {
                        360.0
                    } else {
                        420.0
                    })
                })
                .max_w(relative(1.0))
                .bg(move || theme().popover)
                .rounded(move || px(theme().number("radius-overlay").unwrap_or(10.0)))
                .border_l(px(1.0))
                .border_color(move || theme().border)
                .shadow_lg()
        })
        .on_open_change(move |event: &SheetEvent| {
            if matches!(event, SheetEvent::OpenChange(false, _)) {
                dismiss();
            }
        })
        .child(
            view()
                .test_id("inspector-sheet")
                .element_ref(&content_ref)
                .role(AccessibilityRole::Dialog)
                .label(move || title.get())
                .flex_col()
                .h_full()
                .min_h(px(0.0))
                .text_color(move || theme().popover_foreground)
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .p_3()
                        .border_b(px(1.0))
                        .border_color(move || theme().border)
                        .child(
                            text(move || title.get())
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD),
                        )
                        .child(
                            view()
                                .test_id("inspector-sheet-close")
                                .child(ui_icon_button(
                                    move || close_label.get(),
                                    icon_close(16.0),
                                    move || close(),
                                )),
                        ),
                )
                .child(
                    view()
                        .flex_1()
                        .min_h(px(0.0))
                        .min_w(px(0.0))
                        .p_3()
                        .child(content),
                ),
        )
}
