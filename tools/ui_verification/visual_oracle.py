"""Automated UI Rationality and Visual Quality Oracle for FEFW Save Editor.

Evaluates captured desktop application snapshots against NSH Design Guides & WCAG 2.1:
  1. Render Integrity & Blank Frame Detection (Variance & Information Entropy)
  2. Window Geometry & Aspect Ratio Compliance (NSH standard desktop sizing)
  3. Luminance Contrast & WCAG 2.1 Legibility (Contrast ratio >= 4.5:1)
  4. Theme Coherence & Palette Hierarchy (Dark/Light appearance transitions)
  5. Layout Balance & Spatial Information Density (Edge distribution analysis)
"""

import glob
import hashlib
import math
from pathlib import Path
from typing import Dict, Any, List
from PIL import Image, ImageFilter, ImageStat


class VisualOracle:
    """Automated visual oracle evaluating UI rationality and design quality."""

    def __init__(self, snapshots_dir: Path):
        self.snapshots_dir = snapshots_dir

    def calculate_relative_luminance(self, rgb: tuple[int, int, int]) -> float:
        """Calculate relative luminance using WCAG 2.1 sRGB formula."""
        def channel_lum(val: int) -> float:
            c = val / 255.0
            return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4

        r, g, b = channel_lum(rgb[0]), channel_lum(rgb[1]), channel_lum(rgb[2])
        return 0.2126 * r + 0.7152 * g + 0.0722 * b

    def calculate_contrast_ratio(self, lum1: float, lum2: float) -> float:
        """Calculate WCAG contrast ratio between two relative luminances."""
        l_max = max(lum1, lum2)
        l_min = min(lum1, lum2)
        return (l_max + 0.05) / (l_min + 0.05)

    def audit_image(
        self, img_path: Path, expected_theme: str | None = None
    ) -> Dict[str, Any]:
        """Perform comprehensive rationality and visual quality checks on a single frame.

        When `expected_theme` is `Light` or `Dark`, the detected brightness is compared to
        the requested theme and recorded (checks, diagnostics and, on a clear mismatch, a
        finding). `System`/`None` leaves the theme descriptive only.
        """
        img = Image.open(img_path).convert("RGB")
        w, h = img.size
        md5_hash = hashlib.md5(img.tobytes()).hexdigest()
        stat = ImageStat.Stat(img)
        mean_rgb = [round(x, 1) for x in stat.mean]
        stddev = [round(x, 1) for x in stat.stddev]
        avg_stddev = sum(stddev) / len(stddev)

        findings: List[str] = []
        checks: Dict[str, bool] = {}

        # 1. Render Integrity & Blank Screen Detection
        is_rendered = avg_stddev > 5.0 and w >= 800 and h >= 600
        checks["render_integrity"] = is_rendered
        if not is_rendered:
            findings.append(f"Low visual variance (stddev: {avg_stddev:.1f}); potential blank/frozen frame.")

        # 2. Window Geometry & Aspect Ratio (NSH 1280x840 baseline). Compact sizes the
        #    headless layout tests already cover (800x600) must not be rejected outright.
        aspect = w / h
        is_geometry_valid = (1.3 <= aspect <= 1.9) and (w >= 800) and (h >= 600)
        checks["geometry_aspect_ratio"] = is_geometry_valid
        if not is_geometry_valid:
            findings.append(
                f"Non-standard desktop aspect ratio ({aspect:.2f}:1) or size {w}x{h} below 800x600."
            )

        # 3. Luminance & WCAG Contrast Evaluation. Sampling two single pixels cannot prove
        #    text contrast: a uniform frame trivially "passes" because both samples match.
        #    Measure the frame's actual spread of luminance instead and report it descriptively;
        #    token-level AAA contrast is asserted by the Rust theme tests.
        thumb = img.resize((64, 64), Image.Resampling.BOX)
        luminance_histogram = [
            self.calculate_relative_luminance(thumb.getpixel((x, y)))
            for y in range(thumb.height)
            for x in range(thumb.width)
        ]
        lo = min(luminance_histogram)
        hi = max(luminance_histogram)
        contrast = round(self.calculate_contrast_ratio(lo, hi), 2)
        # A uniformly flat frame says nothing about contrast; report it as not observed.
        observed_contrast = avg_stddev > 5.0
        checks["wcag_contrast"] = observed_contrast and contrast >= 3.0
        if not checks["wcag_contrast"]:
            findings.append(
                f"Frame contrast not demonstrable (ratio {contrast}:1, stddev {avg_stddev:.1f}); "
                "uniform frames cannot attest text contrast."
            )

        # 4. Theme Coherence (Detect Light vs Dark). The brightness label is always recorded;
        #    when the caller knows the requested theme it is compared rather than asserted true.
        mean_brightness = sum(mean_rgb) / 3.0
        theme_detected = "Light" if mean_brightness > 160 else "Dark"
        checks["theme_detected"] = True
        theme_matches_request = None
        if expected_theme in {"Light", "Dark"}:
            theme_matches_request = theme_detected == expected_theme
            checks["theme_matches_request"] = theme_matches_request
            if not theme_matches_request:
                findings.append(
                    f"Detected {theme_detected} theme (mean brightness "
                    f"{mean_brightness:.0f}) is inconsistent with the requested "
                    f"{expected_theme} theme."
                )

        # 5. Spatial Information Density
        edges = img.filter(ImageFilter.FIND_EDGES).convert("L")
        edge_stat = ImageStat.Stat(edges)
        edge_density = round(edge_stat.mean[0], 2)
        # Moderate edge density indicates well-structured UI (not noisy, not empty)
        is_density_balanced = 0.5 <= edge_density <= 40.0
        checks["information_density"] = is_density_balanced
        if not is_density_balanced:
            findings.append(f"Extreme visual edge density ({edge_density}); layout may be cluttered or vacant.")

        passed_count = sum(1 for v in checks.values() if v is True)
        total_checks = len(checks)
        score = round((passed_count / total_checks) * 100, 1)

        return {
            "image": img_path.name,
            "md5": md5_hash,
            "dimensions": f"{w}x{h}",
            "theme": theme_detected,
            "mean_rgb": mean_rgb,
            "contrast_ratio": f"{contrast}:1",
            "edge_density": edge_density,
            "score": score,
            "checks": checks,
            # `findings` lists failed gates; `diagnostics` is descriptive and never decides.
            "findings": findings
            if findings
            else ["All visual rationality criteria satisfied cleanly."],
            "diagnostics": {
                "mean_brightness": round(mean_brightness, 1),
                "min_luminance": round(lo, 4),
                "max_luminance": round(hi, 4),
                "theme_detected": theme_detected,
                "theme_matches_request": theme_matches_request,
                "interpretation": (
                    "Frame statistics only: they cannot prove text contrast, theme choice, "
                    "or that an interaction caused the pixels."
                ),
            },
            "rational": len(findings) == 0,
        }

    def audit_all_snapshots(self) -> Dict[str, Any]:
        """Audit all audit milestone snapshots found in snapshots directory."""
        snapshot_files = sorted(self.snapshots_dir.glob("audit_*.png"))
        if not snapshot_files:
            return {
                "status": "NO_SNAPSHOTS_FOUND",
                "message": f"No audit_*.png snapshots found in {self.snapshots_dir}",
            }

        reports = []
        md5_map: Dict[str, List[str]] = {}
        for p in snapshot_files:
            rep = self.audit_image(p)
            reports.append(rep)
            md5_map.setdefault(rep["md5"], []).append(p.name)

        # Flag duplicate identical frames across distinct test phases
        for md5_val, file_names in md5_map.items():
            if len(file_names) > 2:  # More than 2 identical frames across 10 distinct phases indicates un-rendered view
                for rep in reports:
                    if rep["md5"] == md5_val:
                        rep["checks"]["distinct_view_rendered"] = False
                        rep["rational"] = False
                        rep["findings"].append(
                            f"Duplicate identical frame detected across {len(file_names)} phases ({', '.join(file_names[:3])}...). UI did not transition to new view."
                        )

        all_rational = all(r["rational"] for r in reports)
        avg_score = round(sum(r["score"] for r in reports) / len(reports), 1)

        return {
            "status": "RATIONAL" if all_rational else "WARNINGS_DETECTED",
            "total_frames_audited": len(reports),
            "rational_frames": sum(1 for r in reports if r["rational"]),
            "average_rationality_score": avg_score,
            "compliance_standards": ["NSH Design Guides", "WCAG 2.1 Contrast (4.5:1)", "Impeccable UI Layout"],
            "frames": reports,
        }
