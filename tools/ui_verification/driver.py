"""One native verification driver, with a small platform adapter per client OS.

The driver owns the process lifecycle, window/action semantics, OCR, and reporting. An adapter
supplies only the platform primitives (window discovery, input, capture, tool preflight), so
adding or fixing a client means touching one adapter instead of a full driver stack.
"""

from __future__ import annotations

from pathlib import Path
import sys
import time

from .adapter_base import PlatformAdapter
from .commands import Commands
from .models import NATIVE_RENDER_READY_SECONDS, NotVerified, Options, VerificationError
from .process_driver import ProcessDriver
from .native_ocr import locate_text as locate_ocr_text
from .native_ocr import read_text as read_ocr_text

#: Client platform -> adapter backend name.
PLATFORM_BACKENDS = {
    "linux": "native-linux-x11",
    "darwin": "native-macos",
    "win32": "native-windows",
    "cygwin": "native-windows",
    "msys": "native-windows",
}


def platform_backend(platform: str | None = None) -> str:
    """Name the adapter this client uses."""
    name = platform or sys.platform
    for prefix, backend in PLATFORM_BACKENDS.items():
        if name == prefix or name.startswith(prefix):
            return backend
    raise NotVerified(
        f"native UI verification has no adapter for platform {name!r}; "
        "supported clients are Linux/X11, macOS, and Windows"
    )


def create_adapter(commands: Commands) -> PlatformAdapter:
    """Instantiate the adapter for this client (platform modules load lazily)."""
    backend = platform_backend()
    if backend == "native-linux-x11":
        from .adapter_x11 import X11Adapter

        return X11Adapter(commands)
    if backend == "native-macos":
        from .adapter_macos import MacOSAdapter

        return MacOSAdapter(commands)
    from .adapter_windows import WindowsAdapter

    return WindowsAdapter(commands)


def create_driver(commands: Commands) -> "NativeDriver":
    """Build the driver for this client platform."""
    return NativeDriver(commands)


class NativeDriver(ProcessDriver):
    """Checked native driver for the current client platform."""

    def __init__(self, commands: Commands, adapter: PlatformAdapter | None = None):
        super().__init__(commands)
        self.adapter = adapter or create_adapter(commands)

    @property
    def backend(self) -> str:
        return self.adapter.backend

    def configure_tools(self, options: Options) -> None:
        self.adapter.configure_tools(options)
        self.ocr_languages = self.adapter.ocr_languages
        self.tesseract_data = options.tesseract_data
        self.native_library_path = options.native_library_path

    def configure_ocr_languages(self, languages: set[str]) -> None:
        self.adapter.configure_ocr_languages(languages)
        self.ocr_languages = languages

    def _invoke(
        self,
        name: str,
        arguments: list[str],
        *,
        accepted: tuple[int, ...] = (0,),
        timeout: float = 10.0,
    ) -> str:
        """Run a native tool through the adapter's resolution and environment."""
        return self.adapter.invoke(
            name, arguments, accepted=accepted, timeout=timeout
        )

    def preflight(self) -> None:
        self.tool_report = self.adapter.preflight(self._invoke)

    def find_window(self, title: str, timeout: float) -> dict:
        self.title = title
        if self.process is None:
            raise VerificationError("the launched application is not running")
        self.window_id, window = self.adapter.find_window(
            self.process.pid, title, timeout, self.require_running
        )
        return window

    def inspect_window(self, window_id: str) -> dict:
        if self.process is None:
            raise VerificationError("the launched application is not running")
        return self.adapter.inspect_window(
            window_id, self.process.pid, self.title, self.require_running
        )

    def resize(self, width: int, height: int) -> dict:
        if self.window_id is None:
            raise VerificationError("the launched window is unavailable")
        return self.adapter.resize_window(
            self.window_id, width, height, self.inspect_window, self.require_running
        )

    def wait_until_ready(self, settle: float) -> dict:
        time.sleep(max(NATIVE_RENDER_READY_SECONDS, settle))
        return self.inspect_window(self.window_id)

    def action(self, action: dict) -> None:
        window = dict(self.inspect_window(self.window_id))
        window.setdefault("id", self.window_id)
        self.adapter.perform(window, action)

    def capture(self, path: Path) -> dict:
        window = self.inspect_window(self.window_id)
        self.adapter.capture(window, path)
        return window

    def read_text(self, path: Path, language: str) -> str:
        return read_ocr_text(self._invoke, path, language)

    def locate_text(
        self,
        path: Path,
        language: str,
        value: str,
        match: str,
        occurrence: int,
    ) -> dict:
        return locate_ocr_text(
            self._invoke, path, language, value, match, occurrence
        )

    def finish_observation(self) -> dict:
        return self.inspect_window(self.window_id)


class NativeX11Driver(NativeDriver):
    """Linux/X11 driver kept for explicit construction and regression tests."""

    def __init__(self, commands: Commands):
        from .adapter_x11 import X11Adapter

        super().__init__(commands, adapter=X11Adapter(commands))
