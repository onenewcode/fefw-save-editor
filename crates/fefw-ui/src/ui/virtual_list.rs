//! App-owned entry point for native lists with bounded, recycled rows.

use nsh_core::prelude::*;

/// Builds a full-height list; callers supply stable keys and reactive row bindings.
pub fn ui_virtual_list<Row: IntoElement>(
    count: impl IntoReactive<usize>,
    row: impl Fn(Position) -> Row + 'static,
) -> VirtualList {
    virtual_list(count, row)
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .w_full()
}
