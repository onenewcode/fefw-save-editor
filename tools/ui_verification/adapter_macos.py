"""macOS window discovery, capture, and retina capture normalization."""

from __future__ import annotations

import hashlib
import json
import sys
import time
from pathlib import Path

from PIL import Image

from .adapter_base import PlatformAdapter
from .models import NotVerified, VerificationError
from .native_tools import record_tool, require_ocr_languages

PROBE_SOURCE = Path(__file__).with_name("macos_probe.swift")


class MacOSAdapter(PlatformAdapter):
    """macOS client: CoreGraphics/AppKit probe for windows and input, screencapture for pixels."""

    backend = "native-macos"

    def __init__(self, commands):
        super().__init__()
        self.commands = commands
        self.probe: Path | None = None
        self.tool_paths = {"screencapture": None, "swiftc": None, "tesseract": None}

    def configure_tools(self, options) -> None:
        super().configure_tools(options)
        self.tool_paths = {
            "screencapture": options.screencapture_path,
            "swiftc": options.swiftc_path,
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

    def probe_call(self, arguments: list[str]) -> dict:
        if self.probe is None:
            raise NotVerified("the macOS probe was not compiled")
        output = self.commands.run([str(self.probe), *arguments], timeout=15.0).strip()
        line = output.splitlines()[-1] if output else ""
        try:
            payload = json.loads(line)
        except json.JSONDecodeError as error:
            raise VerificationError(f"macOS probe returned malformed output: {line!r}") from error
        if not isinstance(payload, dict):
            raise VerificationError("macOS probe returned a non-object payload")
        return payload

    def _compile_probe(self, swiftc: str, invoke) -> Path:
        digest = hashlib.sha256(PROBE_SOURCE.read_bytes()).hexdigest()
        binary = self.tool_cache / "macos_probe"
        stamp = self.tool_cache / "macos_probe.sha256"
        if binary.is_file() and stamp.is_file() and stamp.read_text().strip() == digest:
            return binary
        staged = self.tool_cache / "macos_probe.staging"
        invoke(
            "swiftc",
            ["-O", str(PROBE_SOURCE), "-o", str(staged)],
            timeout=120.0,
        )
        staged.replace(binary)
        stamp.write_text(digest + "\n")
        return binary

    def preflight(self, invoke) -> dict:
        if sys.platform != "darwin":
            raise NotVerified("the macOS adapter requires macOS")
        report = {}
        for name, version_arguments in (
            ("screencapture", None),
            ("swiftc", ["--version"]),
            ("tesseract", ["--version"]),
        ):
            report[name] = record_tool(
                name,
                self.tool(name),
                invoke=invoke,
                version_arguments=version_arguments,
            )
        report["tesseract"]["languages"] = require_ocr_languages(
            self.tool("tesseract"), self.ocr_languages, invoke=invoke
        )
        self.probe = self._compile_probe(self.tool("swiftc"), invoke)
        with self.probe.open("rb") as reader:
            report["probe"] = {
                "path": str(self.probe),
                "sha256": hashlib.file_digest(reader, "sha256").hexdigest(),
            }
        if self.probe_call(["trusted"]).get("accessibility") is not True:
            raise NotVerified(
                "macOS accessibility permission is required to send input; grant it to "
                "the terminal or editor that runs verify_ui.py "
                "(System Settings > Privacy & Security > Accessibility)"
            )
        report["environment"] = {"accessibility": True}
        return report

    # ---- window primitives ---------------------------------------------

    def _select_window(self, payload: dict, pid: int, title: str) -> dict:
        windows = payload.get("windows")
        if not isinstance(windows, list):
            raise VerificationError("macOS probe returned no window list")
        if len(windows) != 1:
            raise VerificationError(
                "window discovery was ambiguous or empty; refusing to choose a window"
            )
        window = windows[0]
        try:
            window_id = str(window["id"])
            window_pid = int(window["pid"])
            window_title = str(window["title"])
            x = float(window["x"])
            y = float(window["y"])
            width = float(window["width"])
            height = float(window["height"])
        except (KeyError, TypeError, ValueError) as error:
            raise VerificationError("macOS window geometry is missing or malformed") from error
        if window_pid != pid or title.casefold() not in window_title.casefold():
            raise VerificationError("window PID/title does not match the launched application")
        if min(width, height) < 200:
            raise VerificationError("native window geometry is missing or too small")
        return {
            "id": window_id,
            "pid": window_pid,
            "title": window_title,
            "x": int(x),
            "y": int(y),
            "width": int(width),
            "height": int(height),
        }

    def _windows(self, pid: int, title: str) -> dict:
        return self.probe_call(["windows", "--pid", str(pid), "--title", title])

    def find_window(self, pid, title, timeout, require_running):
        deadline = time.monotonic() + timeout
        while True:
            require_running()
            payload = self._windows(pid, title)
            windows = payload.get("windows")
            if isinstance(windows, list) and windows:
                window = self._select_window(payload, pid, title)
                return window["id"], window
            if time.monotonic() >= deadline:
                raise VerificationError("no visible window matched the launched PID and title")
            time.sleep(0.1)

    def inspect_window(self, window_id, pid, title, require_running):
        require_running()
        window = self._select_window(self._windows(pid, title), pid, title)
        if window["id"] != str(window_id):
            raise VerificationError(
                "the owned window disappeared or was replaced during observation"
            )
        require_running()
        return window

    def resize_window(self, window_id, width, height, inspect, require_running):
        require_running()
        window = inspect(window_id)
        payload = self.probe_call(
            [
                "resize",
                "--pid",
                str(window["pid"]),
                "--width",
                str(width),
                "--height",
                str(height),
            ]
        )
        if payload.get("resized") is not True:
            raise NotVerified(
                "the accessibility API refused the window resize; grant Accessibility "
                "permission to the process running verify_ui.py"
            )
        deadline = time.monotonic() + 2.0
        while True:
            window = inspect(window_id)
            if (window["width"], window["height"]) == (width, height):
                return window
            if time.monotonic() >= deadline:
                raise VerificationError(
                    "the application did not apply the requested native window size"
                )
            time.sleep(0.05)

    def activate(self, window):
        pid = int(window["pid"])
        accepted = self.probe_call(["activate", "--pid", str(pid)]).get("activated")
        # Activation is asynchronous: poll until the application owns the frontmost slot.
        deadline = time.monotonic() + 3.0
        while True:
            if int(self.probe_call(["frontmost"]).get("pid", 0)) == pid:
                return
            if time.monotonic() >= deadline:
                raise VerificationError(
                    f"the launched window did not become active (activation accepted: {accepted})"
                )
            self.probe_call(["activate", "--pid", str(pid)])
            time.sleep(0.1)

    # ---- input primitives ----------------------------------------------

    def pointer_position(self) -> tuple[float, float]:
        pointer = self.probe_call(["pointer"])
        return float(pointer.get("x", -1)), float(pointer.get("y", -1))

    def move_pointer(self, x, y):
        self.probe_call(["move", "--x", str(x), "--y", str(y)])

    def click(self, x, y):
        self.probe_call(["click", "--x", str(x), "--y", str(y)])

    def press_key(self, combo):
        self.probe_call(["key", "--combo", combo])

    def scroll(self, lines):
        self.probe_call(["scroll", "--lines", str(lines)])

    def type_text(self, text):
        self.probe_call(["type", "--text", text])

    # ---- capture -------------------------------------------------------

    def capture(self, window, path: Path) -> None:
        if path.exists() or path.is_symlink():
            raise VerificationError(f"refusing to reuse an existing screenshot: {path}")
        self.invoke("screencapture", ["-x", "-o", "-l", window["id"], str(path)])
        if not path.is_file():
            raise VerificationError(f"screencapture produced no image: {path}")
        self._normalize(path, window)

    @staticmethod
    def _normalize(path: Path, window: dict) -> None:
        normalize_retina_capture(path, window)


def normalize_retina_capture(path: Path, window: dict) -> None:
    """Scale a Retina capture to the window's point size, rejecting wrong shapes.

    Only a uniform integer scale (1×, 2×, 3× …) of the window's point size is accepted:
    stretching an arbitrary capture would let a frame from a different surface pass the
    size check while depicting the wrong thing. The raw size and detected scale are stored
    on `window` so pixel provenance is recorded apart from the action that produced it.
    """

    expected = (int(window["width"]), int(window["height"]))
    with Image.open(path) as image:
        raw = image.size
        if raw == expected:
            window["capture_raw_size"] = list(raw)
            window["capture_scale"] = 1.0
            return
        if expected[0] == 0 or expected[1] == 0:
            raise VerificationError(
                f"window reports a zero size {expected}; cannot normalize a capture"
            )
        scale_x = raw[0] / expected[0]
        scale_y = raw[1] / expected[1]
        scale = round(scale_x)
        if scale < 1 or abs(scale_x - scale_y) > 0.02 or abs(scale_x - scale) > 0.02:
            raise VerificationError(
                f"macOS capture {raw} is not a uniform integer scale of the window "
                f"{expected} (scale_x={scale_x:.3f}, scale_y={scale_y:.3f}); "
                "refusing to stretch a differently shaped frame"
            )
        resized = image.convert("RGB").resize(expected, Image.Resampling.LANCZOS)
    resized.save(path)
    window["capture_raw_size"] = list(raw)
    window["capture_scale"] = float(scale)
