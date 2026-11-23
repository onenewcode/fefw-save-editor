//! Two-way bounded numeric field: explicit decrease / value / increase, range hint, and
//! Enter-settled drafts.
//!
//! Follows NSH Design Guides:
//! - The steppers are explicit horizontal `−` and `+` buttons, not tiny stacked triangles
//! - The value field carries the caret, selection and focus ring; typing never commits
//! - A muted `min–max` hint states the accepted range, and out-of-range input keeps its text
//!   with a warning border instead of being silently clamped
//! - Only a valid Enter applies the value; the steppers settle the same draft immediately

use std::rc::Rc;

use nsh_base::{button, input};
use nsh_core::prelude::*;

use crate::theme::colors;
use crate::ui::format::format_integer;

/// Callback for reporting input draft state changes:
/// `(Some(text), is_invalid)` when typing/composing;
/// `(None, false)` when the draft has been settled or cleared.
pub type DraftCallback = Box<dyn Fn(Option<&str>, bool) + 'static>;
type SharedDraftCallback = Rc<dyn Fn(Option<&str>, bool) + 'static>;

/// Numeric type conversion and boundary clamping trait.
pub trait Numeric:
    Copy + PartialOrd + std::fmt::Display + std::str::FromStr + Send + Sync + 'static
{
    fn to_i64(self) -> i64;
    fn from_i64(val: i64) -> Self;
}

macro_rules! impl_numeric {
    ($($t:ty),*) => {
        $(
            impl Numeric for $t {
                #[inline]
                fn to_i64(self) -> i64 {
                    self as i64
                }
                #[inline]
                fn from_i64(val: i64) -> Self {
                    val as $t
                }
            }
        )*
    };
}

impl_numeric!(i8, u8, i16, u16, i32, u32, i64, usize);

/// Localized accessibility names shared by every numeric input.
#[derive(Clone)]
pub struct NumberInputLabels {
    value: Prop<SharedString>,
    increase: Prop<SharedString>,
    decrease: Prop<SharedString>,
}

impl NumberInputLabels {
    /// Creates the accessible names for a numeric input and its steppers.
    pub fn new(
        value: impl IntoReactive<SharedString>,
        increase: impl IntoReactive<SharedString>,
        decrease: impl IntoReactive<SharedString>,
    ) -> Self {
        Self {
            value: value.into_reactive().into(),
            increase: increase.into_reactive().into(),
            decrease: decrease.into_reactive().into(),
        }
    }
}

/// Configuration for [`ui_number_input`].
pub struct NumberInputProps<T: Numeric> {
    value: Signal<T>,
    min: T,
    max: T,
    step: T,
    display_label: Option<Prop<SharedString>>,
    accessibility_label: Option<Prop<SharedString>>,
    suffix: Option<Prop<SharedString>>,
    hint: Option<Prop<SharedString>>,
    show_range: bool,
    labels: NumberInputLabels,
    on_draft: Option<DraftCallback>,
    initial_draft: Option<SharedString>,
    /// External preset/form reset counter; on change the field re-reads its committed value.
    reset_token: Option<Signal<u64>>,
    /// Returns whether the domain accepted the value; a rejected commit keeps the draft text.
    on_commit: Box<dyn Fn(T) -> bool + 'static>,
    /// Dense form: smaller steppers and field, and no range hint (the table header states it).
    compact: bool,
    /// Optional ref to the inner text input, for a caller that opens a dialog on the field.
    element_ref: Option<ElementRef>,
    /// Selects the whole value whenever the input gains focus, so typing replaces it.
    replace_on_focus: bool,
    /// Leaves the steppers out of the keyboard focus order; pointer presses still work.
    steppers_focusable: bool,
}

impl<T: Numeric> NumberInputProps<T> {
    pub fn new(
        value: Signal<T>,
        min: T,
        max: T,
        step: T,
        labels: NumberInputLabels,
        on_commit: impl Fn(T) -> bool + 'static,
    ) -> Self {
        Self {
            value,
            min,
            max,
            step,
            display_label: None,
            accessibility_label: None,
            suffix: None,
            hint: None,
            show_range: true,
            labels,
            on_draft: None,
            initial_draft: None,
            reset_token: None,
            on_commit: Box::new(on_commit),
            compact: false,
            element_ref: None,
            replace_on_focus: false,
            steppers_focusable: true,
        }
    }

    /// Uses the dense geometry, for repeated table rows where the column header names the field.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self.show_range = false;
        self
    }

    /// Names the inner text input, so a dialog can focus the field when it opens.
    pub fn element_ref(mut self, element_ref: &ElementRef) -> Self {
        self.element_ref = Some(*element_ref);
        self
    }

    /// Selects the current value on focus, so the first keystroke replaces it.
    pub fn replace_on_focus(mut self) -> Self {
        self.replace_on_focus = true;
        self
    }

    /// Keeps the steppers clickable but out of the keyboard focus order.
    pub fn steppers_focusable(mut self, focusable: bool) -> Self {
        self.steppers_focusable = focusable;
        self
    }

    /// A visible label placed left of the steppers. It must not repeat the accepted range,
    /// which the field states as a hint.
    pub fn display_label(mut self, label: impl IntoReactive<SharedString>) -> Self {
        self.display_label = Some(label.into_reactive().into());
        self
    }

    /// The accessible name of the value field and its steppers.
    pub fn accessibility_label(mut self, label: impl IntoReactive<SharedString>) -> Self {
        self.accessibility_label = Some(label.into_reactive().into());
        self
    }

    /// A unit shown after the field (`G`, `pts`, `shards`).
    pub fn suffix(mut self, suffix: impl IntoReactive<SharedString>) -> Self {
        self.suffix = Some(suffix.into_reactive().into());
        self
    }

    /// Overrides the range hint with a field-specific sentence.
    pub fn hint(mut self, hint: impl IntoReactive<SharedString>) -> Self {
        self.hint = Some(hint.into_reactive().into());
        self
    }

    /// Hides the range hint where the surrounding copy already states the accepted range.
    pub fn hide_range(mut self) -> Self {
        self.show_range = false;
        self
    }

    /// Keeps the range hint visible, including after selecting compact geometry.
    pub fn show_range(mut self) -> Self {
        self.show_range = true;
        self
    }

    pub fn on_draft(mut self, callback: DraftCallback) -> Self {
        self.on_draft = Some(callback);
        self
    }

    /// Seeds the field with an uncommitted draft restored from the shared draft table.
    ///
    /// The input shows the text again after its record is revisited; Enter still validates and
    /// commits it, and a stepper settles it through the normal path.
    pub fn initial_draft(mut self, text: Option<SharedString>) -> Self {
        self.initial_draft = text;
        self
    }

    /// Re-reads the committed value whenever `token` changes, discarding any local draft text.
    ///
    /// Presets use this to reset mounted inputs without rebuilding the whole table.
    pub fn reset_token(mut self, token: Signal<u64>) -> Self {
        self.reset_token = Some(token);
        self
    }
}

/// A bordered stepper button sized to the field height.
///
/// The default is a real button and a keyboard stop. A dialog can request pointer-only
/// steppers, which keeps the same look and click behavior but removes them from the Tab order.
fn stepper_button(
    glyph: &'static str,
    compact: bool,
    accessibility_label: Prop<SharedString>,
    disabled: impl Fn() -> bool + Copy + 'static,
    focusable: bool,
    on_press: impl Fn() + 'static,
) -> AnyElement {
    // Heights follow the desktop density scale (28 pt compact rows, 32 pt standard controls);
    // the width keeps the glyph centered in a square-ish hit target without inflating the row.
    let (width, height, text_size) = if compact {
        (26.0, 28.0, 13.0)
    } else {
        (30.0, 32.0, 15.0)
    };
    let on_press = Rc::new(on_press);
    let glyph = text(glyph)
        .text_size(px(text_size))
        .font_weight(FontWeight::BOLD)
        .text_color(colors::TEXT_PRIMARY);
    if focusable {
        button()
            .w(px(width))
            .h(px(height))
            .items_center()
            .justify_center()
            .rounded_md()
            .border(px(1.0))
            .border_color(colors::BORDER_DEFAULT)
            .bg(colors::BG_BTN_SECONDARY)
            .hover(|style| style.bg(colors::BG_BTN_SECONDARY_HOVER))
            .active(|style| style.bg(colors::BG_BTN_SECONDARY_ACTIVE))
            .focus_visible(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
            .disabled_style(|style| style.opacity(0.45))
            .disabled(disabled)
            .accessibility_label(move || Some(accessibility_label.get()))
            .on_press(move |_: &()| on_press())
            .child(glyph)
            .into_element()
    } else {
        view()
            .w(px(width))
            .h(px(height))
            .items_center()
            .justify_center()
            .rounded_md()
            .border(px(1.0))
            .border_color(colors::BORDER_DEFAULT)
            .bg(colors::BG_BTN_SECONDARY)
            .hover(|style| style.bg(colors::BG_BTN_SECONDARY_HOVER))
            .active(|style| style.bg(colors::BG_BTN_SECONDARY_ACTIVE))
            .opacity(move || if disabled() { 0.45_f32 } else { 1.0_f32 })
            .accessibility_state(move || AccessibilityState {
                disabled: disabled(),
                ..AccessibilityState::default()
            })
            .focusable(false)
            .role(AccessibilityRole::Button)
            .label(move || accessibility_label.get())
            .on_press(move |_: &()| {
                if !disabled() {
                    on_press();
                }
            })
            .child(glyph)
            .into_element()
    }
}

/// Renders a bounded numeric field with explicit horizontal steppers and a range hint.
pub fn ui_number_input<T: Numeric>(props: NumberInputProps<T>) -> impl IntoElement {
    let NumberInputProps {
        value,
        min,
        max,
        step,
        display_label,
        accessibility_label,
        suffix,
        hint,
        show_range,
        labels,
        on_draft,
        initial_draft,
        reset_token,
        on_commit,
        compact,
        element_ref: caller_element_ref,
        replace_on_focus,
        steppers_focusable,
    } = props;
    let input_label = accessibility_label
        .or(display_label)
        .unwrap_or(labels.value);
    let has_display_label = display_label.is_some();
    // A stepper's accessible name carries its field name too, so arrow buttons in a form are
    // distinguishable and testable ("Increase Level" instead of a bare "Increase").
    let increase_label: Prop<SharedString> =
        (move || SharedString::from(format!("{} {}", labels.increase.get(), input_label.get())))
            .into_reactive()
            .into();
    let decrease_label: Prop<SharedString> =
        (move || SharedString::from(format!("{} {}", labels.decrease.get(), input_label.get())))
            .into_reactive()
            .into();
    let draft_cb: Option<SharedDraftCallback> =
        on_draft.map(|cb| Rc::new(cb) as SharedDraftCallback);

    let draft = signal(initial_draft.map(|text| text.to_string()));
    let parse = move |text: &str| {
        text.trim()
            .parse::<i64>()
            .ok()
            .filter(|value| (min.to_i64()..=max.to_i64()).contains(value))
            .map(T::from_i64)
    };
    let is_warning = computed(move || {
        draft.with(|text| text.as_deref().is_some_and(|text| parse(text).is_none()))
    });
    if let Some(token) = reset_token {
        let first_run = stored(true);
        effect(move || {
            token.get();
            if !first_run.replace(false) {
                draft.set(None);
            }
        });
    }

    // The field width follows the accepted maximum, so a bounded value never changes the field
    // width while the user types (and the surrounding form does not jump).
    let max_digits = max.to_i64().unsigned_abs().to_string().len();
    let value_width = if compact {
        ((max_digits as f32) * 8.0 + 18.0).max(44.0)
    } else {
        ((max_digits as f32) * 8.5 + 22.0).max(54.0)
    };
    let default_range: SharedString = format!(
        "{}–{}",
        format_integer(min.to_i64()),
        format_integer(max.to_i64())
    )
    .into();
    // The hint is the field's explanation: an explicit sentence wins, otherwise the accepted
    // range. Dense rows keep it hidden until the draft is invalid, because a silent invalid
    // state would leave the user with no feedback at all.
    let hint_text: Prop<SharedString> =
        hint.unwrap_or_else(|| default_range.into_reactive().into());

    let commit = {
        let draft_cb = draft_cb.clone();
        Rc::new(move |next: T, raw: String| {
            let confirmed = value.get_untracked();
            batch(|| {
                draft.set(None);
                value.set(next);
                if let Some(cb) = &draft_cb {
                    cb(None, false);
                }
                if !on_commit(next) {
                    value.set(confirmed);
                    draft.set(Some(raw.clone()));
                    if let Some(cb) = &draft_cb {
                        cb(Some(&raw), false);
                    }
                }
            });
        })
    };
    let try_commit = {
        let commit = Rc::clone(&commit);
        let draft_cb = draft_cb.clone();
        move || {
            let Some(raw) = draft.get_untracked() else {
                return;
            };
            if let Some(next) = parse(&raw) {
                commit(next, raw);
            } else if let Some(cb) = &draft_cb {
                cb(Some(&raw), true);
            }
        }
    };
    let nudge = move |direction: i64| {
        let current = draft.with(|text| {
            text.as_deref()
                .and_then(parse)
                .unwrap_or_else(|| value.get_untracked())
                .to_i64()
        });
        let next = current
            .saturating_add(step.to_i64().saturating_mul(direction))
            .clamp(min.to_i64(), max.to_i64());
        let next = T::from_i64(next);
        commit(next, next.to_string());
    };
    let nudge_down = nudge.clone();
    let nudge_up = nudge;

    let field_element_ref = caller_element_ref.unwrap_or_else(element_ref);
    if replace_on_focus {
        field_element_ref.on_focus_in(move || {
            // Select what the field currently shows: an uncommitted draft can be longer than
            // the committed value, and refocusing must replace the whole displayed text.
            let len = draft.get().unwrap_or_else(|| value.get().to_string()).len() as u32;
            field_element_ref.set_selection(0, len);
        });
    }
    let focused = signal(false);
    let cancel_draft = {
        let draft_cb = draft_cb.clone();
        Rc::new(move || {
            if draft.get_untracked().is_some() {
                batch(|| {
                    draft.set(None);
                    if let Some(cb) = &draft_cb {
                        cb(None, false);
                    }
                });
            }
        }) as Rc<dyn Fn()>
    };
    field_element_ref.on_focus_in(move || focused.set(true));
    field_element_ref.on_focus_out(move || focused.set(false));
    effect(move || {
        if focused.get() {
            let cancel_draft = Rc::clone(&cancel_draft);
            on_key_with(
                "escape",
                KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    ..KeyOptions::default()
                },
                move |_| cancel_draft(),
            );
        }
    });

    let on_draft_change = draft_cb.clone();
    let decrement = stepper_button(
        "−",
        compact,
        decrease_label,
        move || value.get() <= min || is_warning.get(),
        steppers_focusable,
        move || nudge_down(-1),
    );
    let increment = stepper_button(
        "+",
        compact,
        increase_label,
        move || value.get() >= max || is_warning.get(),
        steppers_focusable,
        move || nudge_up(1),
    );

    view()
        .flex_row()
        .items_center()
        .flex_wrap()
        .label(move || input_label.get())
        .gap(px(if compact { 4.0 } else { 6.0 }))
        .child(when(
            move || has_display_label,
            move || {
                text(move || display_label.map(|label| label.get()).unwrap_or_default())
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::TEXT_SECONDARY)
            },
        ))
        .child(decrement)
        .child(
            input()
                .element_ref(&field_element_ref)
                .w(px(value_width))
                .h(px(if compact { 28.0 } else { 32.0 }))
                .px(px(if compact { 5.0 } else { 7.0 }))
                .py(px(0.0))
                .rounded_md()
                .border(px(1.0))
                .border_color(move || {
                    if is_warning.get() {
                        colors::STATUS_WARNING
                    } else {
                        colors::BORDER_DEFAULT
                    }
                })
                // The focus ring is an outline, not a border override: the warning border must
                // stay visible while the invalid draft is being edited.
                .focus(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
                .bg(colors::BG_INPUT)
                .label(move || input_label.get())
                .text_sm()
                .tabular_nums()
                .text_right()
                .text_color(colors::TEXT_PRIMARY)
                .caret_color(|| color(colors::TEXT_PRIMARY))
                .selection_color(|| color(colors::BG_BTN_SECONDARY))
                .value(move || draft.get().unwrap_or_else(|| value.get().to_string()))
                .on_change(move |text: &str| {
                    batch(|| {
                        draft.set(Some(text.to_owned()));
                        if let Some(cb) = &on_draft_change {
                            cb(Some(text), parse(text).is_none());
                        }
                    })
                })
                .on_submit(move |_: &str| try_commit()),
        )
        .child(increment)
        .child(when(
            move || suffix.is_some(),
            move || {
                text(move || suffix.map(|suffix| suffix.get()).unwrap_or_default())
                    .text_xs()
                    .text_color(colors::TEXT_MUTED)
            },
        ))
        .child(when(
            move || is_warning.get() || show_range,
            move || {
                text(move || hint_text.get())
                    .text_xs()
                    .tabular_nums()
                    .text_color(move || {
                        if is_warning.get() {
                            colors::STATUS_WARNING
                        } else {
                            colors::TEXT_MUTED
                        }
                    })
            },
        ))
}
