"""Shared process lifecycle for native verification drivers."""

from __future__ import annotations

from pathlib import Path
import signal
import subprocess

from .commands import Commands
from .models import REPO_ROOT, VerificationError
from .native_tools import base_environment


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

    def _base_environment(self) -> dict[str, str]:
        return base_environment(
            native_library_path=self.native_library_path,
            tesseract_data=self.tesseract_data,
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
