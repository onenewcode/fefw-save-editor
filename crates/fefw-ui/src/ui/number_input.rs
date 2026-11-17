//! Two-way bounded numeric field: explicit decrease / value / increase, range hint, and
//! Enter-settled drafts.
//!
//! Follows NSH Design Guides:
//! - The steppers are explicit horizontal `−` and `+` buttons, not tiny stacked triangles
//! - The value field carries the caret, selection and focus ring; typing never commits
//! - A muted `min–max` hint states the accepted range, and out-of-range input keeps its text
//!   with a warning border instead of being silently clamped
//! - Only a valid Enter applies the value; the steppers settle the same draft immediately

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use nsh_base::{button, input};
use nsh_core::prelude::*;

use crate::theme::colors;
use crate::ui::format::format_integer;

/// Callback for reporting input draft state changes:
/// `(Some(text), is_invalid)` when typing/composing;
/// `(None, false)` when the draft has been settled or cleared.
pub type DraftCallback = Box<dyn Fn(Option<&str>, bool) + 'static>;
pub type SharedDraftCallback = Rc<dyn Fn(Option<&str>, bool) + 'static>;

/// Keeps the typed text as a draft when the domain rejects a submitted value.
fn restore_rejected_commit<T>(
    applied: bool,
    confirmed: T,
    typed_text: &str,
    set_value: impl FnOnce(T),
    draft_cb: Option<&SharedDraftCallback>,
) -> bool {
    if applied {
        return false;
    }
    set_value(confirmed);
    if let Some(cb) = draft_cb {
        cb(Some(typed_text), false);
    }
    true
}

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
    value: SharedString,
    increase: SharedString,
    decrease: SharedString,
}

impl NumberInputLabels {
    /// Creates the accessible names for a numeric input and its steppers.
    pub fn new(
        value: impl Into<SharedString>,
        increase: impl Into<SharedString>,
        decrease: impl Into<SharedString>,
    ) -> Self {
        Self {
            value: value.into(),
            increase: increase.into(),
            decrease: decrease.into(),
        }
    }
}

/// Configuration for [`ui_number_input`].
pub struct NumberInputProps<T: Numeric> {
    value: Signal<T>,
    min: T,
    max: T,
    step: T,
    display_label: Option<SharedString>,
    accessibility_label: Option<SharedString>,
    suffix: Option<SharedString>,
    hint: Option<SharedString>,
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
    pub fn display_label(mut self, label: impl Into<SharedString>) -> Self {
        self.display_label = Some(label.into());
        self
    }

    /// The accessible name of the value field and its steppers.
    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    /// A unit shown after the field (`G`, `pts`, `shards`).
    pub fn suffix(mut self, suffix: impl Into<SharedString>) -> Self {
        self.suffix = Some(suffix.into());
        self
    }

    /// Overrides the range hint with a field-specific sentence.
    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Hides the range hint where the surrounding copy already states the accepted range.
    pub fn hide_range(mut self) -> Self {
        self.show_range = false;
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

type FocusedNumericCancel = Option<(u64, u64, Rc<dyn Fn()>)>;

thread_local! {
    static FOCUSED_NUMERIC_CANCEL: RefCell<FocusedNumericCancel> = const { RefCell::new(None) };
    static NEXT_NUMERIC_FIELD_ID: Cell<u64> = const { Cell::new(1) };
    static NUMERIC_CANCEL_GENERATION: Cell<u64> = const { Cell::new(0) };
}

fn next_numeric_field_id() -> u64 {
    NEXT_NUMERIC_FIELD_ID.with(|next| {
        let id = next.get();
        next.set(id.wrapping_add(1));
        id
    })
}

/// Starts a fresh app-scoped generation for focused numeric cancellation.
///
/// App instances share one thread, so the generation prevents an Escape in a new workspace
/// from invoking a closure retained by a previous instance, and clearing here drops any entry
/// left behind by a teardown that did not run field cleanup.
pub fn begin_numeric_cancel_generation() -> u64 {
    NUMERIC_CANCEL_GENERATION.with(|generation| {
        let next = generation.get().wrapping_add(1);
        generation.set(next);
        FOCUSED_NUMERIC_CANCEL.with(|focused| *focused.borrow_mut() = None);
        next
    })
}

/// Invalidates a generation when its app unmounts, unless a newer app already owns the thread.
pub fn end_numeric_cancel_generation(generation: u64) {
    NUMERIC_CANCEL_GENERATION.with(|current| {
        if current.get() != generation {
            return;
        }
        current.set(generation.wrapping_add(1));
        FOCUSED_NUMERIC_CANCEL.with(|focused| *focused.borrow_mut() = None);
    });
}

fn set_focused_numeric_cancel(id: u64, cancel: Option<Rc<dyn Fn()>>) {
    let generation = NUMERIC_CANCEL_GENERATION.with(Cell::get);
    FOCUSED_NUMERIC_CANCEL.with(|focused| {
        *focused.borrow_mut() = cancel.map(|cancel| (generation, id, cancel));
    });
}

fn clear_focused_numeric_cancel(id: u64) {
    FOCUSED_NUMERIC_CANCEL.with(|focused| {
        let mut focused = focused.borrow_mut();
        if focused
            .as_ref()
            .is_some_and(|(_, focused_id, _)| *focused_id == id)
        {
            *focused = None;
        }
    });
}

/// Cancels the draft held by the numeric field that currently has keyboard focus.
///
/// The app calls this from its single Escape key hook with its generation; it is a no-op when
/// the generation is stale, no field is focused, or the focused field is not showing a draft.
pub fn cancel_focused_numeric_draft(generation: u64) {
    let cancel = FOCUSED_NUMERIC_CANCEL.with(|focused| {
        focused
            .borrow()
            .as_ref()
            .filter(|(entry_generation, _, _)| *entry_generation == generation)
            .map(|(_, _, cancel)| cancel.clone())
    });
    if let Some(cancel) = cancel {
        cancel();
    }
}

/// A bordered stepper button sized to the field height.
///
/// The default is a real button and a keyboard stop. A dialog can request pointer-only
/// steppers, which keeps the same look and click behavior but removes them from the Tab order.
fn stepper_button(
    glyph: &'static str,
    compact: bool,
    accessibility_label: SharedString,
    disabled: bool,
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
            .accessibility_label(accessibility_label)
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
            .opacity(if disabled { 0.45 } else { 1.0 })
            .focusable(false)
            .role(AccessibilityRole::Button)
            .label(accessibility_label)
            .on_press(move |_: &()| {
                if !disabled {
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
        .or_else(|| display_label.clone())
        .unwrap_or_else(|| labels.value.clone());
    let has_display_label = display_label.clone();
    // A stepper's accessible name carries its field name too, so arrow buttons in a form are
    // distinguishable and testable ("Increase Level" instead of a bare "Increase").
    let increase_label: SharedString = format!("{} {}", labels.increase, input_label).into();
    let decrease_label: SharedString = format!("{} {}", labels.decrease, input_label).into();
    let commit_cb = Rc::new(on_commit);
    let draft_cb: Option<SharedDraftCallback> =
        on_draft.map(|cb| Rc::new(cb) as SharedDraftCallback);

    let initial_invalid = initial_draft.as_ref().is_some_and(|text| {
        let trimmed = text.trim();
        trimmed.is_empty()
            || trimmed
                .parse::<i64>()
                .map_or(true, |value| value < min.to_i64() || value > max.to_i64())
    });
    let is_warning = signal(initial_invalid);
    let is_drafting = signal(initial_draft.is_some());
    let text_val = signal(
        initial_draft
            .map(|text| text.to_string())
            .unwrap_or_default(),
    );
    if let Some(token) = reset_token {
        let first_run = std::rc::Rc::new(std::cell::Cell::new(true));
        effect(move || {
            let _ = token.get();
            if first_run.replace(false) {
                return;
            }
            is_drafting.set(false);
            is_warning.set(false);
            text_val.set(value.get().to_string());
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
    let hint_text: SharedString = hint.clone().unwrap_or_else(|| default_range.clone());

    let try_commit = {
        let commit_cb = commit_cb.clone();
        let draft_cb = draft_cb.clone();
        move || {
            if !is_drafting.get() {
                return;
            }
            let t = text_val.get();
            let trimmed = t.trim();
            if let Ok(parsed) = trimmed.parse::<i64>() {
                if parsed < min.to_i64() || parsed > max.to_i64() {
                    is_warning.set(true);
                    if let Some(ref cb) = draft_cb {
                        cb(Some(&t), true);
                    }
                    return;
                }
                let typed = T::from_i64(parsed);
                let confirmed = value.get();
                is_drafting.set(false);
                is_warning.set(false);
                value.set(typed);
                text_val.set(typed.to_string());
                if let Some(ref cb) = draft_cb {
                    cb(None, false);
                }
                // The domain rejected the value: keep the typed text as a draft so the user can
                // correct it instead of silently losing what they entered (F3). The value signal
                // returns to the last committed value; the drafting text stays visible.
                if restore_rejected_commit(
                    commit_cb(typed),
                    confirmed,
                    &t,
                    |confirmed| value.set(confirmed),
                    draft_cb.as_ref(),
                ) {
                    is_drafting.set(true);
                }
            } else {
                is_warning.set(true);
                if let Some(ref cb) = draft_cb {
                    cb(Some(&t), true);
                }
            }
        }
    };

    let try_commit_submit = try_commit;
    let nudge = {
        let commit_cb = commit_cb.clone();
        let draft_cb = draft_cb.clone();
        move |direction: i64| {
            let current = if is_drafting.get() {
                text_val
                    .get()
                    .trim()
                    .parse::<i64>()
                    .unwrap_or_else(|_| value.get().to_i64())
            } else {
                value.get().to_i64()
            };
            let next = current.saturating_add(step.to_i64().saturating_mul(direction));
            let clamped = next.clamp(min.to_i64(), max.to_i64());
            let nudged = T::from_i64(clamped);
            let confirmed = value.get();
            is_drafting.set(false);
            is_warning.set(false);
            text_val.set(nudged.to_string());
            value.set(nudged);
            if let Some(ref cb) = draft_cb {
                cb(None, false);
            }
            if restore_rejected_commit(
                commit_cb(nudged),
                confirmed,
                &nudged.to_string(),
                |confirmed| value.set(confirmed),
                draft_cb.as_ref(),
            ) {
                is_drafting.set(true);
            }
        }
    };
    let nudge_down = nudge.clone();
    let nudge_up = nudge;

    // Escape cancels the focused field's draft and restores the last committed value. NSH
    // input elements do not expose a per-element key callback, so the app installs one global
    // Escape hook and this field registers itself while focused; an id prevents a late
    // focus-out from clearing a sibling that has just taken focus.
    let input_ref = element_ref();
    let field_element_ref = caller_element_ref.unwrap_or_else(element_ref);
    if replace_on_focus {
        field_element_ref.on_focus_in(move || {
            // Select what the field currently shows: an uncommitted draft can be longer than
            // the committed value, and refocusing must replace the whole displayed text.
            let len = if is_drafting.get() {
                text_val.get().len()
            } else {
                value.get().to_string().len()
            } as u32;
            field_element_ref.set_selection(0, len);
        });
    }
    let field_id = next_numeric_field_id();
    let cancel_draft = {
        let draft_cb = draft_cb.clone();
        Rc::new(move || {
            if !is_drafting.get() {
                return;
            }
            is_drafting.set(false);
            is_warning.set(false);
            text_val.set(value.get().to_string());
            if let Some(cb) = draft_cb.as_ref() {
                cb(None, false);
            }
        }) as Rc<dyn Fn()>
    };
    {
        let cancel_draft = cancel_draft.clone();
        input_ref.on_focus_in(move || {
            set_focused_numeric_cancel(field_id, Some(cancel_draft.clone()));
        });
    }
    input_ref.on_focus_out(move || clear_focused_numeric_cancel(field_id));
    // Removing the field while it is focused does not guarantee a focus-out callback, so the
    // owner cleanup clears the same id explicitly.
    cleanup(move || clear_focused_numeric_cancel(field_id));

    let on_draft_change = draft_cb.clone();
    // The steppers disable at their bounds, so a reusable dynamic element keeps their state
    // truthful without making the field geometry change.
    let decrement = {
        let nudge_down = nudge_down.clone();
        let decrease_label = decrease_label.clone();
        dynamic(move || {
            let disabled = value.get() <= min || (is_drafting.get() && is_warning.get());
            let nudge_down = nudge_down.clone();
            stepper_button(
                "−",
                compact,
                decrease_label.clone(),
                disabled,
                steppers_focusable,
                move || {
                    nudge_down(-1);
                },
            )
        })
    };
    let increment = {
        let nudge_up = nudge_up.clone();
        let increase_label = increase_label.clone();
        dynamic(move || {
            let disabled = value.get() >= max || (is_drafting.get() && is_warning.get());
            let nudge_up = nudge_up.clone();
            stepper_button(
                "+",
                compact,
                increase_label.clone(),
                disabled,
                steppers_focusable,
                move || {
                    nudge_up(1);
                },
            )
        })
    };

    view()
        .element_ref(&input_ref)
        .flex_row()
        .items_center()
        .flex_wrap()
        .label(input_label.clone())
        .gap(px(if compact { 4.0 } else { 6.0 }))
        .child(when(
            move || has_display_label.is_some(),
            move || {
                text(display_label.clone().unwrap_or_default())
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
                .label(input_label)
                .text_sm()
                .tabular_nums()
                .text_right()
                .text_color(colors::TEXT_PRIMARY)
                .caret_color(|| color(colors::TEXT_PRIMARY))
                .selection_color(|| color(colors::BG_BTN_SECONDARY))
                .value(move || {
                    if is_drafting.get() {
                        text_val.get()
                    } else {
                        value.get().to_string()
                    }
                })
                .on_change(move |new_str: &str| {
                    is_drafting.set(true);
                    text_val.set(new_str.to_string());
                    let trimmed = new_str.trim();
                    let is_err = trimmed.is_empty()
                        || trimmed.parse::<i64>().map_or(true, |parsed| {
                            parsed < min.to_i64() || parsed > max.to_i64()
                        });
                    is_warning.set(is_err);
                    if let Some(cb) = &on_draft_change {
                        cb(Some(new_str), is_err);
                    }
                })
                .on_submit(move |_: &str| try_commit_submit()),
        )
        .child(increment)
        .child(when(
            {
                let has_suffix = suffix.clone();
                move || has_suffix.is_some()
            },
            move || {
                text(suffix.clone().unwrap_or_default())
                    .text_xs()
                    .text_color(colors::TEXT_MUTED)
            },
        ))
        .child({
            let hint_body = hint_text.clone();
            when(
                move || is_warning.get() || (!compact && show_range),
                move || {
                    text(hint_body.clone())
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
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bounds_and_clamping() {
        assert_eq!(250i64.clamp(0, 99), 99);
        assert_eq!((-5i64).clamp(0, 99), 0);
        assert_eq!(25i64.clamp(0, 50), 25);

        let u32_val = u32::from_i64(50);
        assert_eq!(u32_val, 50);
        let clamped_mid = 25i64.clamp(0, 50);
        assert_eq!(u32::from_i64(clamped_mid), 25);
    }

    #[test]
    fn owner_cleanup_removes_only_the_matching_focused_registration() {
        let generation = begin_numeric_cancel_generation();
        let called = Rc::new(Cell::new(0u32));

        let callback = {
            let called = called.clone();
            Some(Rc::new(move || called.set(called.get() + 1)) as Rc<dyn Fn()>)
        };
        set_focused_numeric_cancel(7, callback);
        clear_focused_numeric_cancel(8);
        cancel_focused_numeric_draft(generation);
        assert_eq!(
            called.get(),
            1,
            "a different field's cleanup must not clear the registration"
        );

        let callback = {
            let called = called.clone();
            Some(Rc::new(move || called.set(called.get() + 1)) as Rc<dyn Fn()>)
        };
        set_focused_numeric_cancel(7, callback);
        clear_focused_numeric_cancel(7);
        cancel_focused_numeric_draft(generation);
        assert_eq!(
            called.get(),
            1,
            "owner cleanup must remove the field's focused registration"
        );
    }

    #[test]
    fn stale_generations_cannot_cancel_a_focused_registration() {
        let old_generation = begin_numeric_cancel_generation();
        let called = Rc::new(Cell::new(0u32));
        let callback = {
            let called = called.clone();
            Some(Rc::new(move || called.set(called.get() + 1)) as Rc<dyn Fn()>)
        };
        set_focused_numeric_cancel(1, callback);

        // A new app instance on the same thread starts a generation and drops the old entry.
        let new_generation = begin_numeric_cancel_generation();
        cancel_focused_numeric_draft(old_generation);
        assert_eq!(
            called.get(),
            0,
            "an old app instance's Escape must not run the retained closure"
        );

        let callback = {
            let called = called.clone();
            Some(Rc::new(move || called.set(called.get() + 1)) as Rc<dyn Fn()>)
        };
        set_focused_numeric_cancel(2, callback);
        cancel_focused_numeric_draft(old_generation);
        assert_eq!(
            called.get(),
            0,
            "a stale generation must not cancel a newer field"
        );
        cancel_focused_numeric_draft(new_generation);
        assert_eq!(called.get(), 1, "the current generation must cancel");

        end_numeric_cancel_generation(new_generation);
        cancel_focused_numeric_draft(new_generation);
        assert_eq!(
            called.get(),
            1,
            "ending the generation must clear the registration"
        );
    }

    #[test]
    fn rejected_commit_restores_draft_and_committed_value() {
        use std::cell::RefCell;
        use std::rc::Rc;

        let reports = Rc::new(RefCell::new(Vec::<(Option<String>, bool)>::new()));
        let reports_cb = reports.clone();
        let cb: SharedDraftCallback = Rc::new(move |opt_text, is_invalid| {
            reports_cb
                .borrow_mut()
                .push((opt_text.map(|s| s.to_string()), is_invalid));
        });
        let restored = std::cell::Cell::new(99i16);
        assert!(
            restore_rejected_commit(false, 7i16, "42", |value| restored.set(value), Some(&cb)),
            "rejected commits stay editable"
        );
        assert_eq!(
            restored.get(),
            7,
            "rejected commits overwrite the rejected value with the confirmed one"
        );
        assert_eq!(
            reports.borrow().as_slice(),
            &[(Some("42".to_string()), false)],
            "rejected commits restore the raw text as a valid draft"
        );

        restored.set(99);
        assert!(!restore_rejected_commit(
            true,
            7i16,
            "42",
            |value| restored.set(value),
            Some(&cb)
        ));
        assert_eq!(
            restored.get(),
            99,
            "accepted commits must not touch the value through the rejection helper"
        );
        assert_eq!(
            reports.borrow().len(),
            1,
            "accepted commits must not add a draft"
        );
    }

    #[test]
    fn test_draft_callback_reporting() {
        use std::cell::RefCell;
        use std::rc::Rc;

        let reports = Rc::new(RefCell::new(Vec::<(Option<String>, bool)>::new()));
        let reports_cb = reports.clone();

        let cb: DraftCallback = Box::new(move |opt_text, is_invalid| {
            reports_cb
                .borrow_mut()
                .push((opt_text.map(|s| s.to_string()), is_invalid));
        });

        // Simulating draft reporting
        cb(Some("12"), false);
        cb(Some("99999999999999999999"), true);
        cb(Some("invalid"), true);
        cb(None, false); // committed/cleared

        let log = reports.borrow();
        assert_eq!(log.len(), 4);
        assert_eq!(log[0], (Some("12".to_string()), false));
        assert_eq!(log[1], (Some("99999999999999999999".to_string()), true));
        assert_eq!(log[2], (Some("invalid".to_string()), true));
        assert_eq!(log[3], (None, false));
    }
}
