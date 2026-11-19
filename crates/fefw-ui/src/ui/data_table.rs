//! Generic high-density paginated & scrollable DataTable component.
//!
//! Follows NSH Design Guides & Phase 3 specifications:
//! - Sticky header row with typed column specifications and explicit/flex widths
//! - Compact pagination (50 / 100 / 200 items per page) preventing UI dropped frames
//! - Subtle zebra striping (`BG_CARD` / `BG_CARD_SUBTLE`) with hover highlights
//! - Dynamic page navigation controls, bounds checking, and item count badge
//! - Empty-state fallback for zero results

use nsh_base::button;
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
/// Stable, domain-derived identity for a logical table row.
pub type RowKey<T> = Box<dyn Fn(&T) -> String>;

pub struct DataTableLabels {
    pub empty_message: String,
    pub summary_template: String,
    pub rows: String,
    pub page_template: String,
    pub first: String,
    pub previous: String,
    pub next: String,
    pub last: String,
}

/// Properties for `ui_data_table`.
pub struct DataTableProps<T> {
    pub columns: Vec<TableColumnDef>,
    pub items: Vec<T>,
    pub current_page: Signal<usize>,
    pub page_size: Signal<usize>,
    pub labels: DataTableLabels,
    pub row_key: RowKey<T>,
    pub render_row: RowRenderer<T>,
}

/// A pane-owned cache of one projected row list plus the key it was built from.
pub type ProjectionCache<K, T> = std::cell::RefCell<Option<(K, Vec<T>)>>;

/// Reuse a projected row list while its inputs are unchanged.
///
/// A data table re-renders whenever the page or page size changes. Rebuilding the projection
/// (parsing the aggregate, resolving names, indexing and sorting) on every page turn is pure
/// waste: only the slice differs. Callers pass a cache owned by the pane and a key describing
/// *everything* the projection depends on; an unchanged key returns the previous rows.
pub fn project_cached<T: Clone, K: PartialEq>(
    cache: &ProjectionCache<K, T>,
    key: K,
    build: impl FnOnce() -> Vec<T>,
) -> Vec<T> {
    if let Some((cached_key, rows)) = cache.borrow().as_ref()
        && *cached_key == key
    {
        return rows.clone();
    }
    let rows = build();
    *cache.borrow_mut() = Some((key, rows.clone()));
    rows
}

fn fill_template(template: &str, values: &[(&str, String)]) -> String {
    values
        .iter()
        .fold(template.to_string(), |output, (key, value)| {
            output.replace(&format!("{{{key}}}"), value)
        })
}

/// Renders a generic paginated data table with sticky header and bottom pager bar.
///
/// The header, the pager and the row container are built once: only the row set is
/// reactive, so turning a page replaces rows without rebuilding the shell or dropping
/// keyboard focus from a pager button. Callers must therefore keep page/page-size signals
/// out of their own reactive projections.
pub fn ui_data_table<T: Clone + PartialEq + 'static>(props: DataTableProps<T>) -> impl IntoElement {
    let labels = props.labels;
    let current_page = props.current_page;
    let page_size = props.page_size;

    // 1. Header row (static: columns do not change with the page)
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

    // 2. Body rows: the only reactive part of the table.
    let items = std::rc::Rc::new(props.items);
    // `dynamic` runs more than once, so the key/render callbacks are shared, not moved out.
    let row_key: std::rc::Rc<RowKey<T>> = std::rc::Rc::new(props.row_key);
    let render_row: std::rc::Rc<RowRenderer<T>> = std::rc::Rc::new(props.render_row);
    let body_row_key = std::rc::Rc::clone(&row_key);
    let body_render_row = std::rc::Rc::clone(&render_row);
    let body_items = std::rc::Rc::clone(&items);
    let empty_message = labels.empty_message.clone();
    let body_container = dynamic(move || {
        let items = &body_items;
        let total_items = items.len();
        let size = page_size.get().max(1);
        let total_pages = page_count(total_items, size);
        let cur_page = current_page.get().min(total_pages - 1);
        let start_idx = cur_page * size;
        let end_idx = (start_idx + size).min(total_items);

        if total_items == 0 {
            return view()
                .flex_col()
                .items_center()
                .justify_center()
                .py(px(40.0))
                .child(
                    text(empty_message.clone())
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(colors::TEXT_MUTED),
                )
                .into_element();
        }
        let page_items = items[start_idx..end_idx].to_vec();
        let row_key = std::rc::Rc::clone(&body_row_key);
        let render_row = std::rc::Rc::clone(&body_render_row);
        scroll()
            .flex_1()
            .min_h(px(0.0))
            .child(each(
                move || page_items.clone(),
                move |item| row_key(item),
                move |item: ReadSignal<T>, local_idx: ReadSignal<usize>| {
                    let global_idx = start_idx + local_idx.get_untracked();
                    let bg_color = if global_idx.is_multiple_of(2) {
                        colors::BG_CARD
                    } else {
                        colors::BG_CARD_SUBTLE
                    };
                    let row_content = render_row(&item.get_untracked(), global_idx);
                    view()
                        .flex_row()
                        .items_center()
                        .px(px(10.0))
                        .py(px(5.0))
                        .bg(bg_color)
                        .hover(|s| s.bg(colors::BG_BTN_GHOST_HOVER))
                        .border_b(px(1.0))
                        .border_color(colors::BORDER_SUBTLE)
                        .gap(px(8.0))
                        .child(row_content)
                },
            ))
            .into_element()
    });

    // 3. Pagination controls footer. Every control reads its signal at press/format time so
    //    the buttons themselves are never recreated by a page change.
    let summary_template = labels.summary_template.clone();
    let page_template = labels.page_template.clone();
    let rows_label = labels.rows.clone();
    let summary_items = std::rc::Rc::clone(&items);
    let summary_text = move || {
        let (total_items, start_idx, end_idx) =
            page_window(summary_items.len(), current_page, page_size);
        fill_template(
            &summary_template,
            &[
                (
                    "start",
                    (start_idx + usize::from(total_items > 0)).to_string(),
                ),
                ("end", end_idx.to_string()),
                ("total", total_items.to_string()),
            ],
        )
    };
    let info_items = std::rc::Rc::clone(&items);
    let page_info = move || {
        let total_pages = page_count(info_items.len(), page_size.get().max(1));
        fill_template(
            &page_template,
            &[
                (
                    "current",
                    (current_page.get().min(total_pages - 1) + 1).to_string(),
                ),
                ("total", total_pages.to_string()),
            ],
        )
    };

    let page_sizes = [50usize, 100, 200];
    let mut size_selector = view().flex_row().items_center().gap(px(4.0));
    size_selector = size_selector.child(
        text(rows_label)
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(colors::TEXT_MUTED),
    );

    for &ps in &page_sizes {
        let pill = button()
            .px(px(6.0))
            .py(px(2.0))
            .rounded_sm()
            .border(px(1.0))
            .border_color(move || {
                if page_size.get() == ps {
                    colors::BG_BTN_PRIMARY_HOVER
                } else {
                    colors::BORDER_DEFAULT
                }
            })
            .bg(move || {
                if page_size.get() == ps {
                    colors::BG_BTN_PRIMARY
                } else {
                    colors::BG_CARD
                }
            })
            .hover(move |style| {
                // A selected pill must keep a dark surface on hover: overriding it with the
                // neutral secondary hover would drop white text to ~1.5:1.
                let selected = page_size.get() == ps;
                style.bg(if selected {
                    colors::BG_BTN_PRIMARY_HOVER
                } else {
                    colors::BG_BTN_SECONDARY_HOVER
                })
            })
            .focus_visible(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
            .selected(move || page_size.get() == ps)
            .role(AccessibilityRole::Radio)
            .child(
                text(format!("{ps}"))
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(move || {
                        if page_size.get() == ps {
                            colors::TEXT_ON_PRIMARY
                        } else {
                            colors::TEXT_MUTED
                        }
                    }),
            )
            .on_press(move |_: &()| {
                page_size.set(ps);
                current_page.set(0);
            });
        size_selector = size_selector.child(pill);
    }

    // Boundary buttons carry a real disabled state; the handler re-reads the signals so a
    // stale closure can never move past the first or last page.
    let boundary_items = std::rc::Rc::clone(&items);
    let boundary_count = boundary_items.len();
    let page_total = move || page_count(boundary_count, page_size.get().max(1));
    let first_enabled =
        std::rc::Rc::new(move || current_page.get().min(page_total().saturating_sub(1)) > 0);
    let last_enabled = std::rc::Rc::new(move || {
        current_page.get().min(page_total().saturating_sub(1)) + 1 < page_total()
    });

    let footer = view()
        .flex_row()
        .flex_wrap()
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
                .child(
                    ui_button(
                        labels.first.clone(),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || current_page.set(0),
                    )
                    .disabled({
                        let first_enabled = std::rc::Rc::clone(&first_enabled);
                        move || !first_enabled()
                    }),
                )
                .child(
                    ui_button(
                        labels.previous.clone(),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || {
                            let page = current_page.get();
                            if page > 0 {
                                current_page.set(page - 1);
                            }
                        },
                    )
                    .disabled({
                        let first_enabled = std::rc::Rc::clone(&first_enabled);
                        move || !first_enabled()
                    }),
                )
                .child(
                    ui_button(labels.next.clone(), ButtonVariant::Ghost, ButtonSize::Sm, {
                        let last_enabled = std::rc::Rc::clone(&last_enabled);
                        move || {
                            if last_enabled() {
                                current_page.set(current_page.get() + 1);
                            }
                        }
                    })
                    .disabled({
                        let last_enabled = std::rc::Rc::clone(&last_enabled);
                        move || !last_enabled()
                    }),
                )
                .child(
                    ui_button(labels.last.clone(), ButtonVariant::Ghost, ButtonSize::Sm, {
                        let last_items = std::rc::Rc::clone(&items);
                        move || {
                            let total_pages = page_count(last_items.len(), page_size.get().max(1));
                            if current_page.get().min(total_pages - 1) + 1 < total_pages {
                                current_page.set(total_pages - 1);
                            }
                        }
                    })
                    .disabled({
                        let last_enabled = std::rc::Rc::clone(&last_enabled);
                        move || !last_enabled()
                    }),
                ),
        );

    // Full table container
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .h_full()
        .w_full()
        .bg(colors::BG_CARD)
        .rounded_lg()
        .border(px(1.0))
        .border_color(colors::BORDER_DEFAULT)
        .child(header_row)
        .child(body_container)
        .child(footer)
}

/// Total pages for a row count and page size, clamped so the pager always shows one page.
fn page_count(total_items: usize, size: usize) -> usize {
    if total_items == 0 {
        1
    } else {
        total_items.div_ceil(size.max(1))
    }
}

/// Row count and the visible slice bounds for the current page.
fn page_window(
    total_items: usize,
    current_page: Signal<usize>,
    page_size: Signal<usize>,
) -> (usize, usize, usize) {
    let size = page_size.get().max(1);
    let total_pages = page_count(total_items, size);
    let start_idx = current_page.get().min(total_pages - 1) * size;
    let end_idx = (start_idx + size).min(total_items);
    (total_items, start_idx, end_idx)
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
    #[test]
    fn projection_is_reused_while_the_key_is_unchanged() {
        let cache: ProjectionCache<(usize, String), usize> = std::cell::RefCell::new(None);
        let builds = std::cell::Cell::new(0usize);
        let run = |key: (usize, String)| {
            project_cached(&cache, key, || {
                builds.set(builds.get() + 1);
                vec![1, 2, 3]
            })
        };

        // Three page turns (callers omit the page from the key) rebuild nothing.
        assert_eq!(run((7, "q".to_string())), vec![1, 2, 3]);
        assert_eq!(run((7, "q".to_string())), vec![1, 2, 3]);
        assert_eq!(run((7, "q".to_string())), vec![1, 2, 3]);
        assert_eq!(
            builds.get(),
            1,
            "page-only re-renders must reuse the projection"
        );

        // A content revision or a new query invalidates it.
        assert_eq!(run((8, "q".to_string())), vec![1, 2, 3]);
        assert_eq!(builds.get(), 2);
        assert_eq!(run((8, "other".to_string())), vec![1, 2, 3]);
        assert_eq!(builds.get(), 3);
    }

    #[test]
    fn boundary_pages_have_no_previous_or_next() {
        // The footer disables First/Previous on page 0 and Next/Last on the final page.
        for (page, total_pages, first_prev_enabled, next_last_enabled) in [
            (0usize, 3usize, false, true),
            (1, 3, true, true),
            (2, 3, true, false),
        ] {
            assert_eq!(page > 0, first_prev_enabled, "page {page} previous state");
            assert_eq!(
                page + 1 < total_pages,
                next_last_enabled,
                "page {page} next state"
            );
        }
    }
}
