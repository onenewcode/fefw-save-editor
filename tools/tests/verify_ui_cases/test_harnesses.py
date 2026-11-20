"""Deterministic driver and oracle doubles used by orchestration tests."""

from .common import *  # noqa: F403


class TestDriver:
    """Deterministic screenshot double, never a production rendering claim."""

    backend = "test-double"

    def __init__(self, commands):
        self.commands = commands
        self.launches = []
        self.stops = 0
        self.captures = 0
        self.texts = ["Scene One"]
        self.colors = ["white"]
        self.capture_size = (1280, 840)
        self.missing_capture = False
        self.action_error = None
        self.action_hook = None
        self.preflight_error = None
        self.window = {
            "id": "100",
            "pid": 54321,
            "title": "FEFW Save Editor",
            "x": 0,
            "y": 0,
            "width": 1280,
            "height": 840,
        }

    def preflight(self):
        if self.preflight_error:
            raise self.preflight_error

    def launch(self, binary, environment, log_path):
        self.launches.append(environment)
        log_path.write_text("test-double output\n")
        self.commands.trace.append(
            {"action": "test_double_launch", "log": str(log_path)}
        )

    def find_window(self, title, timeout):
        if self.window is not None:
            self.window_id = self.window["id"]
        return self.window

    def inspect_window(self, window_id):
        return self.window

    def resize(self, width, height):
        self.window = {**self.window, "width": width, "height": height}
        self.capture_size = (width, height)
        return self.window

    def action(self, action):
        if self.action_error:
            raise self.action_error
        self.commands.trace.append({"action": action})
        if self.action_hook is not None:
            self.action_hook(action)

    def capture(self, path):
        index = self.captures
        self.captures += 1
        if not self.missing_capture:
            color = self.colors[min(index, len(self.colors) - 1)]
            Image.new("RGB", self.capture_size, color).save(path)
        return self.window

    def read_text(self, path, language):
        return self.texts[min(self.captures - 1, len(self.texts) - 1)]

    def locate_text(self, path, language, value, match, occurrence):
        return {
            "query": value,
            "match": match,
            "occurrence": occurrence,
            "match_count": 1,
            "chosen": {
                "line": value,
                "bounds": [100, 100, 120, 24],
                "words": [],
            },
        }

    def finish_observation(self):
        return self.window

    def stop(self):
        self.stops += 1


class TestOracle:
    def __init__(self):
        self.paths = []
        self.result = {
            "rational": True,
            "checks": {
                "render_integrity": True,
                "geometry_aspect_ratio": True,
                "wcag_contrast": True,
                "theme_detected": True,
                "information_density": True,
            },
        }

    def audit_image(self, path, expected_theme=None):
        self.paths.append(path)
        return self.result


def covered_plan(rows):
    """Attach explicit one-to-one function coverage to orchestration fixtures."""
    scenarios = []
    required_functions = {}
    for source in rows:
        row = dict(source)
        row.setdefault("covers", [f"test.{row['id']}"])
        scenarios.append(row)
        for function_id in row["covers"]:
            required_functions[function_id] = f"Exercise scenario {row['id']}."
    return {
        "required_functions": required_functions,
        "scenarios": scenarios,
    }
