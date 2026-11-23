//! Reusable category filter pills bar component for data exploration views.

use nsh_core::prelude::*;

use crate::theme::colors;
use crate::ui::{segmented_container, segmented_item};

/// Renders a horizontal bar of clickable filter pills with active state indication.
pub fn category_filter_bar<S: AsRef<str>>(
    categories: &[S],
    active_cat: Signal<usize>,
    page_sig: Option<Signal<usize>>,
) -> View {
    let categories: Vec<String> = categories
        .iter()
        .map(|category| category.as_ref().to_owned())
        .collect();
    category_filter_bar_reactive(move || categories.clone(), active_cat, page_sig)
}

/// Keeps a fixed category set mounted while its localized labels change.
pub fn category_filter_bar_reactive(
    labels: impl Fn() -> Vec<String> + 'static,
    active_cat: Signal<usize>,
    page_sig: Option<Signal<usize>>,
) -> View {
    let labels = computed(labels);
    let mut bar = segmented_container().min_w(px(0.0));
    for idx in 0..labels.get_untracked().len() {
        let is_selected = move || active_cat.get() == idx;
        bar = bar.child(segmented_item(
            is_selected,
            text(move || labels.with(|labels| labels.get(idx).cloned().unwrap_or_default()))
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .number_of_lines(1u32)
                .text_color(move || {
                    if is_selected() {
                        colors::TEXT_ON_PRIMARY
                    } else {
                        colors::TEXT_SECONDARY
                    }
                }),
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
