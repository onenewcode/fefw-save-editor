# Visual Oracle: Implemented Screenshot Heuristics

`tools/probe/visual_oracle.py` evaluates saved `audit_*.png` files. Its checks help flag
blank-looking frames, unusual geometry, and repeated images. They do not establish
semantic correctness, successful interaction, NSH design compliance, or WCAG conformance.
The following describes implemented calculations rather than the broader claims in the
script's comments and report labels.

## 1. Per-frame checks

The oracle converts each image to RGB. It rounds each channel's mean and standard
deviation to one decimal place, then computes their channel averages.

| Report check | Implemented calculation | Pass condition |
| --- | --- | --- |
| `render_integrity` | Average of rounded RGB channel standard deviations, plus dimensions | Average standard deviation > 5; width ≥ 800 and height ≥ 600 |
| `geometry_aspect_ratio` | Width divided by height | Ratio from 1.3 through 1.8 inclusive; width ≥ 1024 |
| `wcag_contrast` | WCAG relative luminance formula applied to pixels `(20, 20)` and image center; ratio rounded to two decimals | Ratio ≥ 3 **or** average standard deviation > 12 |
| `theme_detected` | Average RGB mean brightness | Always passes; label is Light when brightness > 160, otherwise Dark |
| `information_density` | Pillow `FIND_EDGES`, converted to grayscale; mean intensity rounded to two decimals | Mean intensity from 0.5 through 40 inclusive |

There is no Shannon entropy calculation, Sobel operator, normalized edge density, or
exact 1280 × 840 dimension requirement. A single screenshot also cannot measure frame
scheduling or establish the absence of paint starvation.

## 2. Scores and duplicate frames

Each of the five boolean checks has equal weight. The score is the percentage that pass,
rounded to one decimal place. `theme_detected` always contributes a passing check.
For a single frame, `rational` is true only when no check produced a finding; it is not a
70% score threshold. When there are no findings, the serialized report inserts a generic
success sentence into the `findings` list.

`audit_all_snapshots` sorts and loads only files matching `audit_*.png`. It hashes decoded
RGB bytes with **MD5**. If more than two files have the same hash, each matching frame gets
`distinct_view_rendered: false`, a duplicate-image finding, and `rational: false`.
This later check does **not** recompute the numeric score, so a frame can retain a 100%
score and still be non-rational. Identical frames are a review signal, not proof that a
particular navigation command failed; distinct frames likewise do not prove the intended
page opened.

The aggregate status is `RATIONAL` only when every frame has `rational: true`; otherwise
it is `WARNINGS_DETECTED`. With no matching files it returns `NO_SNAPSHOTS_FOUND`.

## 3. Interpretation limits

The sampled pixels are not identified text and background pairs, and the contrast check
can pass solely because of whole-image variation. It cannot certify accessible text,
focus indicators, controls, or theme contrast. Report strings such as
`compliance_standards` and `wcag_contrast` retain their current names; treat them as
heuristic output labels, not conformance claims.

For actual WCAG 2.1 validation, measure meaningful foreground/background pairs. AAA
normal text requires 7:1 and large text 4.5:1; the applicable non-text contrast criterion
for control boundaries and state indicators is 3:1. Keyboard completion, focus order,
screen-reader names and states, text scaling, and reduced motion require separate checks.
A high-variance table can satisfy the oracle while containing inaccessible text or broken
controls.

Native frame provenance must also be checked. Mock probe images are synthetic, and the
Linux driver can return a synthetic fallback frame when capture fails. A nonempty image
or passing score is not evidence the production window was captured.

## 4. Runner behavior

`run_agent.py --mode visual-audit` audits existing `audit_*.png` files and returns exit
code 0 only for aggregate `RATIONAL`, otherwise 1. If no matching files exist, it first
runs the full coordinate audit. Existing screenshots are not tied to the current binary
revision, so their freshness must be established by the person running the check.

`--mode full-audit` saves its trace and exits 0 after the scripted sequence completes;
that exit code does not assert the screenshots passed this oracle. Full-audit phase
records use `PASSED` without semantic assertions on the intended UI result. Inspect
captured states and use independent domain checks when a claim depends on a value change
or persisted file.

`tools/verify_ui.py` instead calls `audit_image` on each fresh native capture. A passed
scene requires `rational: true` and true values for all five named per-frame checks;
missing checks, false checks, non-boolean truthy values, or oracle errors cannot pass.
The runner separately checks native window identity and dimensions and requires
nonempty OCR expectations whose text is actually found in that same image. Scene
assertions are text-fragment observations, not assertions over application model or
saved-file contents.

This runner does not call `audit_all_snapshots` or apply its duplicate-MD5 failure rule.
It records decoded-pixel SHA-256 groups as diagnostics only. Neither identical nor
different pixels establish a page transition or mutation; the named assertions must
be evaluated. A visual heuristic failure returns exit 1, and missing observable
assertions leave the scene unverified with exit 2 unless another attempted check has
already failed. Even a fully passed selected plan does not certify WCAG or the complete
design acceptance matrix.
