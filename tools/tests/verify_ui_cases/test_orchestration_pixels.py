"""Spatial attribution of hover and focus pixel evidence."""

from .common import *  # noqa: F403


class OrchestrationPixelAttributionTests(TemporaryTree):  # noqa: F405
    """A pixel change only counts when it lands on the element the action targeted."""
    def test_hover_change_outside_the_target_is_not_credited(self):
        from ui_verification.scenario_pointer_actions import (
            hover_change_sufficient,
            scoped_change,
        )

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
        from ui_verification.scenario_pointer_actions import (
            hover_change_sufficient,
            scoped_change,
        )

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


class CaptureNormalizationTests(TemporaryTree):  # noqa: F405
    """A differently shaped capture must not be stretched onto the window."""

    def _png(self, size, color="white"):
        from PIL import Image

        path = self.root / f"cap_{size[0]}x{size[1]}.png"
        Image.new("RGB", size, color).save(path)
        return path

    def test_uniform_retina_scale_is_accepted_and_recorded(self):
        from ui_verification.capture_normalize import normalize_retina_capture

        path = self._png((200, 100))
        window = {"width": 100, "height": 50}
        normalize_retina_capture(path, window)
        self.assertEqual(window["capture_raw_size"], [200, 100])
        self.assertEqual(window["capture_scale"], 2.0)
        from PIL import Image

        with Image.open(path) as image:
            self.assertEqual(image.size, (100, 50))

    def test_matching_size_is_untouched(self):
        from ui_verification.capture_normalize import normalize_retina_capture

        path = self._png((100, 50))
        window = {"width": 100, "height": 50}
        normalize_retina_capture(path, window)
        self.assertEqual(window["capture_scale"], 1.0)

    def test_non_uniform_shape_is_rejected(self):
        from ui_verification.capture_normalize import normalize_retina_capture
        from ui_verification.models import VerificationError

        # 200×150 is not a uniform scale of 100×50 (scale_y is 3, scale_x is 2).
        path = self._png((200, 150))
        with self.assertRaises(VerificationError):
            normalize_retina_capture(path, {"width": 100, "height": 50})
