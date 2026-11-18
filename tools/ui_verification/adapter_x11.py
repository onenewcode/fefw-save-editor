"""Linux/X11 primitives: xdotool, ImageMagick import, and Tesseract."""

from __future__ import annotations

import re
from pathlib import Path
import time

from .adapter_base import PlatformAdapter
from .models import VerificationError
from .native_tools import preflight_tools


class X11Adapter(PlatformAdapter):
    """X11 client: xdotool for windows/input, `import` for capture."""

    backend = "native-linux-x11"

    def __init__(self, commands):
        super().__init__()
        self.commands = commands
        self.tool_paths = {"xdotool": None, "import": None, "tesseract": None}

    def configure_tools(self, options) -> None:
        super().configure_tools(options)
        self.tool_paths = {
            "xdotool": options.xdotool_path,
            "import": options.import_path,
            "tesseract": options.tesseract_path,
        }

    def invoke(
        self,
        name: str,
        arguments: list[str],
        *,
        accepted: tuple[int, ...] = (0,),
        timeout: float = 10.0,
    ) -> str:
        return self.commands.run(
            [self.tool(name), *arguments],
            accepted=accepted,
            timeout=timeout,
            environment=self.environment(),
        )

    def preflight(self, invoke) -> dict:
        return preflight_tools(
            tool_paths=self.tool_paths,
            ocr_languages=self.ocr_languages,
            native_library_path=self.native_library_path,
            tesseract_data=self.tesseract_data,
            invoke=invoke,
        )

    # ---- window primitives ---------------------------------------------

    def _inspect(self, window_id: str, pid: int, title: str, require_running) -> dict:
        require_running()
        window_pid = int(self.invoke("xdotool", ["getwindowpid", window_id]).strip())
        window_title = self.invoke("xdotool", ["getwindowname", window_id]).strip()
        if window_pid != pid or title.casefold() not in window_title.casefold():
            raise VerificationError(
                "window PID/title does not match the launched application"
            )
        fields = {}
        for line in self.invoke(
            "xdotool", ["getwindowgeometry", "--shell", window_id]
        ).splitlines():
            key, separator, value = line.partition("=")
            if separator and key in {"X", "Y", "WIDTH", "HEIGHT"}:
                fields[key.lower()] = int(value)
        if (
            set(fields) != {"x", "y", "width", "height"}
            or min(fields["width"], fields["height"]) < 200
        ):
            raise VerificationError("native window geometry is missing or too small")
        require_running()
        return {"id": window_id, "pid": window_pid, "title": window_title, **fields}

    def find_window(self, pid, title, timeout, require_running):
        deadline = time.monotonic() + timeout
        while True:
            require_running()
            result = self.invoke(
                "xdotool",
                [
                    "search",
                    "--all",
                    "--onlyvisible",
                    "--pid",
                    str(pid),
                    "--name",
                    re.escape(title),
                ],
                accepted=(0, 1),
                timeout=min(timeout, 10.0),
            )
            candidates = result.split()
            if candidates:
                if len(candidates) != 1 or not candidates[0].isdigit():
                    raise VerificationError(
                        "window discovery was ambiguous; refusing to choose a window"
                    )
                window_id = candidates[0]
                return window_id, self.inspect_window(
                    window_id, pid, title, require_running
                )
            if time.monotonic() >= deadline:
                raise VerificationError(
                    "no visible window matched the launched PID and title"
                )
            time.sleep(0.1)

    def inspect_window(self, window_id, pid, title, require_running):
        return self._inspect(window_id, pid, title, require_running)

    def resize_window(self, window_id, width, height, inspect, require_running):
        require_running()
        self.invoke(
            "xdotool",
            ["windowsize", "--sync", window_id, str(width), str(height)],
        )
        deadline = time.monotonic() + 2.0
        while True:
            window = inspect(window_id)
            if (window["width"], window["height"]) == (width, height):
                return window
            if time.monotonic() >= deadline:
                raise VerificationError(
                    "window manager did not apply the requested native window size"
                )
            time.sleep(0.05)

    def activate(self, window):
        window_id = window["id"]
        self.invoke("xdotool", ["windowactivate", "--sync", window_id])
        active = self.invoke("xdotool", ["getactivewindow"]).strip()
        if active != window_id:
            raise VerificationError("the launched window did not become active")

    # ---- input primitives ----------------------------------------------

    def pointer_position(self) -> tuple[float, float]:
        location = {}
        for line in self.invoke("xdotool", ["getmouselocation", "--shell"]).splitlines():
            key, separator, value = line.partition("=")
            if separator and key in {"X", "Y"}:
                location[key.lower()] = int(value)
        return float(location.get("x", -1)), float(location.get("y", -1))

    def move_pointer(self, x, y):
        self.invoke("xdotool", ["mousemove", str(int(x)), str(int(y))])

    def click(self, x, y):
        self.invoke(
            "xdotool",
            ["click", "--clearmodifiers", "--delay", "0", "1"],
        )

    def press_key(self, combo):
        self.invoke("xdotool", ["key", "--clearmodifiers", combo])

    def scroll(self, lines):
        self.invoke(
            "xdotool",
            [
                "click",
                "--repeat",
                str(abs(lines)),
                "--delay",
                "80",
                "5" if lines > 0 else "4",
            ],
        )

    def type_text(self, text):
        self.invoke("xdotool", ["type", "--clearmodifiers", "--", text])

    # ---- capture -------------------------------------------------------

    def capture(self, window, path: Path) -> None:
        if path.exists() or path.is_symlink():
            raise VerificationError(f"refusing to reuse an existing screenshot: {path}")
        self.invoke("import", ["-window", window["id"], str(path)])
