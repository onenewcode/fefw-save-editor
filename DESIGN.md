# Desktop workspace shell

The toolbar is an Operate surface for a directory containing multiple save slots.
The user's instruction authorizes replacing its original layout and interactions.

## Composition

The upper band contains directory identity and the directory-level destinations, followed by
review, Save All and Settings. The lower band contains the current slot selector, adjacent
previous/next controls, and the editor's domain navigation. Both bands stay mounted while
content changes and share the content viewport's 16pt inset. The editor body starts with
its content rather than a repeated page heading.

Native window chrome supplies the product name. A loaded workspace uses directory identity
in the command band; the welcome state retains the product name. Navigation uses neutral
selection. Blue is reserved for the save commitment. Directory identity truncates with a full-path tooltip; slot titles are
available in the selector popup.

## Controls and Constraints

Use the app-owned ui layer over NSH buttons and Select. Desktop controls are 32pt high.
Spacing follows 4/8/12/16pt steps. Text uses the existing system font, 12/14pt scale and
medium weight. Colors use theme.rs's adaptive roles, including selected, hover and focus.
The 800pt window wraps groups structurally; it does not shrink text or hide commands.
The current slot and directory stay distinct in every workspace view.

## Motion inventory

| Change | Native treatment | Reduced motion |
| --- | --- | --- |
| Control hover | Color transition, DUR_INSTANT | Instant |
| Command press | Background and SCALE_PRESS | Background only |
| Navigation selection | Own-surface color transition, DUR_INSTANT | Instant |
| Slot selector opens/closes | NSH Select popup presence and focus restoration | Native reduced-motion treatment |
| Slot/name, dirty count, save status | In-place text update; no entry motion or width animation | Same |
| Save begins/ends | Stable button label/disabled state; no artificial wait | Same |
| Window reflow | Layout follows window size immediately to preserve pointer geometry | Same |
| Settings/directory dialogs | Existing native modal animation and focus return | Existing instant treatment |
| Drag, continuous animation, sound | None | None |

## Verification

Source review covers adaptive colors, shared component states, the radius and typography
scale, and the spacing/alignment of the two bands. Headless tests cover supported window
sizes, all three locales, selection, keyboard dismissal/focus restoration, slot/draft retention,
read-only availability, directory save/discard scope and failed directory replacement.

Native screenshot review of radius, typography, spacing, alignment, color, hover, pressed,
focus and motion remains unverified: Computer Use did not grant access to the isolated
FEFW Toolbar Review application. Screen-reader behavior and Windows/Linux appearance were
not verified in this session. The motion inventory above records implementation, not a
claim that every transition was observed on a real display.
