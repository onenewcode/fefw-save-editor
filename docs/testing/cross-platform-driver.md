# Cross-Platform Desktop Testing Driver

The external desktop testing probe interacts directly with native OS window managers and compositors without instrumenting the target Rust binary.

## 1. Platform Drivers

| Platform | Window Discovery | Framebuffer Capture | Synthetic Pointer Input |
| :--- | :--- | :--- | :--- |
| **Linux (GTK4/X11)** | `xwininfo -root -tree` title and class matching | ImageMagick `import -window <id>` | Pure-Python `python-xlib` (`XTEST`) pointer events |
| **Windows (Win32/D2D)** | Win32 `FindWindowW` / `EnumWindows` (`HWND`) | Win32 `PrintWindow` / WGC | `SendInput` mouse event injection |
| **macOS (AppKit/Metal)** | `CGWindowListCopyWindowInfo` window IDs | `screencapture -l<id>` | `CGEvent` mouse click events |
| **Mock Simulator** | In-memory synthetic state tracker | PIL dynamic frame renderer | Synthetic event dispatcher |

## 2. Abstraction Interface Contract

All platform drivers implement the `DesktopProbe` abstract base class:

- `launch(binary_path, args, env)`: Spawns the production binary as a standalone child process.
- `find_window(title_pattern, timeout_sec)`: Polls the OS window manager for the top-level window handle.
- `get_window_geometry()`: Queries window bounds and canvas coordinates (`x`, `y`, `width`, `height`).
- `capture_screenshot(output_path)`: Pulls the rendered framebuffer directly from the window manager compositor.
- `click(x, y)`: Injects absolute pointer clicks into the target window coordinate space.
- `click_relative(rel_x, rel_y)`: Injects pointer clicks at normalized canvas positions ($0.0 \dots 1.0$).
- `type_text(text)`: Synthesizes character inputs into the currently focused control.
