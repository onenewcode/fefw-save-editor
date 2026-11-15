"""Linux/X11 process lifecycle adapter for checked UI observations."""

from __future__ import annotations

from pathlib import Path
import signal
import subprocess
import time

from .commands import Commands
from .models import (
    NATIVE_RENDER_READY_SECONDS,
    Options,
    REPO_ROOT,
    VerificationError,
)
from .native_input import perform_native_action
from .native_observation import (
    capture_window,
    locate_window_text,
    read_window_text,
)
from .native_tools import (
    base_environment,
    preflight_tools,
    resolve_tool_command,
)
from .x11_window import find_window, inspect_window, resize_window


class NativeX11Driver:
    """Strict command path: no platform placeholders and no synthetic capture."""

    backend = "native-linux-x11"

    def __init__(self, commands: Commands):
        self.commands = commands
        self.process = None
        self.log = None
        self.window_id = None
        self.title = ""
        self.ocr_languages = {"eng"}
        self.tool_paths: dict[str, Path | None] = {
            "xdotool": None,
            "import": None,
            "tesseract": None,
        }
        self.tesseract_data = None
        self.native_library_path = None
        self.tool_report: dict[str, dict] = {}

    def configure_tools(self, options: Options) -> None:
        self.ocr_languages = {options.ocr_language}
        self.tool_paths = {
            "xdotool": options.xdotool_path,
            "import": options.import_path,
            "tesseract": options.tesseract_path,
        }
        self.tesseract_data = options.tesseract_data
        self.native_library_path = options.native_library_path

    def configure_ocr_languages(self, languages: set[str]) -> None:
        self.ocr_languages = languages

    def _base_environment(self) -> dict[str, str]:
        return base_environment(
            native_library_path=self.native_library_path,
            tesseract_data=self.tesseract_data,
        )

    def _command(self, name: str) -> str:
        return resolve_tool_command(self.tool_paths, name)

    def _invoke(
        self,
        name: str,
        arguments: list[str],
        *,
        accepted: tuple[int, ...] = (0,),
        timeout: float = 10.0,
    ) -> str:
        return self.commands.run(
            [self._command(name), *arguments],
            accepted=accepted,
            timeout=timeout,
            environment=self._base_environment(),
        )

    def preflight(self) -> None:
        self.tool_report = preflight_tools(
            tool_paths=self.tool_paths,
            ocr_languages=self.ocr_languages,
            native_library_path=self.native_library_path,
            tesseract_data=self.tesseract_data,
            invoke=self._invoke,
        )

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

    def inspect_window(self, window_id: str) -> dict:
        if self.process is None:
            raise VerificationError("the launched application is not running")
        return inspect_window(
            self._invoke,
            window_id,
            expected_pid=self.process.pid,
            expected_title=self.title,
            require_running=self.require_running,
        )

    def find_window(self, title: str, timeout: float) -> dict:
        self.title = title
        if self.process is None:
            raise VerificationError("the launched application is not running")
        self.window_id, window = find_window(
            self._invoke,
            pid=self.process.pid,
            title=title,
            timeout=timeout,
            inspect=self.inspect_window,
            require_running=self.require_running,
        )
        return window

    def resize(self, width: int, height: int) -> dict:
        if self.window_id is None:
            raise VerificationError("the launched window is unavailable")
        return resize_window(
            self._invoke,
            self.window_id,
            width,
            height,
            inspect=self.inspect_window,
            require_running=self.require_running,
        )

    def wait_until_ready(self, settle: float) -> dict:
        """Wait through GTK's initial surface resize before observing pixels."""
        time.sleep(max(NATIVE_RENDER_READY_SECONDS, settle))
        return self.inspect_window(self.window_id)

    def action(self, action: dict) -> None:
        window = self.inspect_window(self.window_id)
        perform_native_action(self._invoke, self.window_id, window, action)

    def capture(self, path: Path) -> dict:
        window = self.inspect_window(self.window_id)
        capture_window(self._invoke, self.window_id, path)
        return window

    def read_text(self, path: Path, language: str) -> str:
        return read_window_text(self._invoke, path, language)

    def locate_text(
        self,
        path: Path,
        language: str,
        value: str,
        match: str,
        occurrence: int,
    ) -> dict:
        return locate_window_text(
            self._invoke,
            path,
            language,
            value,
            match,
            occurrence,
        )

    def finish_observation(self) -> dict:
        return self.inspect_window(self.window_id)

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
                expected = {0, -signal.SIGTERM}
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
