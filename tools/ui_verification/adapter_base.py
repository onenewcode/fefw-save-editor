"""Platform primitives shared by every native driver.

An adapter owns only what differs between clients: how to find and control a window, move the
pointer, press keys, and take a screenshot. The driver keeps the process lifecycle, action
semantics, coordinate mapping, activation checks, OCR, and reporting in one place.
"""

from __future__ import annotations

from pathlib import Path
import shutil
import tempfile
import time

from .models import NotVerified, Options, VerificationError
from .native_tools import base_environment


class PlatformAdapter:
    """Base class for the small, platform-specific primitive set."""

    backend = "native"

    def __init__(self):
        self.tool_paths: dict[str, Path | None] = {}
        self.ocr_languages = {"eng"}
        self.tesseract_data: Path | None = None
        self.native_library_path: Path | None = None
        # A per-adapter tool directory holds compiled probes and generated scripts. It is
        # removed with the adapter so repeated runs do not leak temp trees, and the compile
        # stamp inside it is what makes a second run in the same process reuse the binary.
        self.tool_cache = Path(tempfile.mkdtemp(prefix="fefw-native-tools-"))

    def cleanup_tools(self) -> None:
        """Remove the per-adapter tool directory and everything compiled into it."""
        cache = self.tool_cache
        if cache is not None and cache.is_dir():
            shutil.rmtree(cache, ignore_errors=True)

    # ---- configuration -------------------------------------------------

    def configure_tools(self, options: Options) -> None:
        self.tesseract_data = options.tesseract_data
        self.native_library_path = options.native_library_path
        self.ocr_languages = {options.ocr_language}

    def configure_ocr_languages(self, languages: set[str]) -> None:
        self.ocr_languages = languages

    def tool(self, name: str) -> str:
        """Resolve a configured or discovered native tool."""
        configured = self.tool_paths.get(name)
        if configured is not None:
            return str(configured)
        return shutil.which(name) or name

    def environment(self) -> dict[str, str]:
        return base_environment(
            native_library_path=self.native_library_path,
            tesseract_data=self.tesseract_data,
        )

    def preflight(self, invoke) -> dict:
        """Validate platform tools through the driver's invocation seam."""
        raise NotVerified(f"{self.backend} preflight is not implemented")

    # ---- window primitives ---------------------------------------------

    def find_window(
        self, pid: int, title: str, timeout: float, require_running
    ) -> tuple[str, dict]:
        raise NotVerified(f"{self.backend} window discovery is not implemented")

    def inspect_window(
        self, window_id: str, pid: int, title: str, require_running
    ) -> dict:
        raise NotVerified(f"{self.backend} window inspection is not implemented")

    def resize_window(
        self, window_id: str, width: int, height: int, inspect, require_running
    ) -> dict:
        raise NotVerified(f"{self.backend} window resizing is not implemented")

    def activate(self, window: dict) -> None:
        raise NotVerified(f"{self.backend} window activation is not implemented")

    # ---- input primitives ----------------------------------------------

    def pointer_position(self) -> tuple[float, float]:
        raise NotVerified(f"{self.backend} pointer readback is not implemented")

    def move_pointer(self, x: float, y: float) -> None:
        raise NotVerified(f"{self.backend} pointer movement is not implemented")

    def click(self, x: float, y: float) -> None:
        raise NotVerified(f"{self.backend} pointer clicks are not implemented")

    def press_key(self, combo: str) -> None:
        raise NotVerified(f"{self.backend} key presses are not implemented")

    def scroll(self, lines: int) -> None:
        raise NotVerified(f"{self.backend} scrolling is not implemented")

    def type_text(self, text: str) -> None:
        raise NotVerified(f"{self.backend} text entry is not implemented")

    # ---- capture -------------------------------------------------------

    def capture(self, window: dict, path: Path) -> None:
        raise NotVerified(f"{self.backend} screenshot capture is not implemented")

    # ---- shared action semantics ---------------------------------------

    def move_pointer_verified(self, x: float, y: float) -> None:
        """Move the pointer and confirm the platform reports the new position."""
        deadline = time.monotonic() + 1.0
        while True:
            self.move_pointer(x, y)
            pointer_x, pointer_y = self.pointer_position()
            if abs(pointer_x - x) <= 1.0 and abs(pointer_y - y) <= 1.0:
                return
            if time.monotonic() >= deadline:
                raise VerificationError(
                    "native pointer did not move to the requested window coordinate"
                )
            time.sleep(0.03)

    def global_point(self, window: dict, action: dict) -> tuple[float, float]:
        """Map a normalized window coordinate to a client-space point."""
        x = min(window["width"] - 1, int(action["x"] * window["width"]))
        y = min(window["height"] - 1, int(action["y"] * window["height"]))
        return float(window["x"] + x), float(window["y"] + y)

    def perform(self, window: dict, action: dict) -> None:
        """Activate the owned window and execute one validated input action."""
        self.activate(window)
        kind = action["kind"]
        if kind in {"click", "move"}:
            x, y = self.global_point(window, action)
            self.move_pointer_verified(x, y)
            if kind == "click":
                self.click(x, y)
        elif kind == "key":
            self.press_key(str(action["value"]))
        elif kind == "scroll":
            center_x = window["x"] + window["width"] // 2
            center_y = window["y"] + window["height"] // 2
            self.move_pointer_verified(float(center_x), float(center_y))
            self.scroll(int(action["value"]))
        else:
            self.type_text(str(action["value"]))
