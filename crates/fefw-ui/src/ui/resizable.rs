//! Native horizontal split panels with the workbench's shared divider treatment.

use nsh_base::{ResizablePanelElement, ResizablePanelGroupElement, h_resizable, resizable_panel};
use nsh_core::prelude::*;

/// Builds a horizontal split with a hairline handle and native resize semantics.
pub fn ui_resizable() -> ResizablePanelGroupElement {
    h_resizable()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .handle_class("w-px bg-border group-hover:bg-ring group-active:bg-primary")
}

/// Builds a shrinking panel; its caller supplies its preferred size and size range.
pub fn ui_resizable_panel() -> ResizablePanelElement {
    resizable_panel().min_size(px(0.0))
}
