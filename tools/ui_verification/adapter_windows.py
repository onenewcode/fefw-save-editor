"""Windows primitives: user32 window control, SendInput, PowerShell capture, and Tesseract."""

from __future__ import annotations

import ctypes
import sys
import time
from ctypes import wintypes
from pathlib import Path

from .adapter_base import PlatformAdapter
from .models import NotVerified, VerificationError
from .native_tools import record_tool, require_ocr_languages
from .windows_input_defs import (
    CAPTURE_SCRIPT,
    CAPTURE_SCRIPT_NAME,
    INPUT,
    INPUT_KEYBOARD,
    INPUT_MOUSE,
    KEYBDINPUT,
    KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE,
    MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_WHEEL,
    MOUSEINPUT,
    SW_RESTORE,
    SWP_NOMOVE,
    SWP_NOZORDER,
    WHEEL_DELTA,
    parse_combo,
    user32,
)


class WindowsAdapter(PlatformAdapter):
    """Windows client: user32 for windows/input, PowerShell for capture."""

    backend = "native-windows"

    def __init__(self, commands):
        super().__init__()
        self.commands = commands
        self.capture_script: Path | None = None
        self.tool_paths = {"powershell": None, "tesseract": None}

    def configure_tools(self, options) -> None:
        super().configure_tools(options)
        self.tool_paths = {
            "powershell": options.powershell_path,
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
        if not sys.platform.startswith("win"):
            raise NotVerified("the Windows adapter requires Windows")
        report = {
            "powershell": record_tool(
                "powershell",
                self.tool("powershell"),
                invoke=invoke,
                version_arguments=[
                    "-NoProfile",
                    "-Command",
                    "$PSVersionTable.PSVersion.ToString()",
                ],
            ),
            "tesseract": record_tool(
                "tesseract",
                self.tool("tesseract"),
                invoke=invoke,
                version_arguments=["--version"],
            ),
        }
        report["tesseract"]["languages"] = require_ocr_languages(
            self.tool("tesseract"), self.ocr_languages, invoke=invoke
        )
        self.capture_script = self.tool_cache / CAPTURE_SCRIPT_NAME
        self.capture_script.write_text(CAPTURE_SCRIPT)
        report["capture_script"] = {"path": str(self.capture_script)}
        report["environment"] = {"interactive_desktop": True}
        return report

    # ---- window primitives ---------------------------------------------
    @staticmethod
    def _window_title(hwnd: int) -> str:
        length = user32.GetWindowTextLengthW(hwnd)
        if length <= 0:
            return ""
        buffer = ctypes.create_unicode_buffer(length + 1)
        user32.GetWindowTextW(hwnd, buffer, length + 1)
        return buffer.value

    def _owned_windows(self, pid: int, title: str) -> list[dict]:
        found: list[dict] = []

        def visit(hwnd, _lparam):
            if not user32.IsWindowVisible(hwnd):
                return True
            owner = wintypes.DWORD()
            user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
            if owner.value != pid:
                return True
            name = self._window_title(hwnd)
            if title and title.casefold() not in name.casefold():
                return True
            rect = wintypes.RECT()
            if not user32.GetWindowRect(hwnd, ctypes.byref(rect)):
                return True
            found.append(
                {
                    "id": str(int(hwnd)),
                    "pid": pid,
                    "title": name,
                    "x": rect.left,
                    "y": rect.top,
                    "width": rect.right - rect.left,
                    "height": rect.bottom - rect.top,
                }
            )
            return True

        user32.EnumWindows(
            ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)(visit),
            0,
        )
        return found

    def _select(self, windows: list[dict], pid: int, title: str) -> dict:
        if len(windows) != 1:
            raise VerificationError(
                "window discovery was ambiguous or empty; refusing to choose a window"
            )
        window = windows[0]
        if window["pid"] != pid or title.casefold() not in window["title"].casefold():
            raise VerificationError("window PID/title does not match the launched application")
        if min(window["width"], window["height"]) < 200:
            raise VerificationError("native window geometry is missing or too small")
        return window

    def find_window(self, pid, title, timeout, require_running):
        deadline = time.monotonic() + timeout
        while True:
            require_running()
            windows = self._owned_windows(pid, title)
            if windows:
                window = self._select(windows, pid, title)
                return window["id"], window
            if time.monotonic() >= deadline:
                raise VerificationError("no visible window matched the launched PID and title")
            time.sleep(0.1)

    def inspect_window(self, window_id, pid, title, require_running):
        require_running()
        if not user32.IsWindow(int(window_id)):
            raise VerificationError("the owned window disappeared during observation")
        window = self._select(self._owned_windows(pid, title), pid, title)
        if window["id"] != str(window_id):
            raise VerificationError(
                "the owned window disappeared or was replaced during observation"
            )
        require_running()
        return window

    def resize_window(self, window_id, width, height, inspect, require_running):
        require_running()
        if not user32.SetWindowPos(
            int(window_id), None, 0, 0, width, height, SWP_NOMOVE | SWP_NOZORDER
        ):
            raise VerificationError("SetWindowPos refused the requested window size")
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
        hwnd = int(window["id"])
        if user32.IsIconic(hwnd):
            user32.ShowWindow(hwnd, SW_RESTORE)
        user32.SetForegroundWindow(hwnd)
        deadline = time.monotonic() + 2.0
        while True:
            if int(user32.GetForegroundWindow() or 0) == hwnd:
                return
            if time.monotonic() >= deadline:
                raise VerificationError("the launched window did not become active")
            time.sleep(0.05)

    # ---- input primitives ----------------------------------------------
    def _send(self, events):
        array = (INPUT * len(events))(*events)
        if user32.SendInput(len(events), array, ctypes.sizeof(INPUT)) != len(events):
            raise VerificationError("SendInput did not deliver every input event")

    @staticmethod
    def _key_event(code: int, *, down: bool) -> INPUT:
        return INPUT(
            type=INPUT_KEYBOARD,
            ki=KEYBDINPUT(
                wVk=code,
                wScan=0,
                dwFlags=0 if down else KEYEVENTF_KEYUP,
                time=0,
                dwExtraInfo=None,
            ),
        )

    @staticmethod
    def _mouse_event(flags: int, data: int = 0) -> INPUT:
        return INPUT(
            type=INPUT_MOUSE,
            mi=MOUSEINPUT(dx=0, dy=0, mouseData=data, dwFlags=flags, time=0, dwExtraInfo=None),
        )

    def pointer_position(self) -> tuple[float, float]:
        point = wintypes.POINT()
        user32.GetCursorPos(ctypes.byref(point))
        return float(point.x), float(point.y)

    def move_pointer(self, x, y):
        if not user32.SetCursorPos(int(x), int(y)):
            raise VerificationError("SetCursorPos refused the requested coordinate")

    def click(self, x, y):
        self._send([self._mouse_event(MOUSEEVENTF_LEFTDOWN), self._mouse_event(MOUSEEVENTF_LEFTUP)])

    def press_key(self, combo):
        modifiers, code = parse_combo(combo)
        events = [self._key_event(modifier, down=True) for modifier in modifiers]
        events.append(self._key_event(code, down=True))
        events.append(self._key_event(code, down=False))
        events.extend(self._key_event(modifier, down=False) for modifier in reversed(modifiers))
        self._send(events)

    def scroll(self, lines):
        self._send([self._mouse_event(MOUSEEVENTF_WHEEL, lines * WHEEL_DELTA)])

    def type_text(self, text):
        events: list[INPUT] = []
        for character in text:
            encoded = character.encode("utf-16-le")
            for index in range(0, len(encoded), 2):
                unit = int.from_bytes(encoded[index : index + 2], "little")
                for flags in (KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP):
                    events.append(
                        INPUT(
                            type=INPUT_KEYBOARD,
                            ki=KEYBDINPUT(
                                wVk=0,
                                wScan=unit,
                                dwFlags=flags,
                                time=0,
                                dwExtraInfo=None,
                            ),
                        )
                    )
        self._send(events)

    # ---- capture -------------------------------------------------------
    def capture(self, window, path: Path) -> None:
        if path.exists() or path.is_symlink():
            raise VerificationError(f"refusing to reuse an existing screenshot: {path}")
        if self.capture_script is None:
            raise NotVerified("the Windows capture script was not prepared")
        self.invoke(
            "powershell",
            [
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                str(self.capture_script),
                "-X",
                str(window["x"]),
                "-Y",
                str(window["y"]),
                "-Width",
                str(window["width"]),
                "-Height",
                str(window["height"]),
                "-Path",
                str(path),
            ],
            timeout=30.0,
        )
        if not path.is_file():
            raise VerificationError(f"PowerShell capture produced no image: {path}")
