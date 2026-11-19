# Cross-Platform Desktop Verification Driver

`tools/verify_ui.py` shares one driver across Linux/X11, macOS, and Windows adapters. Linux/X11
and macOS have a complete execution path. Standard Windows Python stops during fixture
preparation. The adapters supply window discovery, input, capture, and tool preflight.

## 1. Architecture

```text
verify_ui.py
  └── ui_verification.driver.NativeDriver        process lifecycle, actions, OCR
        └── adapter (one of three)                platform primitives only
              adapter_x11.py      xdotool + ImageMagick import
              adapter_macos.py    compiled Swift probe + screencapture
              adapter_windows.py  user32/SendInput + PowerShell capture
```

- `driver.py` — `NativeDriver`, `create_driver()`, `platform_backend()`, and the
  `NativeX11Driver` alias used by regression tests. It owns one app child at a time. The runner
  can restart the child for a different session, language, theme, or explicit `fresh_launch`.
  The driver resolves windows by PID and title, runs actions, captures frames, and reads text
  with Tesseract.
- `adapter_base.py` — `PlatformAdapter`: the primitive contract (find/inspect/resize/activate,
  pointer/keyboard/text/scroll, capture, preflight) plus shared action semantics and verified
  pointer movement.
- `adapter_x11.py` — xdotool for windows and input, `import -window` for capture.
- `adapter_macos.py` — a compiled Swift probe (`macos_probe.swift`) for CoreGraphics window
  discovery, accessibility resizing, activation, and CGEvent input; `screencapture -l` for
  pixels. Captures are handed to `capture_normalize.py` (below).
- `capture_normalize.py` — scales a Retina capture to the window point size only when it is a
  uniform integer multiple (1×/2×/3× …) of that size; a differently shaped frame is rejected
  rather than stretched, and the raw size and detected scale are recorded on the window as
  pixel provenance.
- `adapter_windows.py` — user32 window enumeration/geometry/activation, `SendInput` for pointer,
  keys, text, and wheel, PowerShell `CopyFromScreen` for capture.
- `native_ocr.py` — Tesseract reading, TSV target location, line grouping, and grayscale
  contrast normalization so white-on-primary button labels are readable.
- `visual_oracle.py` — per-frame render/geometry/contrast/density heuristics.

## 2. Requirements per client

| Client | Window control | Capture | Input | Required tools |
| --- | --- | --- | --- | --- |
| Linux/X11 | `xdotool search/getwindowgeometry` | ImageMagick `import -window` | `xdotool` mouse/key/type | `xdotool`, `import`, `tesseract`, `DISPLAY` |
| macOS | compiled Swift probe (CoreGraphics + Accessibility) | `screencapture -l` | CGEvent through the probe | `swiftc` (Xcode CLT), `screencapture`, `tesseract`, Accessibility trust and access to screen capture |
| Windows adapter | user32 (`EnumWindows`, `SetWindowPos`, `SetForegroundWindow`) | PowerShell `System.Drawing.CopyFromScreen` | `SendInput` / `SetCursorPos` | `powershell` and `tesseract` if preflight is reached |

The backend is chosen from `sys.platform`. An unknown platform reports `not_verified` before
launch. Successful preflight records tool paths, SHA-256 digests, version information, and
available OCR language packs. Missing tools and language packs detected by preflight return 2.
A command that starts and fails can return 1.

- Linux/X11 checks that `DISPLAY` is set. The X11 connection and activation are exercised later.
- On macOS, the probe calls `AXIsProcessTrusted()` to check Accessibility for input. A false
  result returns `not_verified` (2) before the app launches. Screen Recording is a separate TCC
  permission that preflight leaves unchecked. If macOS withholds window title metadata or the
  screenshot fails, window discovery or capture can return `failed` (1).
- On standard Windows Python, the fixture copy requires descriptor-relative `O_NOFOLLOW`, which
  is unavailable. The runner returns `not_verified` (2) before the app launches and before
  adapter preflight runs. The listed Windows tools describe the adapter's implementation.

## 3. What a checked observation proves

Window discovery must return exactly one visible window owned by the launched PID whose title
contains the requested title. Before native input, the driver re-reads and activates the window.
X11 and Windows confirm the active window ID. macOS checks the frontmost PID. Pointer moves are
verified through the platform's own pointer readback.

The runner checks that the final capture is a new regular image with the observed dimensions.
It rechecks window identity and dimensions after the observation. X11 and macOS request a capture
by window ID, and macOS normalizes image dimensions before the runner checks them. The Windows
adapter captures a screen rectangle, so an overlapping window can appear in the pixels even when
the intended window keeps the expected dimensions and identity.

These checks establish a bounded visible-state observation. Domain mutations, save persistence,
full keyboard access, IME behavior, and screen-reader behavior require separate assertions.
Reports link recorded commands, captures, OCR text, and heuristic results to each run.

## 4. Cleanup

The driver terminates only the child it launched and records the requested termination, any
forced kill, and the observed exit code. An unexpected exit before cleanup or an abnormal exit
during termination fails the run. Runner termination is not a test of the application's window
close or LeaveIntent flow.
