# Headless UI Automation

This document owns headless measurement methods, tested UI environments and evidence limits.
Rust suites mount the production interface through `nsh_testing::Headless` without a display
server. The [testing guide](README.md) owns verification strategy and risk coverage; production
interaction conditions are defined by the architecture's shared UI and presentation contracts.

## Test composition and isolation

Tests drive real mounted controls and inspect engine layout, focus, native dialog state and
retained identity. Fixtures provide synthetic saves, isolated application/history directories and,
where required, schema-v2 catalog archives. Native-resource lifetime remains attached to the app
and outstanding workers so teardown cannot remove storage still used by a database or job.

Actions and assertions are separated by observable settling: restored draft values, pane content,
row order and measured layout. A passing intermediate frame is not treated as the completed state.
File switches and locale/theme changes are tested on retained inputs; workspace replacement is
tested for disposal of the previous per-file contexts.

## Measurement matrix

| Dimension | Exercised environment |
| --- | --- |
| Main layout and locale | 800×600, 1000×720, 1180×740 and 1280×800; all three shipped UI locales |
| Appearance | Light/Dark resolved native theme values, classes and retained controls |
| Preference text scaling | 100%, 140% and 200% at 800×600 in all three UI locales and both appearances; text remains inside the panel and Select triggers |
| Desktop chrome | Representative title-bar/safe-area events and scaling factors injected into the editor Window |
| Cold startup | Initial and saved placement before a test resize or appearance change |
| Dense data | Virtual tables/lists with bounded mounted nodes, including a 10,000-row table source |

Individual scenarios exercise their relevant subset; the table does not claim every test runs the
full cross-product. Layout, domain-table and context scenarios also observe stable header, pager,
row and input identities during filtering, paging and navigation.

## Geometric oracle

Measurements use the actual layout tree rather than OCR:

| Measurement | Assertion and boundary |
| --- | --- |
| Window overflow | Nonempty visible-band text stays within horizontal window edges. This does not scan every ancestor or establish vertical unclipping. |
| Panel containment | Targeted Sheet, form, row and navigation checks compare measured child/panel bounds. Horizontal edges allow 0.5 logical-point tolerance. |
| Disjoint controls | Adjacent tabs and commit controls have at most 0.5 logical-point overlap on at least one axis. |
| Pinned versus scrolling regions | Navigation/actions remain in their required viewport region; scrollable content is assessed according to its own panel. |
| Shared Select popups | Slot/appearance/language lists match their trigger width and open below when room permits; long filenames stay on one line with full accessible names, hover text and selection preserved. |
| Platform safety | Input and button/action test-ID nodes are checked against reserved chrome, with additional sidebar/pinned-control geometry checks. This is not an exhaustive action scan. |

The common helpers include `assert_no_overflow`, `assert_contained`,
`assert_panel_text_is_contained_and_disjoint` and `assert_safe_insets`. Their names do not widen
the measured coverage beyond the rows above. New geometry regressions need a panel-specific
assertion when window-level bounds are insufficient.

## Virtualization and paint-starvation guards

Dense fixtures assert mounted `LayoutNode` budgets with `assert_node_budget`. At a fixed viewport,
mounting remains bounded as source size grows; a large result page must not mount every row.
These checks cover the exercised tables/lists and help guard paint starvation. They do not measure
frame time, guarantee all-save performance or provide a bound independent of viewport size.

## Interaction and feedback oracles

| Concern | Observed evidence |
| --- | --- |
| Draft lifecycle | Exact retained/rejected text, correction/cancellation, revision notifications and owning file/session |
| Navigation and focus | Stable selection identity, locate routes, current overlay return target and retained inputs |
| Native confirmation | `pending_dialog` and `DialogAnswer`, with semantic button text rather than platform button order |
| Modal boundary | Rendered Sheet ancestry, forward/reverse Tab wrapping, dismissal and unchanged background data |
| History and workspace actions | Real history repository state, selected-version actions, cancellation, restore blockers and operation completion |
| Catalog presentation | Duplicate-name disambiguation, locale-reordered identity, bounded descriptions and typed missing/control states |
| Reactive feedback | Theme/label changes without remounting controls, keyboard appearance/language Select navigation and popup dismissal, preference persistence failure/retry with retained selection, typed error presentation and toast timing/hover behavior |

Native confirmations use manual dialog answering when needed. They are not assumed to appear as
an ordinary rendered modal. Source-boundary checks separately enforce shared-control composition,
keyboard ownership, named geometry and icon policy; interaction tests observe actual behavior.

## Native styles and separate platform evidence

Theme scenarios inspect resolved native mount styles as well as selectors and node identity.
Contrast and icon checks enforce their production contracts, but resolved styles are not pixels.
The shared-control gallery and isolated native host supply local rendering evidence.

Native scripts operate a real window, including cold-start capture and keyboard workflows, for
one configured language/theme/size per run. Their screenshots complement headless geometry;
neither tree assertions nor screenshots establish VoiceOver or another screen reader's behavior.
Headless CI requires no display server or OS accessibility permission. Native setup and runnable
recipes are maintained in [Tools](../../tools/README.md) and the visual tool README.

## Implementation entry points

`crates/fefw-ui/tests/` owns UI suites; `tests/support/` owns fixtures and geometry helpers.
`tools/ui-visual/tests/` owns independent native scripts. Keep these entry points, runnable commands
and described evidence current when suites move, split or change coverage; do not duplicate a
suite-by-file index here.
