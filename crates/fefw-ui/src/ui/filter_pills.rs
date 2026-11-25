//! Reusable category filter pills bar component for data exploration views.

use nsh_core::prelude::*;

use crate::theme::colors;
use crate::ui::{segmented_container, segmented_item};

/// Renders a horizontal bar of clickable filter pills with active state indication.
pub fn category_filter_bar<S: AsRef<str>>(
    categories: &[S],
    active_cat: Signal<usize>,
    page_sig: Option<Signal<usize>>,
) -> impl IntoElement {
    let mut bar = segmented_container().flex_1().min_w(px(0.0));
    for (idx, cat) in categories.iter().enumerate() {
        let label = cat.as_ref().to_string();
        let is_selected = move || active_cat.get() == idx;
        bar = bar.child(segmented_item(
            is_selected,
            view().min_w(px(0.0)).child(
                text(label)
                    .truncate()
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .number_of_lines(1u32)
                    .text_color(move || {
                        if is_selected() {
                            colors::TEXT_ON_PRIMARY
                        } else {
                            colors::TEXT_SECONDARY
                        }
                    }),
            ),
            move || {
                active_cat.set(idx);
                if let Some(page) = page_sig {
                    page.set(0);
                }
            },
        ));
    }
    bar
}
