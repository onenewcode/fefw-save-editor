//! Retained table header and pager surrounding a keyed, recycling row viewport.

use std::rc::Rc;

use nsh_core::prelude::*;

use crate::theme::{colors, layout};
use crate::ui::{ButtonSize, ButtonVariant, ui_button};

/// Column label and optional logical width; flexible columns share the remaining space.
#[derive(Debug, Clone, PartialEq)]
pub struct TableColumnDef {
    pub title: String,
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

pub type RowRenderer<T> = Box<dyn Fn(Memo<Option<T>>, Memo<usize>) -> View>;
pub type RowKey<T> = Box<dyn Fn(&T) -> String>;

/// Localized table copy, updated independently of the mounted controls.
#[derive(Debug, Clone, PartialEq)]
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

impl DataTableLabels {
    /// Builds the shared pager copy, leaving only the empty-filter message to the owner.
    pub fn localized(empty_message: impl Into<String>, text: impl Fn(&str) -> String) -> Self {
        Self {
            empty_message: empty_message.into(),
            summary_template: text("table.summary"),
            rows: text("table.rows"),
            page_template: text("table.page"),
            first: text("table.first"),
            previous: text("table.previous"),
            next: text("table.next"),
            last: text("table.last"),
        }
    }
}

/// Reactive projections keep search, sorting, paging and locale changes inside one table.
pub struct DataTableProps<T: Clone + PartialEq + 'static> {
    pub columns: Memo<Vec<TableColumnDef>>,
    pub items: Memo<Vec<T>>,
    pub current_page: Signal<usize>,
    pub page_size: Signal<usize>,
    pub labels: Memo<DataTableLabels>,
    pub row_key: RowKey<T>,
    pub render_row: RowRenderer<T>,
}

pub type ProjectionCache<K, T> = std::cell::RefCell<Option<(K, Vec<T>)>>;

/// Reuses an expensive projection until one of its source inputs changes.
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
        .fold(template.to_owned(), |output, (key, value)| {
            output.replace(&format!("{{{key}}}"), value)
        })
}

/// Builds the table once and recycles only rows near the viewport.
pub fn ui_data_table<T: Clone + PartialEq + 'static>(props: DataTableProps<T>) -> impl IntoElement {
    let DataTableProps {
        columns,
        items,
        current_page,
        page_size,
        labels,
        row_key,
        render_row,
    } = props;
    let list_ref = element_ref();
    let total = computed(move || items.with(Vec::len));
    let total_pages = computed(move || page_count(total.get(), page_size.get()));
    let page_rows = computed(move || {
        let size = page_size.get().max(1);
        let start = current_page.get().min(total_pages.get() - 1) * size;
        items.with(|rows| {
            rows.iter()
                .skip(start)
                .take(size)
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let row_key = Rc::new(row_key);
    let render_row = Rc::new(render_row);
    let keys = Rc::clone(&row_key);
    effect(move || {
        let last_page = total_pages.get() - 1;
        if current_page.get() > last_page {
            current_page.set(last_page);
        }
    });
    effect(move || {
        let _ = current_page.get();
        let _ = page_size.get();
        list_ref.scroll_to_offset(px(0.0), false);
    });

    let header = view()
        .test_id("data-table-header")
        .flex_row()
        .items_center()
        .px_3()
        .py_2()
        .gap_2()
        .bg(colors::BG_CONTROL_TRACK)
        .border_b(px(1.0))
        .border_color(colors::BORDER_SUBTLE)
        .child(each(
            move || columns.get().into_iter().enumerate().collect::<Vec<_>>(),
            |(index, _)| *index,
            |column, _| {
                view()
                    .min_w(px(0.0))
                    .style_with(move |style| match column.with(|(_, column)| column.width) {
                        Some(width) => style.w(px(width)).flex_none(),
                        None => style.flex_1(),
                    })
                    .child(
                        text(move || column.with(|(_, column)| column.title.clone()))
                            .truncate()
                            .number_of_lines(1u32)
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(colors::TEXT_MUTED),
                    )
            },
        ));

    let body = virtual_list(
        move || page_rows.with(Vec::len),
        move |position| {
            let render_row = Rc::clone(&render_row);
            let row_key = Rc::clone(&row_key);
            let row = computed(move || page_rows.with(|rows| rows.get(position.index()).cloned()));
            let identity =
                computed(move || row.with(|item| item.as_ref().map(|item| row_key(item))));
            let global_index =
                computed(move || current_page.get() * page_size.get().max(1) + position.index());
            view().w_full().child(dynamic(move || {
                let Some(identity) = identity.get() else {
                    return view();
                };
                untracked(|| render_row(row, global_index))
                    .test_id(&format!("data-table-row-{identity}"))
                    .w_full()
                    .h(px(layout::TABLE_ROW_HEIGHT))
                    .flex_none()
                    .min_w(px(0.0))
                    .px_3()
                    .items_center()
                    .bg(move || {
                        if global_index.get().is_multiple_of(2) {
                            colors::BG_CARD
                        } else {
                            colors::BG_CARD_SUBTLE
                        }
                    })
                    .border_b(px(1.0))
                    .border_color(colors::BORDER_SUBTLE)
            }))
        },
    )
    .keys(move || page_rows.with(|rows| rows.iter().map(|row| keys(row)).collect::<Vec<_>>()))
    .estimated_item_size(px(layout::TABLE_ROW_HEIGHT))
    .element_ref(&list_ref)
    .test_id("data-table-scroll")
    .flex_1()
    .min_h(px(0.0))
    .empty(
        view().p_4().child(
            text(move || labels.with(|labels| labels.empty_message.clone()))
                .text_sm()
                .text_color(colors::TEXT_MUTED),
        ),
    );

    let pager = view()
        .test_id("data-table-pager")
        .flex_row()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3()
        .py_2()
        .bg(colors::BG_CONTROL_TRACK)
        .border_t(px(1.0))
        .border_color(colors::BORDER_SUBTLE)
        .child(
            text(move || {
                let size = page_size.get().max(1);
                let start = current_page.get().min(total_pages.get() - 1) * size;
                labels.with(|labels| {
                    fill_template(
                        &labels.summary_template,
                        &[
                            ("start", (start + usize::from(total.get() > 0)).to_string()),
                            ("end", (start + size).min(total.get()).to_string()),
                            ("total", total.get().to_string()),
                        ],
                    )
                })
            })
            .text_xs()
            .text_color(colors::TEXT_MUTED),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    text(move || labels.with(|labels| labels.rows.clone()))
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                )
                .children([50usize, 100, 200].map(|size| {
                    ui_button(
                        size.to_string(),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || {
                            batch(|| {
                                page_size.set(size);
                                current_page.set(0);
                            });
                        },
                    )
                    .role(AccessibilityRole::Radio)
                    .selected(move || page_size.get() == size)
                    .bg(move || {
                        if page_size.get() == size {
                            colors::BG_SELECTION
                        } else {
                            colors::TRANSPARENT
                        }
                    })
                })),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    text(move || {
                        labels.with(|labels| {
                            fill_template(
                                &labels.page_template,
                                &[
                                    (
                                        "current",
                                        (current_page.get().min(total_pages.get() - 1) + 1)
                                            .to_string(),
                                    ),
                                    ("total", total_pages.get().to_string()),
                                ],
                            )
                        })
                    })
                    .text_xs()
                    .text_color(colors::TEXT_MUTED),
                )
                .child(
                    ui_button(
                        move || labels.with(|labels| labels.first.clone()),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || current_page.set(0),
                    )
                    .disabled(move || current_page.get() == 0),
                )
                .child(
                    ui_button(
                        move || labels.with(|labels| labels.previous.clone()),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || current_page.update(|page| *page = page.saturating_sub(1)),
                    )
                    .disabled(move || current_page.get() == 0),
                )
                .child(
                    ui_button(
                        move || labels.with(|labels| labels.next.clone()),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || {
                            current_page.update(|page| {
                                *page = (*page + 1).min(total_pages.get_untracked() - 1)
                            })
                        },
                    )
                    .disabled(move || current_page.get() + 1 >= total_pages.get()),
                )
                .child(
                    ui_button(
                        move || labels.with(|labels| labels.last.clone()),
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || current_page.set(total_pages.get_untracked() - 1),
                    )
                    .disabled(move || current_page.get() + 1 >= total_pages.get()),
                ),
        );

    view()
        .test_id("data-table")
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .w_full()
        .bg(colors::BG_CARD)
        .rounded_lg()
        .border_1()
        .border_color(colors::BORDER_SUBTLE)
        .child(header)
        .child(body)
        .child(pager)
}

fn page_count(total: usize, size: usize) -> usize {
    total.div_ceil(size.max(1)).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_count_handles_empty_and_partial_pages() {
        assert_eq!(page_count(0, 0), 1);
        assert_eq!(page_count(50, 50), 1);
        assert_eq!(page_count(51, 50), 2);
        assert_eq!(page_count(1329, 200), 7);
    }

    #[test]
    fn projection_rebuilds_only_when_source_changes() {
        let cache = ProjectionCache::default();
        let builds = std::cell::Cell::new(0);
        for key in [1, 1, 2] {
            assert_eq!(
                project_cached(&cache, key, || {
                    builds.set(builds.get() + 1);
                    vec![key]
                }),
                vec![key]
            );
        }
        assert_eq!(builds.get(), 2);
    }
}
