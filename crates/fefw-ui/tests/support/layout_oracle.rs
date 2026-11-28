//! Headless layout invariants and visual oracle assertions.
//!
//! Replaces brittle external screenshot/OCR heuristics with exact NSH layout tree
//! inspection, mathematical bounding-box geometry, and virtualization node budgets.

#![allow(dead_code)]

use std::time::{Duration, Instant};

use nsh_core::{Bounds, NodeId, Points};
use nsh_testing::{Headless, LayoutNode};

/// Asserts that no visible text node escapes the window boundaries horizontally.
pub fn assert_no_overflow(headless: &Headless, width: f32, height: f32) {
    let mut overflow = Vec::new();
    for node in headless.screen().layout_nodes() {
        let Some(layout_text) = node.text.as_ref() else {
            continue;
        };
        let text = layout_text.text.visible_text();
        let text = text.trim();
        let visible_band = node.bounds.origin.y.0 < height
            && node.bounds.origin.y.0 + node.bounds.size.height.0 > 0.0;
        if node.hidden || text.is_empty() || !visible_band {
            continue;
        }
        let bounds = layout_text.content;
        let right = bounds.origin.x.0 + bounds.size.width.0;
        if bounds.origin.x.0 < -0.5 || right > width + 0.5 {
            overflow.push(format!(
                "{text:?} at ({:.1},{:.1}) size {:.1}x{:.1}",
                bounds.origin.x.0, bounds.origin.y.0, bounds.size.width.0, bounds.size.height.0,
            ));
        }
    }
    assert!(
        overflow.is_empty(),
        "{width}x{height} visible text exceeds window horizontally: {overflow:#?}"
    );
}

/// Asserts that two bounding boxes do not overlap (allowing a 0.5pt tolerance).
pub fn assert_disjoint(
    first_label: &str,
    first: &Bounds<Points>,
    second_label: &str,
    second: &Bounds<Points>,
    context: &str,
) {
    let overlap_x = (first.origin.x.0 + first.size.width.0)
        .min(second.origin.x.0 + second.size.width.0)
        - first.origin.x.0.max(second.origin.x.0);
    let overlap_y = (first.origin.y.0 + first.size.height.0)
        .min(second.origin.y.0 + second.size.height.0)
        - first.origin.y.0.max(second.origin.y.0);
    assert!(
        overlap_x <= 0.5 || overlap_y <= 0.5,
        "{context}: {first_label:?} ({first:?}) and {second_label:?} ({second:?}) overlap by x={overlap_x:.1}, y={overlap_y:.1}"
    );
}

/// Asserts that a child bounding box is contained inside a container bounding box (with 0.5pt tolerance).
pub fn assert_contained(
    child_label: &str,
    child: &Bounds<Points>,
    container_label: &str,
    container: &Bounds<Points>,
    context: &str,
) {
    let child_right = child.origin.x.0 + child.size.width.0;
    let child_bottom = child.origin.y.0 + child.size.height.0;
    let container_right = container.origin.x.0 + container.size.width.0;
    let container_bottom = container.origin.y.0 + container.size.height.0;

    assert!(
        child.origin.x.0 >= container.origin.x.0 - 0.5
            && child_right <= container_right + 0.5
            && child.origin.y.0 >= container.origin.y.0 - 0.5
            && child_bottom <= container_bottom + 0.5,
        "{context}: {child_label:?} ({child:?}) is not fully contained in {container_label:?} ({container:?})"
    );
}

/// Asserts that all text views in `ids` inside `panel` are mutually non-overlapping and bounded.
pub fn assert_panel_text_is_contained_and_disjoint(
    nodes: &[LayoutNode],
    panel: &LayoutNode,
    inside: &[NodeId],
    context: &str,
) {
    let mut texts = Vec::new();
    for node in nodes {
        if !inside.contains(&node.id) || node.hidden {
            continue;
        }
        let Some(layout_text) = node.text.as_ref() else {
            continue;
        };
        let label = layout_text.text.visible_text().trim().to_owned();
        if label.is_empty() {
            continue;
        }
        let content = layout_text.content;
        assert_contained(&label, &content, "panel", &panel.bounds, context);
        texts.push((label, content));
    }
    for (index, (first_label, first)) in texts.iter().enumerate() {
        for (second_label, second) in &texts[index + 1..] {
            assert_disjoint(first_label, first, second_label, second, context);
        }
    }
}

/// Asserts that total mounted layout nodes stay within the given budget, preventing paint starvation.
pub fn assert_node_budget(headless: &Headless, max_nodes: usize, context: &str) {
    let node_count = headless.screen().layout_nodes().len();
    assert!(
        node_count <= max_nodes,
        "{context}: mounted node count {node_count} exceeds budget {max_nodes} (possible virtualization failure)"
    );
}

/// Asserts that no interactive element collides with the system-reserved insets (e.g., macOS window controls).
pub fn assert_safe_insets(headless: &Headless, reserved_w: f32, reserved_h: f32, context: &str) {
    for node in headless.screen().layout_nodes() {
        if node.hidden {
            continue;
        }
        let ox = node.bounds.origin.x.0;
        let oy = node.bounds.origin.y.0;
        let w = node.bounds.size.width.0;
        let h = node.bounds.size.height.0;
        if w <= 0.0 || h <= 0.0 {
            continue;
        }
        if (node.kind == nsh_core::ViewKind::Input
            || node
                .test_id
                .as_deref()
                .is_some_and(|id| id.contains("button") || id.contains("action")))
            && ox < reserved_w
            && oy < reserved_h
        {
            panic!(
                "{context}: interactive node (test_id: {:?}) at ({ox}, {oy}) encroaches on system-reserved inset {reserved_w}x{reserved_h}",
                node.test_id
            );
        }
    }
}

/// Measures the duration of an operation and asserts it finishes within the provided time budget.
pub fn assert_layout_frame_budget<F, R>(budget: Duration, context: &str, f: F) -> R
where
    F: FnOnce() -> R,
{
    let start = Instant::now();
    let result = f();
    let elapsed = start.elapsed();
    assert!(
        elapsed <= budget,
        "{context}: frame duration {elapsed:?} exceeded budget {budget:?}"
    );
    result
}
