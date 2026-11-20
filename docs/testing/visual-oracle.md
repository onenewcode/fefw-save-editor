# Screenshot Heuristics

`tools/ui_verification/visual_oracle.py` applies inexpensive heuristics to one captured frame.
The check name `wcag_contrast` is retained for compatibility; the calculation is not a WCAG
conformance test.

| Check | Calculation | Pass condition |
| --- | --- | --- |
| `render_integrity` | Average RGB channel standard deviation and image size | Standard deviation > 5; at least 800×600 |
| `geometry_aspect_ratio` | Width divided by height | Ratio 1.3–1.9; at least 800×600 |
| `wcag_contrast` | Luminance range in a 64×64 thumbnail | Frame standard deviation > 5 and range ratio ≥ 3:1 |
| `theme_detected` | Mean RGB brightness | Always passes; reports Light above 160, otherwise Dark |
| `information_density` | Mean intensity after Pillow `FIND_EDGES` | 0.5–40 |

When Light or Dark is requested, the oracle also checks that the reported brightness label matches.
The score is the percentage of passing checks. A frame is rational only when it has no findings.

These values describe whole-frame pixels. They do not measure text/background pairs, establish
WCAG or AAA contrast, prove that an interaction caused a change, or assess layout quality. The
runner groups identical decoded-pixel SHA-256 hashes as diagnostics only.
