# Headless UI Automation Architecture

The project verifies user interface behavior, geometric layout invariants, and rendering performance
entirely natively in Rust using `nsh_testing::Headless`. It replaces flaky external visual probes
(Python, Swift, OCR, X11/macOS TCC permissions) with deterministic, fast, zero-dependency test suites.

## Test Suites

All UI automation runs under standard `cargo test` in CI and local developer workstations:

| Suite | File | What it checks |
| --- | --- | --- |
| Editor Workflows | `tests/headless_editor_workflows.rs` | Unit roster, convoy, economy, supports, flags, draft lifecycles, and picker dialogs |
| Workspace Workflows | `tests/headless_workspace_workflows.rs` | Folder switching, slot selection, dirty guards, and session retention |
| Layout & Locale Contracts | `tests/headless_layout_and_locale.rs` | Multi-resolution responsive viewports (800×600, 1000×720, 1280×840) and localization |
| Performance & Node Budgets | `tests/headless_performance_and_budget.rs` | Active `LayoutNode` counts on dense views, preventing paint starvation |
| History Workflows | `tests/headless_history_workflows.rs` | Version history catalog, selection-gated compare/restore/export/delete against a real `HistoryRepository`, filtered delete confirmation, and the restore draft blocker |
| UI Navigation | `tests/headless_ui_workflows.rs` | Welcome screen, keyboard navigation, settings dialog |

## Architectural Pillars

### 1. Geometric Layout Oracle

Instead of capturing screen pixels and applying OCR heuristics, the headless engine directly inspects
the actual layout tree (`headless.screen().layout_nodes()`):

- **AABB Containment**: Every visible text node must fit entirely inside its parent container and the
  window boundaries:
  $$\text{bounds.origin.x} \ge \text{panel.origin.x} - 0.5$$
  $$\text{bounds.origin.x} + \text{bounds.size.width} \le \text{panel.origin.x} + \text{panel.size.width} + 0.5$$
- **Mutual Disjointness**: Text nodes within a card or toolbar must not overlap:
  $$\text{overlap}_x \le 0.5 \lor \text{overlap}_y \le 0.5$$
- **Multi-Resolution Responsiveness**: Tested at compact (800×600), typical (1000×720), and desktop
  (1280×840) viewports to guarantee no horizontal or vertical clipping.

### 2. Virtualization Node Budget & Paint Starvation Guards

Large datasets (e.g. 1,329 convoy slots, 1,000+ story flags) must be virtualized or paginated to
prevent the layout engine from suffering paint starvation:

- `assert_node_budget(&headless, max_nodes, context)` validates that mounted nodes remain bounded
  ($O(1)$ with respect to total dataset size).
- Any linear regression that un-virtualizes large lists triggers immediate failure in CI.

### 3. System Inset & Chrome Safety

- `assert_safe_insets(&headless, reserved_w, reserved_h, context)` verifies that interactive
  controls (buttons, dropdowns, inputs) do not collide with platform chrome (such as macOS top-left
  traffic light controls).

### 4. Cross-Platform Keyboard & Interaction Semantics

- Shortcut actions (`Save`, `Close`) map to platform-appropriate modifiers (`cmd` on macOS,
  `ctrl` on Linux and Windows).
- All interactions execute headlessly in CI without requiring an active display server or OS-level
  accessibility permissions.
