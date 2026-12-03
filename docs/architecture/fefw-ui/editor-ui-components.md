# Editor UI Components (`fefw-ui`)

Shared editor controls own presentation interaction, focus and typed feedback. They do not own
saves, writers, catalog rules or application operations. This document owns shared interaction
conditions; Presentation describes their composition and lifetime in the editor.

## Catalog choices and descriptions

Unit creation, inventory, skills and convoy share one reactive search field and keyed virtual
choices. Selection and keyboard highlight use entity IDs across translated sorting. Equal labels
receive a discriminator without merging distinct entities. Selection and Return preview a result;
the owning feature separately validates and applies it. Unknown/unavailable candidates remain
inspectable while their Apply action stays disabled.

The selected ID and current choices derive the preview without a second synchronized candidate
state. Character/class selection can attach its additional selection work to the same renderer.

Descriptions occupy a bounded scrolling region, preserve paragraphs and render the catalog's
typed text states. Opaque control tokens retain their positions through localized placeholders;
raw bytes and extraction field names are not UI labels. Text-state definitions and raw/token
preservation belong to Game Catalog Data.

## Typed safety and recovery feedback

| State | Presentation contract |
| --- | --- |
| Editable | No blocking summary row. |
| Read-only | Informational tone with a concrete protected, unsupported, capability, busy or external-change reason. |
| Unknown | Warning tone for unrecognized format, metadata, value or catalog state. |

There is no separate evidence-required state. Typed reasons supply the subject, action and recovery
context; views do not infer permission by parsing display text.

Action errors distinguish stale targets/plans/completions, capability failures, validation, busy or
unsettled/IME drafts, catalog queries, codec read-back, integrity, persistence and external changes.
The typed class, recovery and draft-preservation fields determine the affordance. Clearing an error
removes its alert row without rebuilding the surrounding form. Already-localized adapter failures
use the same layout without guessing a typed cause from their message. The root owns dismissal.

Registered `editor.*` templates ship in `en-US`, `zh-CN` and `ja-JP`. Localization maps typed keys
once and fills placeholders from typed values; missing translations retain the typed English
fallback. No raw placeholder names should reach a completed feedback message.

## Input and draft contract

One optional raw draft determines a numeric input's displayed text and validation. Enter and
steppers share the commit path. Rejection preserves the confirmed value and exact submitted text,
including whitespace and leading zeros, so the mounted field and shared draft table agree.

Invalid inputs expose native invalid accessibility state and a validation border. Keyboard focus
uses a separate outline. The caller owns draft/error lifetime; a control does not silently clear
or rewrite its draft. Language-dependent labels, hints and placeholders update reactively without
remounting inputs. Stepper availability updates the existing buttons.

Escape cancels a draft only while its input has focus; that binding is disposed on blur and accepts
input keystrokes. Native overlays own Escape dismissal and focus containment, with no app-global
Escape dispatcher. Sheets contain forward/reverse Tab navigation and restore trigger focus;
semantic return targets resolve the current trigger after navigation or breakpoint changes.

Compact numeric controls hide ordinary range hints unless explicitly requested. An invalid draft
can reveal the accepted range in the same hint; unit suffixes remain independent of error feedback.

## Stable tables and overlays

Tables retain header, pager and list across filtering/paging and mount only visible keyed cells.
Recycled rows resolve the current stable key; value and locale changes update bindings without
replacing focused controls. A bounded result page is not permission to mount its entire row set.

The shared dense table owns 34pt rows and outer cell insets. Selectable-row styling adds no second
padding layer; roster density remains separate. Convoy's fixed numeric/action lanes do not shrink, while
long names truncate with complete descriptions available through tooltip, accessible name and
inspector. Filter groups wrap at natural label widths; bounded radio choices wrap their content.

Sheets use NSH's native modal boundary. Shared resizable panels publish resize completion for
preference persistence.

The shared workspace Select opens beside its trigger without covering it, below when space
permits and on the opposite side when required. Its popup follows the trigger width; available
space bounds the native scrolling list. Option labels stay on one line, with full titles in
accessible names and hover tooltips. Triggers retain a 32pt minimum and grow with text size.
Open, hovered, pressed, selected, focused and disabled states use the existing semantic tokens;
native Select owns keyboard navigation, selection, dismissal and focus return.

## Native preferences

Settings aligns Appearance, Language and Application log rows above version/platform metadata and
the repository link. Appearance is a one-Tab-stop segmented radio group navigated with arrow keys;
Language is a native Select opened and confirmed with Enter, with arrows to navigate. The rows
share a control lane and stack labels above controls at larger text scales.

"Open log" uses the system text handler; "Show log folder" uses the file manager. Both actions
are named and keyboard accessible. A missing log disables only "Open log"; startup and launch
errors appear inline, and the folder action remains available after a logging startup failure. The
dialog does not expose the log path.
Native dialog and Select boundaries own containment, topmost Escape dismissal and focus return.

Both preferences apply immediately through the existing preference state owner. Language changes
validate the interface/catalog pair before publication; rejection keeps the previous language and
shows an adjacent error. A configuration write failure retains the applied session value, replaces
the header's automatic-save explanation and exposes inline retry. Successful retry clears the
error. Ordinary successful preference changes emit no success toast, since selection and translated
content already show the result. These transitions retain the language Select and editor inputs.

Settings composes the editor dialog, shared radio group, workspace Select and buttons, using the
workbench's theme tokens rather than a separate palette.

## Theme and icon contract

One dual-appearance semantic palette supplies native `theme()` bindings and utility classes.
System/Light/Dark changes preserve mounted controls. Font families remain platform-resolved;
semantic `AdaptiveColor` tokens and shared spacing replace feature-local color literals.

Contrast checks require at least 7:1 for primary/muted/status text on data, popover, sidebar,
selected and interaction surfaces in both appearances, and for filled primary/destructive labels
in every state. Dedicated success/info/warning surfaces also require 7:1. Input, focus and
error/warning/info boundaries require 3:1; decorative structural hairlines use quieter tokens.
Actual palette values remain in the theme implementation rather than a second literal table.

Ghost controls have distinct hover/pressed fills; selected rows retain their surface and leading
indicator without rebuilding content. Icons use the shared currentColor SVG family, with consistent
stroke policy. Localized text and native selected/current semantics carry meaning independently
of pictographic placeholders. Reduced Motion is checked separately from color contrast.

## Implementation entry points

`crates/fefw-ui/src/ui/` owns shared controls, choices, overlays and feedback. `theme.rs` owns theme
registration, and `i18n/editor_adapters.rs` plus `i18n/editor_keys.rs` connect typed editor labels.
Keep these references current as implementations move. Behavioral, geometry and native evidence
are described in `docs/testing/`; this document does not maintain a test-file inventory.
