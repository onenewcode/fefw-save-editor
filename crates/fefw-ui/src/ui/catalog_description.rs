//! Bounded description previews shared by item and skill catalog pickers.

use nsh_core::prelude::*;

use crate::state::catalog::CatalogDescription;
use crate::theme::colors;

/// Renders complete description paragraphs without expanding the picker beyond its Sheet.
pub fn catalog_description(
    descriptions: Vec<CatalogDescription>,
    empty_text: String,
    incomplete_text: String,
) -> impl IntoElement {
    let rows: Vec<_> = descriptions
        .into_iter()
        .map(|description| {
            let incomplete_text = incomplete_text.clone();
            view()
                .flex_col()
                .w_full()
                .min_w(px(0.0))
                .gap_1()
                .child(
                    text(description.title)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_PRIMARY),
                )
                .child(
                    text(description.text)
                        .text_xs()
                        .text_color(colors::TEXT_SECONDARY),
                )
                .child(when(
                    move || description.unresolved_controls,
                    move || {
                        text(incomplete_text.clone())
                            .test_id("catalog-description-incomplete")
                            .text_xs()
                            .text_color(colors::STATUS_WARNING)
                    },
                ))
                .into_element()
        })
        .collect();
    let empty = rows.is_empty();
    scroll()
        .test_id("catalog-description")
        .w_full()
        .max_h(px(160.0))
        .min_h(px(0.0))
        .child(
            view()
                .flex_col()
                .w_full()
                .min_w(px(0.0))
                .gap_2()
                .children(rows)
                .child(when(
                    move || empty,
                    move || {
                        text(empty_text.clone())
                            .text_xs()
                            .text_color(colors::TEXT_SECONDARY)
                    },
                )),
        )
}
