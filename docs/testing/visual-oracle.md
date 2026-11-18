# Visual Oracle: Implemented Screenshot Heuristics

`tools/ui_verification/visual_oracle.py` evaluates the final native capture for each scene.
Its per-frame checks help flag blank-looking frames and unusual geometry. Assess semantic
correctness, interaction, NSH design compliance, and WCAG conformance with separate checks.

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

`audit_all_snapshots` sorts and loads only files matching `audit_*.png` when used directly. It hashes decoded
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

The verifier captures through its native adapter. It verifies that the final image is a new
regular file with the expected dimensions and checks the launched PID's window before and after
the observation. Those checks verify the target and image geometry. The macOS adapter rescales
the capture before the size check. The Windows adapter's screen rectangle can include occluding
windows if the capture path is reached. A score reflects the pixels it receives.

## 4. Runner behavior

`tools/verify_ui.py` calls `audit_image` on the final frame of each scene. A passed scene requires
`rational` and all five named checks to be the boolean `true`. The runner also verifies window
identity and dimensions and requires nonempty OCR expectations verified against that same image.
OCR assertions establish visible text fragments. A custom plan may separately declare region,
script, and filesystem assertions.

The native runner records decoded-pixel SHA-256 groups as diagnostics. The duplicate-MD5 rule
belongs to the standalone `audit_all_snapshots` method. The runner records failed visual booleans
before it checks for `expect_text`. If that list is empty, the scene stops as `not_verified` and
the run returns 2 unless an independent failure yields 1. When the scene reaches assertion
aggregation, a failed visual boolean yields 1. An exception raised by the oracle itself fails
the scene immediately.
