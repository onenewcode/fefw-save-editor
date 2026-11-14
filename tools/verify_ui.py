#!/usr/bin/env python3
"""Run bounded native navigation observations against an explicitly supplied fixture.

This runner never selects a user's save directory or uses the probe's mock/fallback
images. Its report proves only the actions, text observations and image heuristics
listed in that run; it does not certify the complete design acceptance matrix.
"""

from __future__ import annotations

import argparse
from contextlib import contextmanager
from dataclasses import dataclass
from datetime import datetime, timezone
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import time

REPO_ROOT = Path(__file__).resolve().parent.parent
HAS_SAFE_DIR_FD = hasattr(os, "O_NOFOLLOW") and os.open in os.supports_dir_fd
REQUIRED_VISUAL_CHECKS = {
    "render_integrity",
    "geometry_aspect_ratio",
    "wcag_contrast",
    "theme_detected",
    "information_density",
}


class VerificationError(RuntimeError):
    """An attempted preparation, command or observation failed."""


class NotVerified(VerificationError):
    """The environment or requested scenario lacks the required evidence path."""


@dataclass(frozen=True)
class Options:
    fixture_dir: Path
    app_bin: Path = REPO_ROOT / "target/debug/fefw-ui"
    output_dir: Path = REPO_ROOT / "target/test-reports"
    scenario_plan: Path | None = None
    window_title: str = "FEFW Save Editor"
    timeout: float = 8.0
    settle: float = 0.4
    ocr_language: str = "eng"


@dataclass(frozen=True)
class Scenario:
    id: str
    session: str
    expect_text: tuple[str, ...]
    actions: tuple[dict, ...] = ()


def click(x: int, y: int) -> dict:
    return {"kind": "click", "x": x / 1280, "y": y / 840}


def default_scenarios() -> list[Scenario]:
    """Read-only navigation stimuli; each heading must actually be observed."""
    return [
        Scenario("welcome", "welcome", ("No Save File Loaded", "Open Game Folder")),
        Scenario("units_studio", "loaded", ("Characters", "Unit Studio")),
        Scenario(
            "files_registry", "loaded", ("Workspace Files Registry",), (click(770, 25),)
        ),
        Scenario(
            "pending_changes",
            "loaded",
            ("Pending Changes", "Scoped Discard"),
            (click(852, 25),),
        ),
        Scenario(
            "history_catalog", "loaded", ("Version History Catalog",), (click(945, 25),)
        ),
        Scenario(
            "recovery",
            "loaded",
            ("Crash Recovery", "Transaction Resolution"),
            (click(1042, 25),),
        ),
        Scenario(
            "convoy",
            "loaded",
            ("Convoy Storage Warehouse",),
            (click(695, 25), click(80, 155)),
        ),
        Scenario(
            "economy", "loaded", ("Treasury", "Rules", "Progression"), (click(80, 210),)
        ),
        Scenario(
            "supports", "loaded", ("Social Relationship Matrix",), (click(80, 265),)
        ),
        Scenario("flags", "loaded", ("Game Flag Registry",), (click(80, 320),)),
        Scenario("settings", "loaded", ("Settings", "Appearance"), (click(1250, 25),)),
    ]


def load_scenarios(path: Path | None) -> list[Scenario]:
    if path is None:
        return default_scenarios()
    payload = json.loads(path.read_text(encoding="utf-8"))
    rows = payload.get("scenarios") if isinstance(payload, dict) else None
    if not isinstance(rows, list) or not rows:
        raise VerificationError(
            "scenario plan must contain a nonempty 'scenarios' list"
        )
    scenarios = []
    seen = set()
    for row in rows:
        if not isinstance(row, dict):
            raise VerificationError("each scenario must be an object")
        name = row.get("id", "")
        if (
            not isinstance(name, str)
            or not re.fullmatch(r"[a-z0-9_-]+", name)
            or name in seen
        ):
            raise VerificationError(
                "scenario IDs must be unique lowercase names without path separators"
            )
        seen.add(name)
        if row.get("session") not in {"welcome", "loaded"}:
            raise VerificationError(f"{name}: session must be 'welcome' or 'loaded'")
        expectations = row.get("expect_text", [])
        if not isinstance(expectations, list) or any(
            not isinstance(text, str) or not text.strip() for text in expectations
        ):
            raise VerificationError(
                f"{name}: expect_text must be a list of nonempty text fragments"
            )
        actions = row.get("actions", [])
        if not isinstance(actions, list):
            raise VerificationError(f"{name}: actions must be a list")
        for action in actions:
            if not isinstance(action, dict):
                raise VerificationError(f"{name}: each action must be an object")
            kind = action.get("kind")
            if kind == "click":
                for axis in ("x", "y"):
                    value = action.get(axis)
                    if (
                        isinstance(value, bool)
                        or not isinstance(value, (float, int))
                        or not math.isfinite(value)
                        or not 0 <= value <= 1
                    ):
                        raise VerificationError(
                            f"{name}: click coordinates must be finite ratios from 0 to 1"
                        )
            elif kind in {"key", "type"}:
                value = action.get("value")
                if not isinstance(value, str) or not value or "\0" in value:
                    raise VerificationError(f"{name}: {kind} needs a nonempty 'value'")
                if kind == "key" and not re.fullmatch(r"[A-Za-z0-9_+]+", value):
                    raise VerificationError(
                        f"{name}: key must be one xdotool key combination"
                    )
            else:
                raise VerificationError(f"{name}: unsupported action {kind!r}")
        scenarios.append(
            Scenario(name, row["session"], tuple(expectations), tuple(actions))
        )
    return scenarios


def absolute(path: Path) -> Path:
    """Normalize spelling without resolving a fixture's symbolic links."""
    return Path(os.path.abspath(os.path.expanduser(path)))


@contextmanager
def open_directory_without_links(path: Path):
    if not HAS_SAFE_DIR_FD:
        raise NotVerified(
            "safe fixture preparation needs descriptor-relative O_NOFOLLOW support"
        )
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    descriptor = os.open(path.anchor, flags)
    try:
        for part in path.parts[1:]:
            child = os.open(part, flags, dir_fd=descriptor)
            os.close(descriptor)
            descriptor = child
        yield descriptor
    finally:
        os.close(descriptor)


def file_identity(info: os.stat_result) -> tuple:
    return (
        info.st_dev,
        info.st_ino,
        info.st_mode,
        info.st_size,
        info.st_mtime_ns,
        info.st_ctime_ns,
    )


def copy_fixture(source: Path, destination: Path) -> dict:
    """Copy regular fixture entries without opening root Global or following links.

    Root Global is discarded by name before stat, open or recursion, regardless of
    its type. Other links/special entries fail the preparation. Partial output stays
    in this run's private artifact directory for inspection after a failure.
    """
    source = absolute(source)
    destination = absolute(destination)
    if destination.is_relative_to(source):
        raise VerificationError(
            "fixture destination must not be inside the fixture source"
        )
    manifest = {
        "source": str(source),
        "copy": str(destination),
        "files": [],
        "excluded": [],
    }

    def copy_directory(descriptor: int, target: Path, relative: Path) -> None:
        names = sorted(os.listdir(descriptor))
        managed_names = [name for name in names if relative.parts or name != "Global"]
        if not relative.parts and "Global" in names:
            manifest["excluded"].append(
                {"path": "Global", "reason": "omitted before entry inspection"}
            )
        for name in managed_names:
            child_relative = relative / name
            before = os.stat(name, dir_fd=descriptor, follow_symlinks=False)
            if stat.S_ISLNK(before.st_mode):
                raise VerificationError(
                    f"fixture link is not allowed: {child_relative}"
                )
            if stat.S_ISDIR(before.st_mode):
                child = os.open(
                    name,
                    os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW,
                    dir_fd=descriptor,
                )
                try:
                    opened = os.fstat(child)
                    if (opened.st_dev, opened.st_ino) != (before.st_dev, before.st_ino):
                        raise VerificationError(
                            f"fixture directory changed: {child_relative}"
                        )
                    (target / name).mkdir()
                    copy_directory(child, target / name, child_relative)
                    after = os.stat(name, dir_fd=descriptor, follow_symlinks=False)
                    if (after.st_dev, after.st_ino, after.st_mode) != (
                        before.st_dev,
                        before.st_ino,
                        before.st_mode,
                    ):
                        raise VerificationError(
                            f"fixture directory changed during copying: {child_relative}"
                        )
                finally:
                    os.close(child)
            elif stat.S_ISREG(before.st_mode):
                child = os.open(
                    name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=descriptor
                )
                try:
                    if file_identity(os.fstat(child)) != file_identity(before):
                        raise VerificationError(
                            f"fixture file changed before copying: {child_relative}"
                        )
                    digest = hashlib.sha256()
                    copied = 0
                    with os.fdopen(child, "rb", closefd=False) as reader, (
                        target / name
                    ).open("xb") as writer:
                        while copied < before.st_size:
                            block = reader.read(
                                min(1024 * 1024, before.st_size - copied)
                            )
                            if not block:
                                break
                            writer.write(block)
                            digest.update(block)
                            copied += len(block)
                    after = os.stat(name, dir_fd=descriptor, follow_symlinks=False)
                    if (
                        file_identity(os.fstat(child)) != file_identity(before)
                        or file_identity(after) != file_identity(before)
                        or copied != before.st_size
                    ):
                        raise VerificationError(
                            f"fixture file changed during copying: {child_relative}"
                        )
                finally:
                    os.close(child)
                manifest["files"].append(
                    {
                        "path": child_relative.as_posix(),
                        "bytes": copied,
                        "sha256": digest.hexdigest(),
                    }
                )
            else:
                raise VerificationError(
                    f"fixture entry is not a regular file or directory: {child_relative}"
                )
        after_names = sorted(
            name
            for name in os.listdir(descriptor)
            if relative.parts or name != "Global"
        )
        if after_names != managed_names:
            raise VerificationError(f"fixture directory entries changed: {relative}")

    try:
        with open_directory_without_links(source) as descriptor:
            destination.mkdir()
            copy_directory(descriptor, destination, Path())
    except OSError as error:
        raise VerificationError(
            f"fixture preparation failed without following links: {error}"
        ) from error
    if not manifest["files"]:
        raise VerificationError(
            "fixture must contain at least one regular managed file"
        )
    return manifest


def write_json(path: Path, value: object) -> None:
    path.write_text(json.dumps(value, indent=2) + "\n", encoding="utf-8")


def isolated_environments(run_dir: Path, workspace: Path) -> dict[str, dict[str, str]]:
    environments = {}
    for session in ("welcome", "loaded"):
        app_dir = run_dir / f"app-{session}"
        backup_dir = app_dir / "backups"
        backup_dir.mkdir(parents=True)
        # Keep the welcome session's requested folder inside this private run,
        # with no loadable fixture or inherited last-session configuration.
        folder = (
            workspace
            if session == "loaded"
            else run_dir / "welcome-folder-does-not-exist"
        )
        write_json(
            app_dir / "config.json",
            {
                "last_game_folder": str(folder),
                "last_save_file": None,
                "current_language": "en-US",
                "theme_mode": "Dark",
            },
        )
        environment = os.environ.copy()
        environment.update(
            FEFW_APP_DIR=str(app_dir),
            FEFW_BACKUP_DIR=str(backup_dir),
            GDK_BACKEND="x11",
        )
        environments[session] = environment
    return environments


class Commands:
    def __init__(self):
        self.trace: list[dict] = []

    def run(
        self,
        arguments: list[str],
        *,
        accepted: tuple[int, ...] = (0,),
        timeout: float = 10.0,
    ) -> str:
        entry = {
            "argv": arguments,
            "started_at": datetime.now(timezone.utc).isoformat(),
        }
        self.trace.append(entry)
        try:
            result = subprocess.run(
                arguments, capture_output=True, text=True, timeout=timeout, check=False
            )
        except (OSError, subprocess.TimeoutExpired) as error:
            entry["error"] = str(error)
            raise VerificationError(
                f"command could not complete: {arguments[0]}: {error}"
            ) from error
        entry.update(
            returncode=result.returncode, stdout=result.stdout, stderr=result.stderr
        )
        if result.returncode not in accepted:
            raise VerificationError(
                f"command failed ({result.returncode}): {arguments!r}: {result.stderr.strip()}"
            )
        if result.returncode != 0 and result.stderr.strip():
            raise VerificationError(f"window search failed: {result.stderr.strip()}")
        return result.stdout


class NativeX11Driver:
    """Strict command path: no platform placeholders and no synthetic capture."""

    backend = "native-linux-x11"

    def __init__(self, commands: Commands):
        self.commands = commands
        self.process = None
        self.log = None
        self.window_id = None
        self.title = ""

    def preflight(self) -> None:
        if not sys.platform.startswith("linux") or not os.environ.get("DISPLAY"):
            raise NotVerified(
                "native verification currently requires Linux with an X11 DISPLAY"
            )
        missing = [
            name
            for name in ("xdotool", "import", "tesseract")
            if shutil.which(name) is None
        ]
        if missing:
            raise NotVerified(
                f"native verification dependencies are missing: {', '.join(missing)}"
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
        self.require_running()
        pid = int(self.commands.run(["xdotool", "getwindowpid", window_id]).strip())
        title = self.commands.run(["xdotool", "getwindowname", window_id]).strip()
        if pid != self.process.pid or self.title.casefold() not in title.casefold():
            raise VerificationError(
                "window PID/title does not match the launched application"
            )
        fields = {}
        for line in self.commands.run(
            ["xdotool", "getwindowgeometry", "--shell", window_id]
        ).splitlines():
            key, separator, value = line.partition("=")
            if separator and key in {"X", "Y", "WIDTH", "HEIGHT"}:
                fields[key.lower()] = int(value)
        if (
            set(fields) != {"x", "y", "width", "height"}
            or min(fields["width"], fields["height"]) < 200
        ):
            raise VerificationError("native window geometry is missing or too small")
        self.require_running()
        return {"id": window_id, "pid": pid, "title": title, **fields}

    def find_window(self, title: str, timeout: float) -> dict:
        self.title = title
        deadline = time.monotonic() + timeout
        while True:
            self.require_running()
            result = self.commands.run(
                [
                    "xdotool",
                    "search",
                    "--all",
                    "--onlyvisible",
                    "--pid",
                    str(self.process.pid),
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
                self.window_id = candidates[0]
                return self.inspect_window(self.window_id)
            if time.monotonic() >= deadline:
                raise VerificationError(
                    "no visible window matched the launched PID and title"
                )
            time.sleep(0.1)

    def action(self, action: dict) -> None:
        window = self.inspect_window(self.window_id)
        self.commands.run(["xdotool", "windowactivate", "--sync", self.window_id])
        active = self.commands.run(["xdotool", "getactivewindow"]).strip()
        if active != self.window_id:
            raise VerificationError("the launched window did not become active")
        if action["kind"] == "click":
            x = min(window["width"] - 1, int(action["x"] * window["width"]))
            y = min(window["height"] - 1, int(action["y"] * window["height"]))
            self.commands.run(
                [
                    "xdotool",
                    "mousemove",
                    "--sync",
                    "--window",
                    self.window_id,
                    str(x),
                    str(y),
                    "click",
                    "1",
                ]
            )
        elif action["kind"] == "key":
            self.commands.run(["xdotool", "key", "--clearmodifiers", action["value"]])
        else:
            self.commands.run(
                ["xdotool", "type", "--clearmodifiers", "--", action["value"]]
            )

    def capture(self, path: Path) -> dict:
        window = self.inspect_window(self.window_id)
        if path.exists() or path.is_symlink():
            raise VerificationError(f"refusing to reuse an existing screenshot: {path}")
        self.commands.run(["import", "-window", self.window_id, str(path)])
        return window

    def read_text(self, path: Path, language: str) -> str:
        return self.commands.run(
            ["tesseract", str(path), "stdout", "-l", language, "--psm", "11"]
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


def load_oracle(directory: Path):
    try:
        from probe.visual_oracle import VisualOracle
    except ImportError as error:
        raise NotVerified(
            f"visual verification dependency is unavailable: {error}"
        ) from error
    return VisualOracle(directory)


def observe_scenario(
    scenario: Scenario, driver, oracle, directory: Path, options: Options, result: dict
) -> None:
    for action in scenario.actions:
        entry = {"action": action, "status": "failed"}
        result["actions"].append(entry)
        driver.action(action)
        entry["status"] = "completed"
        time.sleep(options.settle)
    time.sleep(options.settle)
    screenshot = directory / f"{scenario.id}.png"
    result["screenshot"] = str(screenshot)
    result["window"] = driver.capture(screenshot)
    if not screenshot.exists() or not stat.S_ISREG(screenshot.lstat().st_mode):
        raise VerificationError("capture did not produce a new regular screenshot file")
    from PIL import Image

    with Image.open(screenshot) as image:
        image.load()
        expected_size = (result["window"]["width"], result["window"]["height"])
        if image.size != expected_size:
            raise VerificationError(
                f"capture dimensions {image.size} do not match native window {expected_size}"
            )
        result["pixel_sha256"] = hashlib.sha256(
            image.convert("RGB").tobytes()
        ).hexdigest()
    visual = oracle.audit_image(screenshot)
    result["visual_heuristics"] = visual
    checks = visual.get("checks")
    if (
        visual.get("rational") is not True
        or not isinstance(checks, dict)
        or not REQUIRED_VISUAL_CHECKS.issubset(checks)
        or not all(value is True for value in checks.values())
    ):
        raise VerificationError("screenshot visual heuristics reported a failure")
    if not scenario.expect_text:
        raise NotVerified(
            "no observable text assertions were supplied for this scenario"
        )
    text = driver.read_text(screenshot, options.ocr_language)
    text_path = directory / f"{scenario.id}.ocr.txt"
    text_path.write_text(text, encoding="utf-8")
    result["ocr_text"] = str(text_path)
    normalized = " ".join(text.casefold().split())
    result["assertions"] = [
        {
            "expected_text": fragment,
            "passed": " ".join(fragment.casefold().split()) in normalized,
        }
        for fragment in scenario.expect_text
    ]
    if not all(assertion["passed"] for assertion in result["assertions"]):
        raise VerificationError(
            "captured text does not contain every requested scene marker"
        )
    result["window_after"] = driver.finish_observation()
    for key in ("id", "pid", "width", "height"):
        if result["window_after"].get(key) != result["window"].get(key):
            raise VerificationError(
                "window identity or dimensions changed during observation"
            )
    result["status"] = "passed"


def run_verification(
    options: Options, *, driver_factory=NativeX11Driver, oracle_factory=load_oracle
) -> dict:
    output_dir = options.output_dir.expanduser().resolve()
    source = absolute(options.fixture_dir)
    if output_dir.is_relative_to(source):
        raise VerificationError(
            "output directory must not be inside the fixture source"
        )
    output_dir.mkdir(parents=True, exist_ok=True)
    run_dir = Path(tempfile.mkdtemp(prefix="native-verify-", dir=output_dir)).resolve()
    workspace = run_dir / "workspace"
    snapshots_dir = run_dir / "snapshots"
    snapshots_dir.mkdir()
    report_path = run_dir / "report.json"
    commands = Commands()
    driver = None
    report = {
        "schema_version": 1,
        "scope": "selected native navigation observations",
        "started_at": datetime.now(timezone.utc).isoformat(),
        "status": "not_verified",
        "backend": "not_initialized",
        "scenarios": [],
        "errors": [],
        "commands": commands.trace,
        "artifacts": {
            "run_directory": str(run_dir),
            "report": str(report_path),
            "snapshots": str(snapshots_dir),
            "workspace": str(workspace),
            "process_logs": [],
        },
        "not_verified": [
            "Domain edits, persistence and recovery outcomes beyond explicit scene assertions.",
            "Native IME, keyboard-only completion, screen readers and main-window LeaveIntent.",
            "AAA contrast, minimum-size and large-text layouts, light/dark and reduced-motion matrices.",
            "Windows/macOS native workflows and the complete 148-case design acceptance matrix.",
        ],
    }
    try:
        driver = driver_factory(commands)
        report["backend"] = driver.backend
        scenarios = load_scenarios(options.scenario_plan)
        report["scenario_plan"] = (
            str(absolute(options.scenario_plan))
            if options.scenario_plan
            else "built_in_navigation"
        )
        report["scenarios"] = [
            {
                "id": scenario.id,
                "session": scenario.session,
                "expected_text": list(scenario.expect_text),
                "planned_actions": list(scenario.actions),
                "status": "not_verified",
                "actions": [],
                "reason": "not run",
            }
            for scenario in scenarios
        ]
        selected = {scenario.id for scenario in scenarios}
        report["unselected_scenarios"] = [
            {
                "id": scenario.id,
                "status": "not_verified",
                "reason": "not selected by this plan",
            }
            for scenario in default_scenarios()
            if scenario.id not in selected
        ]
        if (
            not math.isfinite(options.timeout)
            or not 0 < options.timeout <= 60
            or not math.isfinite(options.settle)
            or not 0 <= options.settle <= 10
        ):
            raise VerificationError(
                "timeout must be in (0, 60] and settle in [0, 10] seconds"
            )
        if (
            not options.window_title.strip()
            or "\0" in options.window_title
            or not options.ocr_language.strip()
            or "\0" in options.ocr_language
        ):
            raise VerificationError(
                "window title and OCR language must be nonempty and contain no NUL"
            )
        report["fixture"] = copy_fixture(source, workspace)
        write_json(run_dir / "fixture.json", report["fixture"])
        report["artifacts"]["fixture_manifest"] = str(run_dir / "fixture.json")
        environments = isolated_environments(run_dir, workspace)
        report["environment"] = {
            session: {
                key: environment[key]
                for key in ("FEFW_APP_DIR", "FEFW_BACKUP_DIR", "GDK_BACKEND")
            }
            for session, environment in environments.items()
        }
        report["artifacts"]["sessions"] = {
            session: {
                "app_directory": environment["FEFW_APP_DIR"],
                "config": str(Path(environment["FEFW_APP_DIR"]) / "config.json"),
                "backup_directory": environment["FEFW_BACKUP_DIR"],
            }
            for session, environment in environments.items()
        }
        report["requested_configuration"] = {
            "language": "en-US",
            "theme_mode": "Dark",
            "backend": "x11",
        }
        binary = absolute(options.app_bin)
        if not binary.is_file() or not os.access(binary, os.X_OK):
            raise VerificationError(
                f"application binary is missing or not executable: {binary}"
            )
        with binary.open("rb") as reader:
            report["binary"] = {
                "path": str(binary),
                "sha256": hashlib.file_digest(reader, "sha256").hexdigest(),
            }
        driver.preflight()
        oracle = oracle_factory(snapshots_dir)
        active_session = None
        for scenario, result in zip(scenarios, report["scenarios"]):
            print(f"[*] Observing {scenario.id}", flush=True)
            try:
                if scenario.session != active_session:
                    driver.stop()
                    process_log = (
                        run_dir / f"{scenario.session}-{scenario.id}.process.log"
                    )
                    report["artifacts"]["process_logs"].append(str(process_log))
                    driver.launch(binary, environments[scenario.session], process_log)
                    window = driver.find_window(options.window_title, options.timeout)
                    if not window:
                        raise VerificationError(
                            "native window discovery returned no matching window"
                        )
                    result["actions"].append(
                        {
                            "action": {"kind": "launch_and_find_window"},
                            "status": "completed",
                            "window": window,
                        }
                    )
                    active_session = scenario.session
                observe_scenario(
                    scenario, driver, oracle, snapshots_dir, options, result
                )
                result.pop("reason", None)
            except NotVerified as error:
                result.update(status="not_verified", reason=str(error))
                break
            except Exception as error:
                result.update(status="failed", reason=str(error))
                break
    except NotVerified as error:
        report["unavailable_reason"] = str(error)
    except Exception as error:
        report["errors"].append(str(error))
    finally:
        try:
            if driver is not None:
                driver.stop()
        except Exception as error:
            report["errors"].append(f"application cleanup observation failed: {error}")
        states = [scenario["status"] for scenario in report["scenarios"]]
        if report["errors"] or "failed" in states:
            report.update(status="failed", exit_code=1)
        elif states and all(state == "passed" for state in states):
            report.update(status="passed", exit_code=0)
        else:
            report.update(status="not_verified", exit_code=2)
        groups = {}
        for scenario in report["scenarios"]:
            if digest := scenario.get("pixel_sha256"):
                groups.setdefault(digest, []).append(scenario["id"])
        report["identical_frame_groups"] = [
            names for names in groups.values() if len(names) > 1
        ]
        report["frame_hash_interpretation"] = (
            "Diagnostic only; neither matching nor distinct pixels prove a task outcome."
        )
        report["finished_at"] = datetime.now(timezone.utc).isoformat()
        write_json(report_path, report)
    print(
        f"[{report['status'].upper()}] Selected scenarios; report: {report_path}",
        flush=True,
    )
    return report


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--fixture-dir",
        type=Path,
        required=True,
        help="explicitly prepared disposable fixture; never an implicit user save path",
    )
    parser.add_argument("--app-bin", type=Path, default=Options.app_bin)
    parser.add_argument("--output-dir", type=Path, default=Options.output_dir)
    parser.add_argument(
        "--scenario-plan",
        type=Path,
        help="JSON scenarios with checked actions and required OCR text markers",
    )
    parser.add_argument("--window-title", default=Options.window_title)
    parser.add_argument("--timeout", type=float, default=Options.timeout)
    parser.add_argument("--settle", type=float, default=Options.settle)
    parser.add_argument("--ocr-language", default=Options.ocr_language)
    options = Options(**vars(parser.parse_args(argv)))
    try:
        return run_verification(options)["exit_code"]
    except (VerificationError, OSError) as error:
        print(f"[FAILED] {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
