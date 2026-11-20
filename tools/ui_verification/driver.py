"""Native driver, process driver, and the command templates they run."""

from __future__ import annotations

import signal
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

from .adapter_base import PlatformAdapter
from .adapter_macos import MacOSAdapter
from .adapter_windows import WindowsAdapter
from .adapter_x11 import X11Adapter
from .models import (
    NATIVE_RENDER_READY_SECONDS,
    REPO_ROOT,
    NotVerified,
    Options,
    VerificationError,
)
from .native_ocr import locate_text as locate_ocr_text
from .native_ocr import read_text as read_ocr_text


class Commands:
    def __init__(self):
        self.trace: list[dict] = []

    def run(
        self,
        arguments: list[str],
        *,
        accepted: tuple[int, ...] = (0,),
        timeout: float = 10.0,
        environment: dict[str, str] | None = None,
    ) -> str:
        entry = {
            "argv": arguments,
            "started_at": datetime.now(timezone.utc).isoformat(),
        }
        if environment is not None:
            entry["environment_keys"] = sorted(environment)
        self.trace.append(entry)
        try:
            result = subprocess.run(
                arguments,
                capture_output=True,
                text=True,
                timeout=timeout,
                check=False,
                env=environment,
            )
        except (OSError, subprocess.TimeoutExpired) as error:
            entry["error"] = str(error)
            raise VerificationError(
                f"command could not complete: {arguments[0]}: {error}"
            ) from error
        entry.update(returncode=result.returncode, stdout=result.stdout, stderr=result.stderr)
        if result.returncode not in accepted:
            raise VerificationError(
                f"command failed ({result.returncode}): {arguments!r}: {result.stderr.strip()}"
            )
        if result.returncode != 0 and result.stderr.strip():
            raise VerificationError(f"window search failed: {result.stderr.strip()}")
        return result.stdout


class ProcessDriver:
    """Launch, track, and clean up exactly the application process it started."""

    backend = "native"
    #: Return codes a requested termination may produce on this platform.
    cleanup_codes: set[int] = {0}

    def __init__(self, commands: Commands):
        self.commands = commands
        self.process: subprocess.Popen | None = None
        self.log = None
        self.window_id: str | None = None
        self.title = ""
        self.ocr_languages = {"eng"}
        self.tool_paths: dict[str, Path | None] = {}
        self.tesseract_data: Path | None = None
        self.native_library_path: Path | None = None
        self.tool_report: dict[str, dict] = {}

    def launch(self, binary: Path, environment: dict[str, str], log_path: Path) -> None:
        self.window_id = None
        self.log = log_path.open("xb")
        try:
            self.process = subprocess.Popen(
                [str(binary)],
                cwd=REPO_ROOT,
                env=environment,
                stdin=subprocess.DEVNULL,
                stdout=self.log,
                stderr=subprocess.STDOUT,
            )
        except OSError:
            self.log.close()
            self.log = None
            raise
        self.commands.trace.append(
            {
                "action": "launch",
                "argv": [str(binary)],
                "pid": self.process.pid,
                "log": str(log_path),
            }
        )

    def require_running(self) -> None:
        if self.process is None or self.process.poll() is not None:
            raise VerificationError("the launched application is not running")

    def stop(self) -> None:
        try:
            if self.process is not None:
                returncode = self.process.poll()
                if returncode is not None:
                    self.commands.trace.append(
                        {
                            "action": "unexpected_process_exit",
                            "pid": self.process.pid,
                            "returncode": returncode,
                        }
                    )
                    self.process = None
                    raise VerificationError(
                        f"the application exited before runner cleanup ({returncode})"
                    )
                entry = {
                    "action": "runner_process_cleanup",
                    "pid": self.process.pid,
                    "terminate_requested": True,
                    "kill_requested": False,
                }
                self.commands.trace.append(entry)
                self.process.terminate()
                expected = set(self.cleanup_codes)
                if hasattr(signal, "SIGTERM"):
                    expected.add(-signal.SIGTERM)
                try:
                    self.process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    entry["terminate_timeout_seconds"] = 5
                    entry["kill_requested"] = True
                    self.process.kill()
                    self.process.wait(timeout=5)
                returncode = self.process.returncode
                entry["returncode"] = returncode
                self.process = None
                if entry["kill_requested"]:
                    raise VerificationError(
                        "the application exceeded the cleanup deadline and required a forced kill"
                    )
                if returncode not in expected:
                    raise VerificationError(
                        f"the application exited abnormally during runner cleanup ({returncode})"
                    )
        finally:
            if self.log is not None:
                self.log.close()
                self.log = None
            self.window_id = None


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
    """Instantiate the adapter for this client platform."""
    backend = platform_backend()
    if backend == "native-linux-x11":
        return X11Adapter(commands)
    if backend == "native-macos":
        return MacOSAdapter(commands)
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
        return self.adapter.invoke(name, arguments, accepted=accepted, timeout=timeout)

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
        return locate_ocr_text(self._invoke, path, language, value, match, occurrence)

    def finish_observation(self) -> dict:
        return self.inspect_window(self.window_id)


class NativeX11Driver(NativeDriver):
    """Linux/X11 driver kept for explicit construction and regression tests."""

    def __init__(self, commands: Commands):
        super().__init__(commands, adapter=X11Adapter(commands))
