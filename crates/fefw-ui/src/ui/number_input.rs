//! Two-way bounded numeric input component with stepper controls and range clamping.
//!
//! Follows NSH Design Guides:
//! - Direct inline editing with bounded numeric input
//! - Automatic boundary clamping with visual warning feedback
//! - Stepper buttons (▲ / ▼) for micro-adjustments
//! - Clean typography with optional prefix labels and unit suffixes

use nsh_base::{button, input};
use nsh_core::prelude::*;
use std::rc::Rc;

use crate::theme::colors;

/// Callback for reporting input draft state changes:
/// `(Some(text), is_invalid)` when typing/composing;
/// `(None, false)` when the draft has been settled or cleared.
pub type DraftCallback = Box<dyn Fn(Option<&str>, bool) + 'static>;
pub type SharedDraftCallback = Rc<dyn Fn(Option<&str>, bool) + 'static>;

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
    labels: NumberInputLabels,
    on_draft: Option<DraftCallback>,
    on_commit: Box<dyn Fn(T) + 'static>,
}

impl<T: Numeric> NumberInputProps<T> {
    pub fn new(
        value: Signal<T>,
        min: T,
        max: T,
        step: T,
        labels: NumberInputLabels,
        on_commit: impl Fn(T) + 'static,
    ) -> Self {
        Self {
            value,
            min,
            max,
            step,
            display_label: None,
            accessibility_label: None,
            suffix: None,
            labels,
            on_draft: None,
            on_commit: Box::new(on_commit),
        }
    }

    pub fn display_label(mut self, label: impl Into<SharedString>) -> Self {
        self.display_label = Some(label.into());
        self
    }

    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    pub fn suffix(mut self, suffix: impl Into<SharedString>) -> Self {
        self.suffix = Some(suffix.into());
        self
    }

    pub fn on_draft(mut self, callback: DraftCallback) -> Self {
        self.on_draft = Some(callback);
        self
    }
}

/// Renders a bounded numeric input with localized stepper controls.
pub fn ui_number_input<T: Numeric>(props: NumberInputProps<T>) -> impl IntoElement {
    let NumberInputProps {
        value,
        min,
        max,
        step,
        display_label,
        accessibility_label,
        suffix,
        labels,
        on_draft,
        on_commit,
    } = props;
    let input_label = accessibility_label
        .or_else(|| display_label.clone())
        .unwrap_or_else(|| labels.value.clone());
    let has_display_label = display_label.clone();
    let increase_label = labels.increase;
    let decrease_label = labels.decrease;
    let commit_cb = Rc::new(on_commit);
    let draft_cb: Option<SharedDraftCallback> =
        on_draft.map(|cb| Rc::new(cb) as SharedDraftCallback);

    let is_warning = signal(false);
    let is_drafting = signal(false);
    let text_val = signal(String::new());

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
                let clamped = parsed.clamp(min.to_i64(), max.to_i64());
                let typed = T::from_i64(clamped);
                is_drafting.set(false);
                is_warning.set(false);
                value.set(typed);
                text_val.set(typed.to_string());
                if let Some(ref cb) = draft_cb {
                    cb(None, false);
                }
                commit_cb(typed);
            } else {
                is_warning.set(true);
            }
        }
    };

    let on_draft_change = draft_cb.clone();
    let try_commit_submit = try_commit.clone();
    let try_commit_blur = try_commit;
    let commit_cb_inc = commit_cb.clone();
    let draft_cb_inc = draft_cb.clone();
    let commit_cb_dec = commit_cb;
    let draft_cb_dec = draft_cb;

    view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .child(when(
            move || has_display_label.is_some(),
            move || {
                text(display_label.clone().unwrap_or_default())
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::TEXT_SECONDARY)
            },
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .bg(colors::BG_INPUT)
                .rounded_md()
                .border(px(1.0))
                .border_color(move || {
                    if is_warning.get() {
                        colors::STATUS_WARNING
                    } else {
                        colors::BORDER_DEFAULT
                    }
                })
                .px(px(8.0))
                .py(px(3.0))
                .gap(px(4.0))
                .child(
                    input()
                        .w(px(56.0))
                        .label(input_label)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_PRIMARY)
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
                        .on_submit(move |_: &str| try_commit_submit())
                        .on_blur(move |_: &()| try_commit_blur()),
                )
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
                .child(
                    view()
                        .flex_col()
                        .items_center()
                        .gap(px(1.0))
                        .child(
                            button()
                                .px(px(3.0))
                                .py(px(1.0))
                                .rounded_sm()
                                .bg(colors::BG_BTN_SECONDARY)
                                .hover(|style| style.bg(colors::BG_BTN_SECONDARY_HOVER))
                                .active(move |s| s.bg(colors::BG_BTN_SECONDARY_ACTIVE))
                                .focus_visible(|style| {
                                    style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS)
                                })
                                .accessibility_label(increase_label)
                                .on_press(move |_: &()| {
                                    let current = if is_drafting.get() {
                                        text_val
                                            .get()
                                            .trim()
                                            .parse::<i64>()
                                            .unwrap_or_else(|_| value.get().to_i64())
                                    } else {
                                        value.get().to_i64()
                                    };
                                    let next =
                                        (current + step.to_i64()).clamp(min.to_i64(), max.to_i64());
                                    let typed = T::from_i64(next);
                                    is_drafting.set(false);
                                    is_warning.set(false);
                                    value.set(typed);
                                    text_val.set(typed.to_string());
                                    if let Some(cb) = &draft_cb_inc {
                                        cb(None, false);
                                    }
                                    commit_cb_inc(typed);
                                })
                                .child(text("▲").text_xs().text_color(colors::TEXT_MUTED)),
                        )
                        .child(
                            button()
                                .px(px(3.0))
                                .py(px(1.0))
                                .rounded_sm()
                                .bg(colors::BG_BTN_SECONDARY)
                                .hover(|style| style.bg(colors::BG_BTN_SECONDARY_HOVER))
                                .active(move |s| s.bg(colors::BG_BTN_SECONDARY_ACTIVE))
                                .focus_visible(|style| {
                                    style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS)
                                })
                                .accessibility_label(decrease_label)
                                .on_press(move |_: &()| {
                                    let current = if is_drafting.get() {
                                        text_val
                                            .get()
                                            .trim()
                                            .parse::<i64>()
                                            .unwrap_or_else(|_| value.get().to_i64())
                                    } else {
                                        value.get().to_i64()
                                    };
                                    let next =
                                        (current - step.to_i64()).clamp(min.to_i64(), max.to_i64());
                                    let typed = T::from_i64(next);
                                    is_drafting.set(false);
                                    is_warning.set(false);
                                    value.set(typed);
                                    text_val.set(typed.to_string());
                                    if let Some(cb) = &draft_cb_dec {
                                        cb(None, false);
                                    }
                                    commit_cb_dec(typed);
                                })
                                .child(text("▼").text_xs().text_color(colors::TEXT_MUTED)),
                        ),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_numeric_trait_conversions() {
        assert_eq!(42u8.to_i64(), 42);
        assert_eq!(u8::from_i64(42), 42u8);

        assert_eq!(1200u16.to_i64(), 1200);
        assert_eq!(u16::from_i64(1200), 1200u16);

        assert_eq!(9_999_999u32.to_i64(), 9_999_999);
        assert_eq!(u32::from_i64(9_999_999), 9_999_999u32);

        assert_eq!((-50i64).to_i64(), -50);
        assert_eq!(i64::from_i64(-50), -50i64);

        assert_eq!(1329usize.to_i64(), 1329);
        assert_eq!(usize::from_i64(1329), 1329usize);
    }

    #[test]
    fn test_boundary_clamping_logic() {
        let min: u32 = 0;
        let max: u32 = 50;

        let input_above: i64 = 999;
        let clamped_high = input_above.clamp(min.to_i64(), max.to_i64());
        assert_eq!(u32::from_i64(clamped_high), 50);

        let input_below: i64 = -15;
        let clamped_low = input_below.clamp(min.to_i64(), max.to_i64());
        assert_eq!(u32::from_i64(clamped_low), 0);

        let input_within: i64 = 25;
        let clamped_mid = input_within.clamp(min.to_i64(), max.to_i64());
        assert_eq!(u32::from_i64(clamped_mid), 25);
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
