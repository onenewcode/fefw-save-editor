# Native UI visual inspection

`tools/ui-visual` mounts the production Rust `FefwEditorSurface` in an NSH 0.7 mixed host and
captures real windows for local inspection. It is an independent, unpublished Cargo workspace,
excluded from the root workspace, CI, and pixel comparison. The Rust headless suites remain the
behavioral, layout, and performance checks.

## Prerequisites

- NSH **0.7.x** (`nsh --version`) and the Rust toolchain required by the Cargo manifests.
- The current desktop's build and display environment: Xcode Command Line Tools on macOS,
  Visual Studio Build Tools on Windows, or GTK 4.14+ and its development packages on Linux.
  On Linux without a display, run under `xvfb-run -a`; `GSK_RENDERER=cairo` is available for
  machines without a GPU.
  On a Wayland desktop with XWayland, `GDK_BACKEND=x11` selects the GTK X11 backend for
  native automation. Use it when the NSH 0.7 Wayland driver leaves input text unchanged after
  `clear`; the interactive suite checks the cleared and replacement values explicitly.
- Catalog data from `tools/fetch_data.sh`, or an absolute `FEFW_DATA_DIR` pointing to an
  existing `crates/fefw-assets/data` directory. The catalog needs the common archive and the
  `en`, `zh`, and `ja` languages.

## Run

Run these commands from the repository root. `--target` must match the current computer.

```bash
nsh test tools/ui-visual/tests/visual.test.tsx --target macos
nsh test tools/ui-visual/tests/interactive.test.tsx --target macos
nsh test tools/ui-visual/tests/preferences.test.tsx --target macos
nsh dev tools/ui-visual
```

The optional real-save copy script needs an explicit disposable source folder:

```bash
FEFW_VISUAL_COPY_DIR=/path/to/game-saves \
  nsh test tools/ui-visual/tests/copy.test.tsx --target macos
```

Each invocation captures one combination. The defaults are Simplified Chinese, the system
appearance, and the application's 1180×740 window:

| Variable | Default | Values |
| --- | --- | --- |
| `FEFW_VISUAL_LANG` | `zh-CN` | `en-US`, `zh-CN`, `ja-JP` |
| `FEFW_VISUAL_THEME` | `system` | `light`, `dark`, `system` |
| `FEFW_VISUAL_WIDTH` | `1180` | Positive integer |
| `FEFW_VISUAL_HEIGHT` | `740` | Positive integer |

Run another combination only when needed:

```bash
FEFW_VISUAL_WIDTH=800 FEFW_VISUAL_HEIGHT=600 \
  nsh test tools/ui-visual/tests/visual.test.tsx --target macos

FEFW_VISUAL_LANG=ja-JP FEFW_VISUAL_THEME=dark \
  nsh test tools/ui-visual/tests/interactive.test.tsx --target macos
```

| Script | Inspection focus |
| --- | --- |
| `visual.test.tsx` | Cold-start labels, all five domains, three unit tabs, history comparison, file details, and settings for the selected combination |
| `interactive.test.tsx` | Slot popups and read-only files, drafts and save tooltips, close/folder confirmations, catalog pickers, convoy stack-row geometry/previews, and history delete/compare |
| `preferences.test.tsx` | Slot popup, segmented appearance selection in all three modes, language popup, semantic controls and topmost Escape dismissal using the isolated synthetic catalog |
| `copy.test.tsx` | A disposable real save: every domain and a retained draft for the selected combination |

Screenshots go to `FEFW_VISUAL_OUTPUT_DIR` when set, otherwise to a fresh run under
`tools/ui-visual/.cache/ui-snap/direct/`. The native host validates and creates the output
directory before mounting the editor. Copy runs additionally require an empty output directory
and reject a source/output overlap before opening the copy.

## Fixtures

Every mounted host owns a fresh temporary directory for its saves, preferences, and history.

| Fixture | Initial state |
| --- | --- |
| `welcome` | Empty configuration with no recent folder |
| `studio` | Synthetic saves named `Auto`, `Chapter_One`, `Chapter_Two`, and `nested/Route_Ism`, a `Read_Only` raw file, plus excluded root `Global` |
| `rich` | The studio workspace with committed versions in its real `history.redb` |
| `catalog` | A synthetic two-unit save and generated `en`, `zh`, and `ja` catalogs for picker inspection |
| `copy:<path>` or `copy` with `saveDir` | Files copied into a private temporary directory before opening |

Script options are passed through `open(..., { host: { params: { fixture, lang, theme,
saveDir } } })`. The initial preferences accept `en-US`, `zh-CN`, or `ja-JP` and `light`,
`dark`, or `system`. The copy source is read-only; edits and backups belong to the temporary
copy.

## Artifacts

Inspect the PNGs at full resolution. Screenshot names end with
`<language>-<theme>-<width>x<height>`. They record the captured state, not a pass/fail pixel
baseline. Native screenshots must be captured on each platform being assessed; macOS captures
do not establish Windows or Linux rendering.

## Local verification

```bash
cargo test --manifest-path tools/ui-visual/Cargo.toml
cargo fmt --manifest-path tools/ui-visual/Cargo.toml --check
cargo clippy --manifest-path tools/ui-visual/Cargo.toml --all-targets -- -D warnings
nsh check tools/ui-visual
```
