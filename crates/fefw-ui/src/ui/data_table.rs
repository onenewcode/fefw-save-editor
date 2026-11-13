//! Generic high-density paginated & scrollable DataTable component.
//!
//! Follows NSH Design Guides & Phase 3 specifications:
//! - Sticky header row with typed column specifications and explicit/flex widths
//! - Compact pagination (50 / 100 / 200 items per page) preventing UI dropped frames
//! - Subtle zebra striping (`BG_CARD` / `BG_CARD_SUBTLE`) with hover highlights
//! - Dynamic page navigation controls, bounds checking, and item count badge
//! - Empty-state fallback for zero results

use nsh_core::prelude::*;

use crate::theme::colors;
use crate::ui::{ButtonSize, ButtonVariant, ui_button};

/// Column specification for DataTable.
#[derive(Debug, Clone)]
pub struct TableColumnDef {
    pub title: String,
    /// Explicit width in pixels. If None, column expands via `flex_1()`.
    pub width: Option<f32>,
}

impl TableColumnDef {
    pub fn fixed(title: impl Into<String>, width: f32) -> Self {
        Self {
            title: title.into(),
            width: Some(width),
        }
    }

    pub fn flex(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            width: None,
        }
    }
}

/// Type alias for row rendering function.
pub type RowRenderer<T> = Box<dyn Fn(&T, usize) -> View>;

/// Properties for `ui_data_table`.
pub struct DataTableProps<T> {
    pub columns: Vec<TableColumnDef>,
    pub items: Vec<T>,
    pub current_page: Signal<usize>,
    pub page_size: Signal<usize>,
    pub empty_message: &'static str,
    pub render_row: RowRenderer<T>,
}

/// Renders a generic paginated data table with sticky header and bottom pager bar.
pub fn ui_data_table<T: 'static>(props: DataTableProps<T>) -> impl IntoElement {
    let total_items = props.items.len();
    let size = props.page_size.get().max(1);
    let total_pages = if total_items == 0 {
        1
    } else {
        total_items.div_ceil(size)
    };
    let cur_page = props.current_page.get().min(total_pages - 1);
    let start_idx = cur_page * size;
    let end_idx = (start_idx + size).min(total_items);

    // 1. Header row
    let mut header_row = view()
        .flex_row()
        .items_center()
        .px(px(10.0))
        .py(px(7.0))
        .bg(colors::BG_CARD_SUBTLE)
        .border_b(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .gap(px(8.0));

    for col in &props.columns {
        let label = text(col.title.clone())
            .text_xs()
            .font_weight(FontWeight::BOLD)
            .text_color(colors::TEXT_MUTED);

        let cell = if let Some(w) = col.width {
            view().w(px(w)).child(label)
        } else {
            view().flex_1().child(label)
        };
        header_row = header_row.child(cell);
    }

    // 2. Body rows
    let body_container = if total_items == 0 {
        view()
            .flex_col()
            .items_center()
            .justify_center()
            .py(px(40.0))
            .child(
                text(props.empty_message)
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors::TEXT_MUTED),
            )
    } else {
        let page_slice = &props.items[start_idx..end_idx];
        let mut list = view().flex_col();

        for (offset, item) in page_slice.iter().enumerate() {
            let global_idx = start_idx + offset;
            let bg_color = if global_idx.is_multiple_of(2) {
                colors::BG_CARD
            } else {
                colors::BG_CARD_SUBTLE
            };

            let row_content = (props.render_row)(item, global_idx);
            let row = view()
                .flex_row()
                .items_center()
                .px(px(10.0))
                .py(px(5.0))
                .bg(bg_color)
                .hover(|s| s.bg(colors::BG_BTN_GHOST_HOVER))
                .border_b(px(1.0))
                .border_color(colors::BORDER_SUBTLE)
                .gap(px(8.0))
                .child(row_content);

            list = list.child(row);
        }
        list
    };

    // 3. Pagination controls footer
    let cur_page_signal = props.current_page;
    let page_size_signal = props.page_size;

    let display_start = if total_items == 0 { 0 } else { start_idx + 1 };
    let summary_text = format!("Showing {display_start}–{end_idx} of {total_items} entries");
    let page_info = format!("Page {} of {}", cur_page + 1, total_pages);

    let page_sizes = [50usize, 100, 200];
    let mut size_selector = view().flex_row().items_center().gap(px(4.0));
    size_selector = size_selector.child(
        text("Rows:")
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors::TEXT_MUTED),
    );

    for &ps in &page_sizes {
        let is_selected = size == ps;
        let pill = view()
            .px(px(6.0))
            .py(px(2.0))
            .rounded_sm()
            .border(px(1.0))
            .border_color(if is_selected {
                colors::BG_BTN_PRIMARY_HOVER
            } else {
                colors::BORDER_DEFAULT
            })
            .bg(if is_selected {
                colors::BG_BTN_PRIMARY
            } else {
                colors::BG_CARD
            })
            .child(
                text(format!("{ps}"))
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(if is_selected {
                        colors::TEXT_ON_PRIMARY
                    } else {
                        colors::TEXT_MUTED
                    }),
            )
            .on_press(move |_: &()| {
                page_size_signal.set(ps);
                cur_page_signal.set(0);
            });
        size_selector = size_selector.child(pill);
    }

    let footer = view()
        .flex_row()
        .items_center()
        .justify_between()
        .px(px(10.0))
        .py(px(8.0))
        .bg(colors::BG_CARD_SUBTLE)
        .border_t(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .child(
            text(summary_text)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::TEXT_MUTED),
        )
        .child(size_selector)
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    text(page_info)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_SECONDARY),
                )
                .child(ui_button(
                    "« First",
                    ButtonVariant::Ghost,
                    ButtonSize::Sm,
                    move || {
                        if cur_page > 0 {
                            cur_page_signal.set(0);
                        }
                    },
                ))
                .child(ui_button(
                    "‹ Prev",
                    ButtonVariant::Ghost,
                    ButtonSize::Sm,
                    move || {
                        if cur_page > 0 {
                            cur_page_signal.set(cur_page - 1);
                        }
                    },
                ))
                .child(ui_button(
                    "Next ›",
                    ButtonVariant::Ghost,
                    ButtonSize::Sm,
                    move || {
                        if cur_page + 1 < total_pages {
                            cur_page_signal.set(cur_page + 1);
                        }
                    },
                ))
                .child(ui_button(
                    "Last »",
                    ButtonVariant::Ghost,
                    ButtonSize::Sm,
                    move || {
                        if cur_page + 1 < total_pages {
                            cur_page_signal.set(total_pages - 1);
                        }
                    },
                )),
        );

    // Full table container
    view()
        .flex_col()
        .w_full()
        .bg(colors::BG_CARD)
        .rounded_lg()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .child(header_row)
        .child(scroll().flex_1().child(body_container))
        .child(footer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_data_table_pagination_math() {
        assert_eq!(0usize.div_ceil(50), 0);
        assert_eq!(1usize.div_ceil(50), 1);
        assert_eq!(50usize.div_ceil(50), 1);
        assert_eq!(51usize.div_ceil(50), 2);
        assert_eq!(1329usize.div_ceil(50), 27);
        assert_eq!(1329usize.div_ceil(100), 14);
        assert_eq!(1329usize.div_ceil(200), 7);
    }

    #[test]
    fn test_column_def_builders() {
        let fixed = TableColumnDef::fixed("Test", 120.0);
        assert_eq!(fixed.title, "Test");
        assert_eq!(fixed.width, Some(120.0));

        let flex = TableColumnDef::flex("FlexCol");
        assert_eq!(flex.title, "FlexCol");
        assert_eq!(flex.width, None);
    }
}
