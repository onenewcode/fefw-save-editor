# Editor UI Components (`fefw-ui`)

`crates/fefw-ui/src/ui/{catalog_picker,readonly_state,action_error}.rs` provide presentation-only
editor primitives. They own interaction state, focus and typed status presentation; they do not
own a save, writer, catalog rule set, or application operation. `ui/mod.rs` registers the modules
and re-exports their public types. `ui/input.rs` adds the shared invalid-input variant.

## Catalog picker

`CatalogPickerModel<Binding, Target, Id>` is a save-agnostic state machine. It carries the typed
request (`PickerRequest`), trigger identity (`PickerTriggerId`), query text and `QueryGeneration`,
result status, directory size, highlight, selected candidate and focus. `CatalogSnapshotId` is
part of every request and result identity.

Observable behavior:

- `CatalogPickerStatus` distinguishes loading, ready, empty, failed and unknown.
- `CatalogEmptyState` distinguishes an empty catalog directory from no matches for a non-empty
  directory; `CatalogPickerModel::directory_size()` supplies the distinction.
- `CandidateAvailability` distinguishes available, disabled and unknown candidates. A disabled
  candidate carries no reason subtype; unknown candidates keep their typed reason because the
  missing metadata still affects what the row can state.
- `apply_search_outcome` accepts a result only when the request, query generation, query text and
  catalog snapshot still match. Delayed results for an older request or generation are discarded.
- `select_index` chooses an available candidate; `confirm` requires an explicit confirmable
  selection. Choosing a candidate is not a write.
- `dismiss_if_stale` closes the picker with `PickerCloseReason::StaleRequest` when its request no
  longer matches the caller context.

Keyboard/focus behavior:

- The search field receives focus on first layout.
- Up/Down move the highlight, Home/End move to first/last candidate, and Enter chooses the
  highlighted available candidate while focus is in the search field.
- Tab/Shift+Tab cycle `Search -> PrimaryAction -> Cancel`; Enter on the primary action confirms,
  and Enter on Cancel dismisses.
- Escape closes with `PickerCloseReason::Escape`.
- Candidate rows are not extra Tab stops. The dismissal returns the original `PickerTriggerId`
  so the owning pane can restore its trigger's focus.

The rendered `catalog_picker` keeps the shell, search field and actions mounted while only the
result region reacts. It uses a dialog role, a listbox/option result region, explicit disabled
semantics, a visible focus outline and `test_id`s for option rows. `picker_row_role` separates
highlight from explicit selection: highlight is exposed through `AccessibilityCurrent::True` plus
border/background changes, while selection uses `AccessibilityState::selected`. Arrow movement
repaints immediately without changing the confirmable candidate. Disabled and unknown rows stay
visible and keep native disabled semantics; a disabled row uses the shared disabled label while an
unknown row states its typed reason. Accessible row labels contain the candidate and that text, not
hard-coded English role words.

## Read-only and unknown states

`ReadOnlyState` is a shared format-safety presentation with three variants:

- `Editable` — the owner established format safety and admits the edit action;
- `ReadOnly { reason }` with protected, unsupported-format, capability, busy and external-change
  reasons;
- `Unknown { reason }` with unrecognized-format, missing-metadata, unknown-value and missing-catalog
  reasons.

There is no evidence-required variant: a state is either editable or it names a concrete
format-safety reason.

`ReadOnlyState::is_editable`, `is_blocked`, `tone`, `title` and `detail` expose typed behavior.
`ui_readonly_state` renders a compact summary row; editable state renders no row.
`ui_readonly_state_signal` is the reactive form. Both take category text from `ReadOnlyStateLabels`
and use the typed English detail as the default fallback. `ui_readonly_state_with_localizer` and
`ui_readonly_state_signal_with_localizer` accept a caller-owned `ReadOnlyStateLocalizer`: the
calling composition root maps registered reason keys to translated templates. The component fills
the typed placeholders (`{subject}`, `{format}`, `{action}`, `{request_id}` and `{language}`) from
`ReadOnlyState`, so translations never render raw placeholder names. Titles use the localized
`editor.readonly.{editable,read_only,unknown}` keys; a missing translation falls back to the typed
text. Semantic colors use `StateTone` and `AdaptiveColor` tokens.

## Action errors

`ActionError` keeps a machine-readable error class plus recovery context:

- stale target/binding/revision/plan/completion;
- capability state;
- validation, including retained raw input;
- busy, unsettled drafts and IME composition;
- unavailable/stale catalog queries;
- codec read-back, integrity, persistence and external-change failures.

`ActionError::kind`, `recovery`, `tone`, `detail` and `preserves_draft` let a view choose an
affordance without parsing text. `ui_action_error` renders an alert row; `ui_action_error_signal`
uses `when` so `None` removes the row without rebuilding the surrounding form. Both take category
labels from `ActionErrorLabels` and use typed English detail as the default fallback.
`ui_action_error_with_localizer` and `ui_action_error_signal_with_localizer` accept an
`ActionErrorLocalizer`; the caller maps registered `editor.action_error.*` keys to translated text,
and the component fills the typed placeholders (`{field}`, `{minimum}`, `{maximum}`, `{requested}`,
`{available}`, `{owners}`, `{request_id}`, `{stage}`, `{detail}`, `{subject}` and capability
fields). Codec read-back, integrity, persistence and external-change failures use their specific
detail keys rather than the generic failure label. A missing translation falls back to the typed
detail.

## Invalid input

`text_input_with_error(label, placeholder, value, error)` adds to the existing input family:

- `error = Some(message)` sets the native invalid accessibility state and the error border;
- the focus ring remains a separate outline, so keyboard focus and validation feedback stay
  visible together;
- the caller owns raw text and error lifetime; the control does not clear or rewrite the draft.

`text_input_with_error` uses the native invalid accessibility state and a validation border;
the translated error message is supplied by the caller (`editor.action_error.*` or a
feature-specific key).

## Theme tokens

The primitives use semantic `AdaptiveColor` tokens and spacing constants:

- `colors::BORDER_ERROR`, `BORDER_WARNING`, `BORDER_INFO`;
- `colors::STATUS_*`, `BG_CARD_SUBTLE`, `TEXT_*`, `BORDER_FOCUS`;
- `spacing::{SURFACE_INSET, CONTROL_GAP, SECTION_GAP, ROW_INSET}`.

The theme contrast tests require at least 3:1 for the new error/warning/info boundaries on every
shipped data surface in both light and dark modes. These are boundary tokens, not text contrast
evidence for every future label.

## Tests and limits

`crates/fefw-ui/tests/editor_shared_ui_contract.rs` covers:

- picker loading/empty/failure/unknown/disabled states;
- explicit selection plus primary-action confirmation and Escape trigger identity;
- stale query/context result rejection;
- typed read-only/action-error recovery and draft preservation;
- dense-row projection caching across page changes.

`crates/fefw-ui/tests/editor_shared_ui_render_contract.rs` mounts the shared picker headlessly
and covers real arrow/Enter highlight-versus-selection transitions, injected reason text, and the
two rendered empty states, including explicit override precedence. It also checks the localized
detail hooks on read-only and action-error rows, typed placeholder substitution in `en-US`,
`zh-CN` and `ja-JP`, and the three-level empty-label precedence.

The tests are model/contract tests. Native visual appearance, platform keyboard behavior, screen
readers, long translations, layout at every width and real save/game semantics remain separately
unverified.

## Locale registration and adapter handoff

The `editor.*` locale keys ship in `en-US`, `zh-CN`, and `ja-JP`. The key surface lives in
`crates/fefw-ui/src/i18n/editor_keys.rs` and maps the existing `CatalogPickerLabels`,
`ReadOnlyStateLabels`, and `ActionErrorLabels` fields to stable keys:

- picker title/search/loading/empty/failed/unknown/choose/cancel;
- empty-directory vs no-matches;
- the disabled candidate label, unknown candidate reasons and query failures;
- editable/read-only/unknown labels with typed reasons;
- action-error class, recovery, stale, and validation reasons, including
  `drafts_unsettled`/`drafts_unsettled_one`.

The key surface is exposed from `fefw_ui::i18n` via the label-key structs and reason accessors
(`catalog_picker_label_keys`, `readonly_state_label_keys`, `action_error_label_keys`), so callers
can accept translated values through their adapters without importing locale files directly.

The shared components accept caller-owned adapters instead of a UI-localization dependency:
`CatalogPickerProps::localizer`, `ui_readonly_state_with_localizer`, and
`ui_action_error_with_localizer` (plus their signal variants). These are injection points only: the
composition root owns real call-site wiring, including forwarding registered keys to `UiI18n::t`.
When no adapter or translation is available, the typed English fallback remains. Existing
constructors and label structs stay compatible.

The picker's empty-directory/no-matches distinction is rendered through
`editor.picker.empty_directory` and `editor.picker.empty_no_matches`; the caller may override either
string via `empty_directory_label` / `empty_no_matches_label`. Precedence is explicit override,
then the localized key, then the corresponding `CatalogPickerLabels.empty_directory` /
`empty_no_matches` value; the generic `empty` label is only the non-typed fallback. Contract tests
prove the two paths and this precedence. The composition root must pass the translation adapter and
any label overrides at the real call sites. These components do not import locale files, register
keys, or change root modules; locale and i18n registration stay with the app root.
