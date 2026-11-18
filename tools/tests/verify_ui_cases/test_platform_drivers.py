"""Cross-platform driver selection, window validation, and input mapping."""

from __future__ import annotations

import sys
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from ui_verification import driver as driver_module
from ui_verification.adapter_macos import MacOSAdapter
from ui_verification.adapter_windows import WindowsAdapter
from ui_verification.commands import Commands
from ui_verification.models import VerificationError
from ui_verification.windows_input_defs import parse_combo


def macos_payload(**overrides) -> dict:
    window = {
        "id": "6082",
        "pid": 4242,
        "title": "FEFW Save Editor",
        "x": 640,
        "y": 138,
        "width": 1280,
        "height": 872,
    }
    window.update(overrides)
    return {"windows": [window]}


class PlatformSelectionTests(unittest.TestCase):
    def test_backend_names_follow_the_client_platform(self):
        for platform, backend in [
            ("linux", "native-linux-x11"),
            ("linux2", "native-linux-x11"),
            ("darwin", "native-macos"),
            ("win32", "native-windows"),
            ("cygwin", "native-windows"),
        ]:
            with self.subTest(platform=platform):
                with mock.patch.object(sys, "platform", platform):
                    self.assertEqual(driver_module.platform_backend(), backend)

    def test_unknown_platform_is_not_verified(self):
        with mock.patch.object(sys, "platform", "freebsd13"):
            with self.assertRaises(driver_module.NotVerified):
                driver_module.platform_backend()

    def test_factory_builds_one_driver_with_the_matching_adapter(self):
        for platform, adapter_name in [
            ("linux", "X11Adapter"),
            ("darwin", "MacOSAdapter"),
            ("win32", "WindowsAdapter"),
        ]:
            with self.subTest(platform=platform):
                with mock.patch.object(sys, "platform", platform):
                    driver = driver_module.create_driver(Commands())
                    self.assertEqual(type(driver).__name__, "NativeDriver")
                    self.assertEqual(type(driver.adapter).__name__, adapter_name)


class MacOSWindowTests(unittest.TestCase):
    def setUp(self):
        self.adapter = MacOSAdapter(mock.Mock(spec=Commands))

    def test_single_owned_window_is_accepted(self):
        window = self.adapter._select_window(  # noqa: SLF001
            macos_payload(), pid=4242, title="fefw save"
        )
        self.assertEqual(window["id"], "6082")
        self.assertEqual(window["width"], 1280)

    def test_ambiguous_or_empty_discovery_is_rejected(self):
        payload = macos_payload()
        payload["windows"].append(dict(payload["windows"][0], id="1"))
        for candidate in (payload, {"windows": []}):
            with self.assertRaises(VerificationError):
                self.adapter._select_window(  # noqa: SLF001
                    candidate, pid=4242, title="FEFW"
                )

    def test_wrong_pid_title_or_geometry_is_rejected(self):
        for overrides in [
            {"pid": 999},
            {"title": "Another App"},
            {"width": 120},
            {"height": 90},
        ]:
            with self.subTest(overrides=overrides):
                with self.assertRaises(VerificationError):
                    self.adapter._select_window(  # noqa: SLF001
                        macos_payload(**overrides), pid=4242, title="FEFW"
                    )

    def test_malformed_geometry_is_rejected(self):
        payload = macos_payload()
        del payload["windows"][0]["width"]
        with self.assertRaises(VerificationError):
            self.adapter._select_window(payload, pid=4242, title="FEFW")  # noqa: SLF001


class WindowsWindowTests(unittest.TestCase):
    def setUp(self):
        self.adapter = WindowsAdapter(mock.Mock(spec=Commands))

    def test_single_owned_window_is_accepted(self):
        window = self.adapter._select(  # noqa: SLF001
            [
                {
                    "id": "131080",
                    "pid": 4242,
                    "title": "FEFW Save Editor",
                    "x": 0,
                    "y": 0,
                    "width": 1280,
                    "height": 872,
                }
            ],
            pid=4242,
            title="fefw save",
        )
        self.assertEqual(window["id"], "131080")

    def test_ambiguous_and_invalid_windows_are_rejected(self):
        window = {
            "id": "1",
            "pid": 4242,
            "title": "FEFW Save Editor",
            "x": 0,
            "y": 0,
            "width": 1280,
            "height": 872,
        }
        for candidates in (
            [window, dict(window, id="2")],
            [],
            [dict(window, pid=7)],
            [dict(window, width=10)],
        ):
            with self.assertRaises(VerificationError):
                self.adapter._select(candidates, pid=4242, title="FEFW")  # noqa: SLF001


class WindowsInputMappingTests(unittest.TestCase):
    def test_named_keys_and_modifiers_map_to_virtual_keys(self):
        self.assertEqual(parse_combo("return"), ([], 0x0D))
        self.assertEqual(parse_combo("Escape"), ([], 0x1B))
        self.assertEqual(parse_combo("ctrl+shift+g"), ([0x11, 0x10], 0x47))
        self.assertEqual(parse_combo("alt+Left"), ([0x12], 0x25))

    def test_unsupported_keys_are_rejected(self):
        for combo in ("", "hyper+a", "f13", "ctrl+"):
            with self.subTest(combo=combo):
                with self.assertRaises(VerificationError):
                    parse_combo(combo)


class MacOSCaptureNormalizationTests(unittest.TestCase):
    def test_retina_capture_is_scaled_to_window_points(self):
        from PIL import Image

        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "capture.png"
            Image.new("RGB", (2560, 1744), (10, 20, 30)).save(path)
            MacOSAdapter._normalize(path, {"width": 1280, "height": 872})  # noqa: SLF001
            with Image.open(path) as image:
                self.assertEqual(image.size, (1280, 872))

    def test_point_sized_capture_is_left_untouched(self):
        from PIL import Image

        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "capture.png"
            Image.new("RGB", (1280, 872), (10, 20, 30)).save(path)
            before = path.read_bytes()
            MacOSAdapter._normalize(path, {"width": 1280, "height": 872})  # noqa: SLF001
            self.assertEqual(path.read_bytes(), before)


if __name__ == "__main__":
    unittest.main()
