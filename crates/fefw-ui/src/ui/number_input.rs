//! Two-way bounded numeric input component with stepper controls and range clamping.
//!
//! Follows NSH Design Guides:
//! - Direct inline editing with numeric keyboard entry
//! - Automatic boundary clamping with visual warning feedback
//! - Stepper buttons (▲ / ▼) for micro-adjustments
//! - Clean typography with optional prefix labels and unit suffixes

use nsh_base::{button, input};
use nsh_core::prelude::*;

use crate::theme::colors;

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

/// Props configuration for [`ui_number_input`].
#[allow(dead_code)]
pub struct NumberInputProps<T: Numeric> {
    pub value: Signal<T>,
    pub min: T,
    pub max: T,
    pub step: T,
    pub label: Option<&'static str>,
    pub suffix: Option<&'static str>,
    pub on_commit: Box<dyn Fn(T) + 'static>,
}

/// Renders a two-way bounded numeric input field with stepper buttons.
#[allow(dead_code)]
pub fn ui_number_input<T: Numeric>(
    value: Signal<T>,
    min: T,
    max: T,
    step: T,
    label: Option<&'static str>,
    suffix: Option<&'static str>,
    on_commit: impl Fn(T) + 'static,
) -> impl IntoElement {
    let commit_cb = std::rc::Rc::new(on_commit);
    let commit_cb_inc = commit_cb.clone();
    let commit_cb_dec = commit_cb.clone();
    let commit_cb_input = commit_cb;

    let is_warning = signal(false);
    let text_val = signal(value.get().to_string());

    view()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        // Optional prefix label
        .child(when(
            move || label.is_some(),
            move || {
                text(label.unwrap_or_default())
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::TEXT_SECONDARY)
            },
        ))
        // Input container with steppers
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
                // Text input
                .child(
                    input()
                        .w(px(56.0))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_PRIMARY)
                        .value(move || {
                            let cur = value.get().to_string();
                            let t = text_val.get();
                            if t.is_empty() { cur } else { t }
                        })
                        .on_change(move |new_str: &str| {
                            text_val.set(new_str.to_string());
                            let trimmed = new_str.trim();
                            if trimmed.is_empty() {
                                is_warning.set(false);
                                return;
                            }
                            match trimmed.parse::<i64>() {
                                Ok(parsed) => {
                                    let mn = min.to_i64();
                                    let mx = max.to_i64();
                                    let clamped = parsed.clamp(mn, mx);
                                    let typed = T::from_i64(clamped);
                                    value.set(typed);
                                    if parsed != clamped {
                                        is_warning.set(true);
                                    } else {
                                        is_warning.set(false);
                                    }
                                    commit_cb_input(typed);
                                }
                                Err(_) => {
                                    is_warning.set(true);
                                }
                            }
                        }),
                )
                // Optional suffix
                .child(when(
                    move || suffix.is_some(),
                    move || {
                        text(suffix.unwrap_or_default())
                            .text_xs()
                            .text_color(colors::TEXT_MUTED)
                    },
                ))
                // Stepper column (▲ / ▼)
                .child(
                    view()
                        .flex_col()
                        .items_center()
                        .gap(px(1.0))
                        // Increment button
                        .child(
                            button()
                                .px(px(3.0))
                                .py(px(1.0))
                                .rounded_sm()
                                .bg(colors::BG_BTN_SECONDARY)
                                .active(move |s| s.bg(colors::BG_BTN_SECONDARY_ACTIVE))
                                .on_press(move |_: &()| {
                                    let cur = value.get().to_i64();
                                    let next = (cur + step.to_i64()).min(max.to_i64());
                                    let typed = T::from_i64(next);
                                    value.set(typed);
                                    text_val.set(next.to_string());
                                    is_warning.set(false);
                                    commit_cb_inc(typed);
                                })
                                .child(text("▲").text_xs().text_color(colors::TEXT_MUTED)),
                        )
                        // Decrement button
                        .child(
                            button()
                                .px(px(3.0))
                                .py(px(1.0))
                                .rounded_sm()
                                .bg(colors::BG_BTN_SECONDARY)
                                .active(move |s| s.bg(colors::BG_BTN_SECONDARY_ACTIVE))
                                .on_press(move |_: &()| {
                                    let cur = value.get().to_i64();
                                    let next = (cur - step.to_i64()).max(min.to_i64());
                                    let typed = T::from_i64(next);
                                    value.set(typed);
                                    text_val.set(next.to_string());
                                    is_warning.set(false);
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
}
