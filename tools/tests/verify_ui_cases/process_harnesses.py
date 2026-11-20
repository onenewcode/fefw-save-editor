"""Deterministic owned-process and native-command test doubles."""

from PIL import Image, ImageDraw

from ui_verification.driver import NativeX11Driver


class OwnedProcess:
    pid = 54321
    returncode = None
    terminated = False

    def poll(self):
        return self.returncode

    def terminate(self):
        self.terminated = True

    def wait(self, timeout):
        self.returncode = -15
        return self.returncode


class NativeHarness(NativeX11Driver):
    """Exercise real native command validation with a process double only."""

    backend = "native-validation-test-double"

    def preflight(self):
        pass

    def launch(self, binary, environment, log_path):
        self.owned_process = OwnedProcess()
        self.process = self.owned_process
        self.log = log_path.open("xb")


class NativeObservationHarness(NativeHarness):
    """Retain production exit checks around synthetic visual observations."""

    def __init__(self, commands):
        super().__init__(commands)
        self.exit_stage = None
        self.exit_code = -11
        self.window = {
            "id": "100",
            "pid": 54321,
            "title": "FEFW Save Editor",
            "x": 0,
            "y": 0,
            "width": 1280,
            "height": 840,
        }

    def find_window(self, title, timeout):
        self.window_id = "100"
        return self.window

    def inspect_window(self, window_id):
        self.require_running()
        return self.window

    def capture(self, path):
        image = Image.new("RGB", (1280, 840), "white")
        drawing = ImageDraw.Draw(image)
        for y in range(0, 840, 40):
            for x in range(0, 1280, 80):
                if (x // 80 + y // 40) % 2:
                    drawing.rectangle((x, y, x + 79, y + 39), fill="black")
        image.save(path)
        return self.window

    def read_text(self, path, language):
        if self.exit_stage == "after_ocr":
            self.process.returncode = self.exit_code
        return "Scene"

    def finish_observation(self):
        window = super().finish_observation()
        if self.exit_stage == "after_validation":
            self.process.returncode = self.exit_code
        return window
