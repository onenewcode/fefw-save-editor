//! Reusable Text & Search Input Component.

use nsh_base::{Input, input};
use nsh_core::prelude::*;

use crate::theme::colors;
use crate::ui::icons::icon_search;

fn input_chrome() -> Input {
    input()
        .w_full()
        .rounded_md()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .focus(|s| s.border_color(colors::BORDER_FOCUS))
        .bg(colors::BG_INPUT)
        .text_sm()
        .text_color(colors::TEXT_PRIMARY)
        .caret_color(|| color(colors::TEXT_PRIMARY))
        .selection_color(|| color(colors::BG_BTN_SECONDARY))
}

/// Single-line text editing with the app's shared field treatment.
pub fn text_input(
    label: impl IntoReactive<SharedString> + 'static,
    placeholder: impl IntoReactive<String>,
    value: Signal<String>,
) -> Input {
    input_chrome()
        .label(label)
        .placeholder(placeholder)
        .placeholder_color(|| color(colors::TEXT_MUTED))
        .value(move || value.get())
        .on_change(move |text: &str| value.set(text.to_owned()))
        .p(px(10.0))
}

/// Single-line text editing that also reports each edit to a caller listener, for views that
/// need to track which field the user is typing into without adding a second `on_change`.
pub fn text_input_with_edit(
    label: impl IntoReactive<SharedString> + 'static,
    placeholder: impl IntoReactive<String>,
    value: Signal<String>,
    on_edit: impl Fn(&str) + 'static,
) -> Input {
    input_chrome()
        .label(label)
        .placeholder(placeholder)
        .placeholder_color(|| color(colors::TEXT_MUTED))
        .value(move || value.get())
        .submit_behavior(SubmitBehavior::Submit)
        .on_change(move |text: &str| {
            value.set(text.to_owned());
            on_edit(text);
        })
        .p(px(10.0))
}

/// Single-line editing with an explicit invalid state.  The error border is a binding while the
/// focus ring remains a separate outline, so keyboard focus and validation feedback stay visible
/// at the same time.  The caller owns the raw draft and decides when to clear the error.
pub fn text_input_with_error(
    label: impl IntoReactive<SharedString> + 'static,
    placeholder: impl IntoReactive<String>,
    value: Signal<String>,
    error: Signal<Option<String>>,
) -> Input {
    input_chrome()
        .label(label)
        .placeholder(placeholder)
        .placeholder_color(|| color(colors::TEXT_MUTED))
        .value(move || value.get())
        .on_change(move |text: &str| value.set(text.to_owned()))
        .accessibility_state(move || AccessibilityState {
            invalid: error.get().is_some(),
            ..AccessibilityState::default()
        })
        .w_full()
        .p(px(10.0))
        .rounded_md()
        .border(px(1.0))
        .border_color(move || {
            if error.get().is_some() {
                colors::BORDER_ERROR
            } else {
                colors::BORDER_DEFAULT
            }
        })
        .focus(|s| s.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
}

/// Multiline text editing with a native caret, selection, and newline behavior.
/// Length validation belongs to the caller; the control never truncates user input.
pub fn text_area(label: impl IntoReactive<SharedString> + 'static) -> Input {
    input_chrome()
        .multiline(true)
        .submit_behavior(SubmitBehavior::Newline)
        .label(label)
        .min_h(px(160.0))
        .p(px(12.0))
}

pub fn search_input_box(
    placeholder_text: impl IntoReactive<String>,
    val_signal: Signal<String>,
) -> impl IntoElement {
    search_input_box_with_focus(placeholder_text, val_signal, false, |_| {})
}

/// A search box that fills its parent and separates the visible placeholder from the
/// accessible name: narrow side panels show a short hint while assistive technology still
/// hears the full field name. `compact` uses the small control height and type step so the
/// field matches `ButtonSize::Sm` controls in the same column.
pub fn search_input_box_fluid(
    placeholder_text: impl IntoReactive<String>,
    accessible_label: impl IntoReactive<String>,
    val_signal: Signal<String>,
    compact: bool,
) -> impl IntoElement {
    search_input_box_impl(
        placeholder_text.into_reactive().into(),
        Some(accessible_label.into_reactive().into()),
        val_signal,
        false,
        true,
        compact,
        |_| {},
    )
}

/// A search box that also reports each edit, for callers that must reset a companion
/// pagination signal when the query changes.
pub fn search_input_box_with_change(
    placeholder_text: impl IntoReactive<String>,
    val_signal: Signal<String>,
    on_change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    search_input_box_with_focus(placeholder_text, val_signal, false, on_change)
}

/// A search box whose edits reset `page`, so a filtered list never paints a stale page.
pub fn search_input_box_with_page_reset(
    placeholder_text: impl IntoReactive<String>,
    query: Signal<String>,
    page: Signal<usize>,
) -> impl IntoElement {
    search_input_box_impl(
        placeholder_text.into_reactive().into(),
        None,
        query,
        false,
        false,
        false,
        move |value: &str| {
            batch(|| {
                query.set(value.to_owned());
                page.set(0);
            });
        },
    )
}

/// A search box that takes keyboard focus when it appears: inline pickers use it so the arrow
/// keys and Return work without a pointer click first.
/// An autofocus search box that fills a narrow inline editor instead of a fixed lane.
pub fn search_input_box_auto_focus_fluid(
    placeholder_text: impl IntoReactive<String>,
    val_signal: Signal<String>,
) -> impl IntoElement {
    let label: Prop<String> = placeholder_text.into_reactive().into();
    search_input_box_impl(label, None, val_signal, true, true, false, |_| {})
}

pub fn search_input_box_auto_focus(
    placeholder_text: impl IntoReactive<String>,
    val_signal: Signal<String>,
) -> impl IntoElement {
    search_input_box_with_focus(placeholder_text, val_signal, true, |_| {})
}

fn search_input_box_with_focus(
    placeholder_text: impl IntoReactive<String>,
    val_signal: Signal<String>,
    focus_on_appear: bool,
    on_change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    search_input_box_impl(
        placeholder_text.into_reactive().into(),
        None,
        val_signal,
        focus_on_appear,
        false,
        false,
        on_change,
    )
}

fn search_input_box_impl(
    ph: Prop<String>,
    accessible_label: Option<Prop<String>>,
    val_signal: Signal<String>,
    focus_on_appear: bool,
    fluid: bool,
    compact: bool,
    on_change: impl Fn(&str) + 'static,
) -> impl IntoElement {
    let label = accessible_label.unwrap_or(ph);
    let field_ref = element_ref();
    let focused_once = signal(false);
    let field = input()
        .flex_1()
        .label(move || label.get())
        .placeholder(move || ph.get())
        .placeholder_color(|| color(colors::TEXT_MUTED))
        .text_color(colors::TEXT_PRIMARY)
        .value(move || val_signal.get())
        .on_change(move |new_val: &str| {
            val_signal.set(new_val.to_string());
            on_change(new_val);
        })
        .element_ref(&field_ref)
        .text_sm();
    // `auto_focus` is a native-window hint the headless surface ignores; the layout callback
    // focuses the field once after it appears so the inline picker's keyboard path starts live
    // on every platform.
    let field = if focus_on_appear {
        field.on_layout(move |_: &Bounds<Points>| {
            if !focused_once.get() {
                focused_once.set(true);
                field_ref.focus();
            }
        })
    } else {
        field
    };
    let container = view().test_id("search-input").flex_row().items_center();
    let container = if fluid {
        container.w_full()
    } else {
        container.w(px(260.0))
    };
    let (px_val, py_val) = if compact {
        (px(8.0), px(3.0))
    } else {
        (px(10.0), px(5.0))
    };
    let icon = view()
        .text_color(colors::TEXT_MUTED)
        .child(icon_search(14.0));
    container
        .px(px_val)
        .py(py_val)
        .bg(colors::BG_INPUT)
        .rounded_md()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .gap(px(6.0))
        .child(icon)
        .child(field)
}
