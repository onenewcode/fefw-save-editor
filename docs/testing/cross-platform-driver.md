# Cross-Platform Desktop Testing Driver

The external desktop testing probe launches the target binary without instrumenting it.
Its platform adapters have different levels of implementation: Linux/X11 includes native
capture and input paths, while Windows and macOS still contain placeholder behavior.

## 1. Platform Drivers

| Platform | Window Discovery | Framebuffer Capture | Synthetic Pointer Input |
| :--- | :--- | :--- | :--- |
| **Linux (GTK4/X11)** | `xwininfo -root -tree` title and class matching | ImageMagick `import -window <id>`; failure can produce a synthetic fallback | Pure-Python `python-xlib` (`XTEST`) pointer events |
| **Windows (Win32/D2D)** | `EnumWindows`-based window enumeration | Fixed-color PIL image; no native capture implementation | Placeholder success messages; no input injection |
| **macOS (AppKit/Metal)** | Fixed window ID `1` and default 1280 × 840 geometry; no native discovery | Attempts `screencapture` with the fixed ID; synthetic fallback on failure | Placeholder success messages; no input injection |
| **Mock Simulator** | In-memory synthetic state tracker | PIL dynamic frame renderer | Synthetic event dispatcher |

## 2. Abstraction Interface Contract

Platform adapters expose the `DesktopProbe` methods declared in `tools/probe/base.py`.
The method names describe operations, not a guarantee that every platform implements
their native effects:

- `launch(binary_path, args, env)`: Spawns the production binary as a standalone child process.
- `find_window(title_pattern, timeout_sec)`: Window-discovery entry; actual discovery or placeholder behavior depends on the adapter.
- `get_window_geometry()`: Returns window bounds (`x`, `y`, `width`, `height`), which may be defaults.
- `capture_screenshot(output_path)`: Produces an image through the adapter's native or synthetic path.
- `click_relative(rel_x, rel_y)`: Requests a pointer click at normalized canvas positions ($0.0 \dots 1.0$).
- `type_text(text)`: Requests text input through the adapter; Windows and macOS currently return placeholder success messages.

The base class has no absolute `click(x, y)` method. A successful method return or an
image file alone does not establish native interaction. In particular, Windows output
and macOS's fixed-ID capture cannot establish that the intended application window was
captured or operated; Linux fallback and mock frames are also synthetic evidence.

## 3. Strict Linux/X11 verification path

`tools/verify_ui.py::NativeX11Driver` is a separate command adapter. It does not use
`DesktopProbe`, mock drivers, platform placeholders, or synthetic-capture fallback.
It requires Linux, an X11 `DISPLAY`, `xdotool`, ImageMagick `import`, and Tesseract.
The active X11 session must support window activation; a headless run also needs a
window manager, not just Xvfb. Unsupported environments produce `not_verified` and
exit 2 before application launch.

The adapter launches only the supplied binary with the prepared session environment.
`xdotool search --all` must find exactly one visible window matching both the child PID
and requested title. Each observation reads the PID, title, and geometry from that
window; there are no default coordinates or dimensions when discovery fails. Actions
activate the owned window and confirm its active ID before issuing checked input
commands. Relative click coordinates still depend on the current layout, so successful
injection alone cannot prove that the intended control acted.

Capture uses a new PNG path and checked `import -window`; missing images, reused paths,
and dimensions that disagree with the observed window fail. Tesseract reads that same
capture and every requested scene marker must be present after case and whitespace
normalization. The window must still have the same identity and dimensions after the
observation. These checks establish a bounded visible-state observation, not domain
mutation, save-file persistence, full keyboard access, or screen-reader behavior.

Every subprocess invocation retains its argument list, result, output, and error in
the report. A nonzero result fails except for `xdotool search` returning 1 with no
stderr while waiting for a match. A lookup timeout or ambiguous match fails. Application
output goes to a session log inside the private run directory.

Cleanup only targets the child process this adapter launched. It records unexpected
pre-cleanup exits separately from requested termination, and retains the observed exit
code. An unexpected exit, an abnormal exit during termination, or the need to kill the
process after its termination deadline fails the run. Runner termination is not a
test of the application's window-close or LeaveIntent flow.
