"""Win32 input structures, key mappings, and the capture script definition."""

from __future__ import annotations

import ctypes
import sys
from ctypes import wintypes

from .models import VerificationError

INPUT_MOUSE = 0
INPUT_KEYBOARD = 1
KEYEVENTF_KEYUP = 0x0002
KEYEVENTF_UNICODE = 0x0004
MOUSEEVENTF_LEFTDOWN = 0x0002
MOUSEEVENTF_LEFTUP = 0x0004
MOUSEEVENTF_WHEEL = 0x0800
WHEEL_DELTA = 120
SW_RESTORE = 9
SWP_NOMOVE = 0x0002
SWP_NOZORDER = 0x0004

NAMED_KEYS = {
    "return": 0x0D,
    "enter": 0x0D,
    "tab": 0x09,
    "space": 0x20,
    "escape": 0x1B,
    "esc": 0x1B,
    "backspace": 0x08,
    "delete": 0x2E,
    "left": 0x25,
    "up": 0x26,
    "right": 0x27,
    "down": 0x28,
    "home": 0x24,
    "end": 0x23,
    "pageup": 0x21,
    "pagedown": 0x22,
}
MODIFIERS = {
    "ctrl": 0x11,
    "control": 0x11,
    "shift": 0x10,
    "alt": 0x12,
    "option": 0x12,
    "cmd": 0x5B,
    "win": 0x5B,
}
CHARACTER_KEYS = {
    **{character: 0x41 + index for index, character in enumerate("abcdefghijklmnopqrstuvwxyz")},
    **{character: 0x30 + index for index, character in enumerate("0123456789")},
    "-": 0xBD,
    "=": 0xBB,
    "[": 0xDB,
    "]": 0xDD,
    "\\": 0xDC,
    ";": 0xBA,
    "'": 0xDE,
    ",": 0xBC,
    ".": 0xBE,
    "/": 0xBF,
    "`": 0xC0,
}

CAPTURE_SCRIPT_NAME = "capture_window.ps1"
CAPTURE_SCRIPT = """param([int]$X, [int]$Y, [int]$Width, [int]$Height, [string]$Path)
Add-Type -AssemblyName System.Drawing
$bitmap = New-Object System.Drawing.Bitmap($Width, $Height)
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
$graphics.CopyFromScreen($X, $Y, 0, 0, $bitmap.Size)
$bitmap.Save($Path, [System.Drawing.Imaging.ImageFormat]::Png)
$graphics.Dispose()
$bitmap.Dispose()
"""


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [
        ("dx", wintypes.LONG),
        ("dy", wintypes.LONG),
        ("mouseData", wintypes.DWORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ctypes.POINTER(ctypes.c_ulong)),
    ]


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", wintypes.WORD),
        ("wScan", wintypes.WORD),
        ("dwFlags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("dwExtraInfo", ctypes.POINTER(ctypes.c_ulong)),
    ]


class INPUT(ctypes.Structure):
    class _INPUT(ctypes.Union):
        _fields_ = [("mi", MOUSEINPUT), ("ki", KEYBDINPUT)]

    _anonymous_ = ("_input",)
    _fields_ = [("type", wintypes.DWORD), ("_input", _INPUT)]


def load_user32():
    """Load user32 on Windows; None elsewhere so imports stay portable."""
    if not sys.platform.startswith("win"):
        return None
    return ctypes.WinDLL("user32", use_last_error=True)


user32 = load_user32()


def parse_combo(combo: str) -> tuple[list[int], int]:
    """Split `ctrl+shift+g` into modifier virtual keys and the final key code."""
    parts = [part.strip().lower() for part in combo.split("+") if part.strip()]
    if not parts:
        raise VerificationError("empty key combination")
    modifiers = []
    for part in parts[:-1]:
        if part not in MODIFIERS:
            raise VerificationError(f"unsupported key modifier {part!r}")
        modifiers.append(MODIFIERS[part])
    key = parts[-1]
    if key in NAMED_KEYS:
        return modifiers, NAMED_KEYS[key]
    if len(key) == 1 and key in CHARACTER_KEYS:
        return modifiers, CHARACTER_KEYS[key]
    raise VerificationError(f"unsupported key {key!r}")
