"""Visual oracle, pixel attribution, and capture normalization regressions."""

from PIL import Image, ImageDraw

import ui_verification as verify
from ui_verification.adapter_macos import normalize_retina_capture
from ui_verification.models import VerificationError
from ui_verification.scenario_pointer_actions import hover_change_sufficient, scoped_change

from .common import TemporaryTree
from .orchestration_base import OrchestrationBase


class OrchestrationVisualTests(OrchestrationBase):
    def test_visual_failure_is_not_overridden_by_successful_text(self):
        for visual in (
            {"rational": False, "checks": {"render_integrity": True}},
            {"rational": True, "checks": {"render_integrity": False}},
            {"rational": True, "checks": {}},
            {"rational": True, "checks": {"theme_detected": True}},
            {"rational": True, "checks": {"render_integrity": "true"}},
        ):
            with self.subTest(visual=visual):
                self.oracle.result = visual
                report = self.run_report()
                self.assertEqual(report["exit_code"], 1)
                self.assertIn(
                    "scene assertion(s) failed",
                    report["scenarios"][0]["reason"],
                )
                self.assertTrue(
                    any(
                        assertion["kind"].startswith("visual_oracle") and not assertion["passed"]
                        for assertion in report["scenarios"][0]["assertions"]
                    )
                )

    def test_real_visual_oracle_rejects_blank_synthetic_frame(self):
        self.oracle = verify.load_oracle()
        report = self.run_report()
        self.assertEqual(report["exit_code"], 1)
        self.assertFalse(report["scenarios"][0]["visual_heuristics"]["checks"]["render_integrity"])

    def test_identical_frames_do_not_satisfy_different_scene_markers(self):
        report = self.run_report(
            [
                {"id": "scene_one", "session": "loaded", "expect_text": ["Scene One"]},
                {"id": "scene_two", "session": "loaded", "expect_text": ["Scene Two"]},
            ]
        )
        self.assertEqual(report["exit_code"], 1)
        self.assertEqual([row["status"] for row in report["scenarios"]], ["passed", "failed"])
        self.assertEqual(report["identical_frame_groups"], [["scene_one", "scene_two"]])
        expect_text = next(
            assertion
            for assertion in report["scenarios"][1]["assertions"]
            if assertion["kind"] == "expect_text"
        )
        self.assertFalse(expect_text["passed"])

    def test_distinct_frame_without_assertions_is_unverified(self):
        self.configure_driver = lambda driver: setattr(driver, "colors", ["white", "red"])
        report = self.run_report(
            [
                {"id": "scene_one", "session": "loaded", "expect_text": ["Scene One"]},
                {"id": "scene_two", "session": "loaded", "expect_text": []},
            ]
        )
        self.assertEqual((report["status"], report["exit_code"]), ("not_verified", 2))
        self.assertNotEqual(
            report["scenarios"][0]["pixel_sha256"],
            report["scenarios"][1]["pixel_sha256"],
        )
        self.assertEqual(report["scenarios"][1]["status"], "not_verified")
        self.assertFalse(report["identical_frame_groups"])

    def test_identical_frame_is_diagnostic_when_both_explicit_markers_match(self):
        report = self.run_report(
            [
                {"id": "scene_one", "session": "loaded", "expect_text": ["Scene One"]},
                {
                    "id": "scene_one_again",
                    "session": "loaded",
                    "expect_text": ["Scene One"],
                },
            ]
        )
        self.assertEqual(report["exit_code"], 0)
        self.assertEqual(report["identical_frame_groups"], [["scene_one", "scene_one_again"]])
        self.assertIn("Diagnostic only", report["frame_hash_interpretation"])

    def test_action_assertions_are_bounded_and_recorded(self):
        self.configure_driver = lambda driver: setattr(
            driver,
            "texts",
            ["Loading", "Ready", "Scene One", "Scene One", "Scene One"],
        )
        report = self.run_report(
            [
                {
                    "id": "assertion_actions",
                    "session": "loaded",
                    "expect_text": ["Scene One"],
                    "actions": [
                        {
                            "id": "wait_ready",
                            "kind": "wait_text",
                            "value": "Ready",
                            "timeout": 0.1,
                        },
                        {
                            "id": "observe_ready",
                            "kind": "expect_text",
                            "value": "Scene One",
                            "timeout": 0.1,
                        },
                        {
                            "id": "forbid_error",
                            "kind": "forbid_text",
                            "value": "Error",
                            "timeout": 0.1,
                        },
                    ],
                }
            ]
        )
        self.assertEqual(report["exit_code"], 0)
        actions = report["scenarios"][0]["actions"]
        self.assertEqual(
            [action["text_assertion"]["kind"] for action in actions if "text_assertion" in action],
            ["wait_text", "expect_text", "forbid_text"],
        )
        self.assertTrue(
            all(
                action["text_assertion"]["passed"]
                for action in actions
                if "text_assertion" in action
            )
        )
        text_actions = [action for action in actions if "text_assertion" in action]
        self.assertEqual(text_actions[0]["text_assertion"]["attempts"], 2)

    def test_hover_and_keyboard_focus_require_observable_pixel_changes(self):
        def configure(driver):
            driver.colors = [
                "white",
                "white",
                "black",
                "black",
                "white",
                "white",
            ]
            driver.texts = ["Scene One"] * 6

        self.configure_driver = configure
        report = self.run_report(
            [
                {
                    "id": "interaction_states",
                    "session": "loaded",
                    "expect_text": ["Scene One"],
                    "actions": [
                        {
                            "kind": "hover_text",
                            "value": "Save",
                            "min_changed_pixels": 100,
                        },
                        {
                            "kind": "focus_key",
                            "value": "Tab",
                            "min_changed_pixels": 100,
                        },
                    ],
                }
            ]
        )
        self.assertEqual(report["exit_code"], 0)
        actions = report["scenarios"][0]["actions"]
        hover = next(action["hover_assertion"] for action in actions if "hover_assertion" in action)
        focus = next(action["focus_assertion"] for action in actions if "focus_assertion" in action)
        self.assertGreaterEqual(hover["changed_pixels"], 100)
        self.assertGreaterEqual(focus["changed_pixels"], 100)

    def test_region_rules_and_reported_assertions_are_enforced(self):
        report = self.run_report(
            [
                {
                    "id": "region",
                    "session": "loaded",
                    "expect_text": ["Scene One"],
                    "regions": [
                        {
                            "name": "content",
                            "bounds": [0, 0, 1, 1],
                            "expect_text": ["Scene One"],
                            "forbid_text": ["Error"],
                            "min_ocr_tokens": 5,
                            "min_edge_density": 0,
                        }
                    ],
                    "edge_checks": [{"side": "right", "band_px": 2, "max_stddev": 255}],
                }
            ]
        )
        self.assertEqual(report["exit_code"], 0)
        kinds = {assertion["kind"] for assertion in report["scenarios"][0]["assertions"]}
        self.assertTrue(
            {
                "region_expect_text",
                "region_forbid_text",
                "region_ocr_tokens",
                "region_edge_density",
                "edge_variation",
            }.issubset(kinds)
        )

    def test_uniform_frame_cannot_attest_contrast(self):
        self.oracle = verify.load_oracle()
        frame = self.root / "uniform.png"
        Image.new("RGB", (1280, 840), "white").save(frame)
        visual = self.oracle.audit_image(frame)
        self.assertFalse(
            visual["checks"]["wcag_contrast"],
            "a flat frame must not report a contrast pass",
        )
        self.assertIn("cannot attest text contrast", " ".join(visual["findings"]))

    def test_compact_window_size_is_not_rejected_as_nonstandard(self):
        self.oracle = verify.load_oracle()
        frame = self.root / "compact.png"
        image = Image.new("RGB", (800, 600), "white")
        draw = ImageDraw.Draw(image)
        for x in range(0, 800, 40):
            draw.line([(x, 0), (x, 600)], fill="black", width=2)
        image.save(frame)
        visual = self.oracle.audit_image(frame)
        self.assertTrue(
            visual["checks"]["geometry_aspect_ratio"],
            "800x600 is a supported compact layout",
        )

    def test_detected_theme_is_compared_to_the_requested_theme(self):
        self.oracle = verify.load_oracle()
        frame = self.root / "theme.png"
        Image.new("RGB", (1280, 840), "white").save(frame)

        # A white frame reads as Light. Requested Light matches; requested Dark does not and
        # is reported, so the brightness label is no longer asserted true unconditionally.
        light = self.oracle.audit_image(frame, expected_theme="Light")
        self.assertTrue(light["checks"]["theme_matches_request"])
        self.assertTrue(light["diagnostics"]["theme_matches_request"])

        dark = self.oracle.audit_image(frame, expected_theme="Dark")
        self.assertFalse(dark["checks"]["theme_matches_request"])
        self.assertFalse(dark["diagnostics"]["theme_matches_request"])
        self.assertIn("requested Dark", " ".join(dark["findings"]))

        # System / unspecified leaves the theme descriptive only.
        auto = self.oracle.audit_image(frame)
        self.assertNotIn("theme_matches_request", auto["checks"])

    def test_pixel_provenance_is_recorded_apart_from_the_action(self):
        report = self.run_report(
            [{"id": "scene_one", "session": "loaded", "expect_text": ["Scene One"]}]
        )
        provenance = report["scenarios"][0]["pixel_provenance"]
        window = report["scenarios"][0]["window"]
        self.assertEqual(provenance["geometry"]["width"], window["width"])
        self.assertEqual(provenance["geometry"]["height"], window["height"])
        self.assertEqual(provenance["pixel_sha256"], report["scenarios"][0]["pixel_sha256"])
        self.assertIn("Provenance only", provenance["note"])


class OrchestrationPixelAttributionTests(TemporaryTree):
    """A pixel change only counts when it lands on the element the action targeted."""

    def test_hover_change_outside_the_target_is_not_credited(self):
        before = self.root / "before.png"
        after = self.root / "after.png"
        Image.new("RGB", (400, 300), "white").save(before)
        image = Image.new("RGB", (400, 300), "white")
        draw = ImageDraw.Draw(image)
        # A bright change far from the alleged hover target (a blinking clock, say).
        draw.rectangle([300, 250, 340, 290], fill="black")
        image.save(after)

        observation = scoped_change(before, after, bounds=(10, 10, 60, 20))
        self.assertEqual(observation["inside"], 0)
        self.assertGreater(observation["outside"], 0)
        self.assertFalse(
            hover_change_sufficient(observation, 1),
            "a change somewhere else must not prove the hover landed",
        )

    def test_hover_change_on_the_target_is_credited(self):
        before = self.root / "hover_before.png"
        after = self.root / "hover_after.png"
        Image.new("RGB", (400, 300), "white").save(before)
        image = Image.new("RGB", (400, 300), "white")
        draw = ImageDraw.Draw(image)
        # The wash covers the located element itself.
        draw.rectangle([10, 10, 69, 29], fill="black")
        image.save(after)

        observation = scoped_change(before, after, bounds=(10, 10, 60, 20))
        self.assertEqual(observation["outside"], 0)
        self.assertGreater(observation["inside"], 0)
        self.assertTrue(hover_change_sufficient(observation, 1))


class CaptureNormalizationTests(TemporaryTree):
    """A differently shaped capture must not be stretched onto the window."""

    def _png(self, size, color="white"):
        path = self.root / f"cap_{size[0]}x{size[1]}.png"
        Image.new("RGB", size, color).save(path)
        return path

    def test_uniform_retina_scale_is_accepted_and_recorded(self):
        path = self._png((200, 100))
        window = {"width": 100, "height": 50}
        normalize_retina_capture(path, window)
        self.assertEqual(window["capture_raw_size"], [200, 100])
        self.assertEqual(window["capture_scale"], 2.0)
        with Image.open(path) as image:
            self.assertEqual(image.size, (100, 50))

    def test_matching_size_is_untouched(self):
        path = self._png((100, 50))
        window = {"width": 100, "height": 50}
        normalize_retina_capture(path, window)
        self.assertEqual(window["capture_scale"], 1.0)

    def test_non_uniform_shape_is_rejected(self):
        # 200×150 is not a uniform scale of 100×50 (scale_y is 3, scale_x is 2).
        path = self._png((200, 150))
        with self.assertRaises(VerificationError):
            normalize_retina_capture(path, {"width": 100, "height": 50})
