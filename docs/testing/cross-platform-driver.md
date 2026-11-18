# Cross-Platform Desktop Verification Driver

`tools/verify_ui.py` runs on Linux/X11, macOS, and Windows through one driver and three small
platform adapters. The driver owns everything that does not differ between clients; an adapter
supplies only window discovery, input, capture, and tool preflight.

## 1. Architecture

```text
verify_ui.py
  └── ui_verification.driver.NativeDriver        process lifecycle, actions, OCR, reporting
        └── adapter (one of three)                platform primitives only
              adapter_x11.py      xdotool + ImageMagick import
              adapter_macos.py    compiled Swift probe + screencapture
              adapter_windows.py  user32/SendInput + PowerShell capture
```

- `driver.py` — `NativeDriver`, `create_driver()`, `platform_backend()`, and the
  `NativeX11Driver` alias used by regression tests. It launches exactly one child process,
  resolves a window by PID and title, maps normalized coordinates, runs actions, captures
  frames, reads text with Tesseract, and cleans up only that child.
- `adapter_base.py` — `PlatformAdapter`: the primitive contract (find/inspect/resize/activate,
  pointer/keyboard/text/scroll, capture, preflight) plus shared action semantics and verified
  pointer movement.
- `adapter_x11.py` — xdotool for windows and input, `import -window` for capture.
- `adapter_macos.py` — a compiled Swift probe (`macos_probe.swift`) for CoreGraphics window
  discovery, accessibility resizing, activation, and CGEvent input; `screencapture -l` for
  pixels; Retina captures are normalized to the window's point size.
- `adapter_windows.py` — user32 window enumeration/geometry/activation, `SendInput` for pointer,
  keys, text, and wheel, PowerShell `CopyFromScreen` for capture.
- `native_ocr.py` — Tesseract reading, TSV target location, line grouping, and grayscale
  contrast normalization so white-on-primary button labels are readable.
- `visual_oracle.py` — per-frame render/geometry/contrast/density heuristics.

Adding or fixing a client means touching one adapter. No driver stack is duplicated per OS.

## 2. Requirements per client

| Client | Window control | Capture | Input | Required tools |
| --- | --- | --- | --- | --- |
| Linux/X11 | `xdotool search/getwindowgeometry` | ImageMagick `import -window` | `xdotool` mouse/key/type | `xdotool`, `import`, `tesseract`, `DISPLAY` |
| macOS | compiled Swift probe (CoreGraphics + Accessibility) | `screencapture -l` | CGEvent through the probe | `swiftc` (Xcode CLT), `screencapture`, `tesseract`, Accessibility permission |
| Windows | user32 (`EnumWindows`, `SetWindowPos`, `SetForegroundWindow`) | PowerShell `System.Drawing.CopyFromScreen` | `SendInput` / `SetCursorPos` | `powershell`, `tesseract` |

The backend is chosen from `sys.platform`; an unknown platform reports `not_verified` before
launch. Preflight records each tool's path, SHA-256, version, and OCR language packs. Missing
tools or permissions produce exit 2 with the concrete requirement.

## 3. What a checked observation proves

Window discovery must return exactly one visible window owned by the launched PID whose title
contains the requested title. Each action re-reads that window, activates it, and confirms
activation before input. Pointer moves are verified through the platform's own pointer readback.
Captures must be new regular images matching the observed window dimensions; the window must keep
the same identity and dimensions after the observation.

These checks establish a bounded visible-state observation. They do not prove domain mutation,
save-file persistence, full keyboard access, IME behavior, screen-reader behavior, or the
complete design acceptance matrix. Reports keep every command, capture, OCR text, and heuristic
result so a claim can be audited against what actually ran.

## 4. Cleanup

The driver terminates only the child it launched and records the requested termination, any
forced kill, and the observed exit code. An unexpected exit before cleanup or an abnormal exit
during termination fails the run. Runner termination is not a test of the application's window
close or LeaveIntent flow.
