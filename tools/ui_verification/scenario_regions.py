"""Region crops, local OCR policies, and edge-band assertions."""

from __future__ import annotations

from pathlib import Path

from .models import SCRIPT_RANGES, Scenario, VerificationError
from .scenario_assertions import record
from .text_analysis import (
    normalize_text,
    ocr_token_count,
    script_report_with_exceptions,
    text_contains,
)


def evaluate_regions_and_edges(
    scenario: Scenario,
    driver,
    screenshot: Path,
    directory: Path,
    result: dict,
) -> list[tuple[str, str, int]]:
    """Crop scenario regions, analyze OCR/imaging, and check edge bands."""
    from PIL import Image, ImageFilter, ImageStat

    result["regions"] = []
    scoped_script_exceptions: list[tuple[str, str, int]] = []
    with Image.open(screenshot) as image:
        rgb = image.convert("RGB")
        for region in scenario.regions:
            x_ratio, y_ratio, width_ratio, height_ratio = region.bounds
            box = (
                int(round(x_ratio * image.width)),
                int(round(y_ratio * image.height)),
                int(round((x_ratio + width_ratio) * image.width)),
                int(round((y_ratio + height_ratio) * image.height)),
            )
            box = (
                max(0, box[0]),
                max(0, box[1]),
                min(image.width, box[2]),
                min(image.height, box[3]),
            )
            if box[2] <= box[0] or box[3] <= box[1]:
                raise VerificationError(
                    f"region {region.name!r} resolves to an empty pixel crop"
                )
            crop_path = directory / f"{scenario.id}.{region.name}.png"
            crop = rgb.crop(box)
            crop.save(crop_path)
            region_text = driver.read_text(
                crop_path, scenario.ocr_language
            )
            region_ocr_path = (
                directory / f"{scenario.id}.{region.name}.ocr.txt"
            )
            region_ocr_path.write_text(region_text, encoding="utf-8")
            edge_density = round(
                ImageStat.Stat(
                    crop.filter(ImageFilter.FIND_EDGES).convert("L")
                ).mean[0],
                3,
            )
            token_count = ocr_token_count(region_text)
            region_report = {
                "name": region.name,
                "normalized_bounds": list(region.bounds),
                "pixel_bounds": list(box),
                "crop": str(crop_path),
                "ocr_text": str(region_ocr_path),
                "observed_text": normalize_text(region_text)[:1200],
                "edge_density": edge_density,
                "ocr_token_count": token_count,
            }
            region_analysis_text, region_script_reports = (
                script_report_with_exceptions(
                    region_text,
                    tuple(SCRIPT_RANGES),
                    region.script_exceptions,
                )
            )
            region_report["script_exceptions"] = list(
                region.script_exceptions
            )
            region_report["script_analysis_text"] = normalize_text(
                region_analysis_text
            )[:1200]
            normalized_region_text = normalize_text(region_text)
            for exception in region.script_exceptions:
                observed_count = normalized_region_text.count(
                    normalize_text(exception)
                )
                scoped_script_exceptions.append(
                    (region.name, exception, observed_count)
                )
            result["regions"].append(region_report)
            _record_region_assertions(
                region,
                region_text,
                region_report,
                region_script_reports,
                token_count,
                edge_density,
                result,
            )

        for edge in scenario.edge_rules:
            band = min(
                edge.band_px,
                image.width
                if edge.side in {"left", "right"}
                else image.height,
            )
            edge_box = {
                "left": (0, 0, band, image.height),
                "right": (image.width - band, 0, image.width, image.height),
                "top": (0, 0, image.width, band),
                "bottom": (0, image.height - band, image.width, image.height),
            }[edge.side]
            stddev = ImageStat.Stat(rgb.crop(edge_box)).stddev
            observed = round(sum(stddev) / len(stddev), 3)
            record(
                result,
                "edge_variation",
                passed=observed <= edge.max_stddev,
                expected={"maximum": edge.max_stddev, "band_px": band},
                observed=observed,
                scope=edge.side,
            )
    return scoped_script_exceptions


def _record_region_assertions(
    region,
    region_text: str,
    region_report: dict,
    region_script_reports: dict,
    token_count: int,
    edge_density: float,
    result: dict,
) -> None:
    observed = region_report["observed_text"]
    for fragment in region.expect_text:
        record(
            result,
            "region_expect_text",
            passed=text_contains(region_text, fragment),
            expected=fragment,
            observed=observed,
            scope=region.name,
        )
    for fragment in region.forbid_text:
        record(
            result,
            "region_forbid_text",
            passed=not text_contains(region_text, fragment),
            expected={"absent": fragment},
            observed=observed,
            scope=region.name,
        )
    if region.min_ocr_tokens is not None:
        record(
            result,
            "region_ocr_tokens",
            passed=token_count >= region.min_ocr_tokens,
            expected={"minimum": region.min_ocr_tokens},
            observed=token_count,
            scope=region.name,
        )
    if region.min_edge_density is not None:
        record(
            result,
            "region_edge_density",
            passed=edge_density >= region.min_edge_density,
            expected={"minimum": region.min_edge_density},
            observed=edge_density,
            scope=region.name,
        )
    region_scripts = tuple(
        dict.fromkeys((*region.require_scripts, *region.forbid_scripts))
    )
    if not region_scripts:
        return
    reports = {
        script: region_script_reports[script] for script in region_scripts
    }
    region_report["scripts"] = reports
    for script in region.require_scripts:
        record(
            result,
            "region_require_script",
            passed=reports[script]["count"] > 0,
            expected={"script": script, "minimum": 1},
            observed=reports[script],
            scope=f"{region.name}:{script}",
        )
    for script in region.forbid_scripts:
        record(
            result,
            "region_forbid_script",
            passed=reports[script]["count"] == 0,
            expected={"script": script, "maximum": 0},
            observed=reports[script],
            scope=f"{region.name}:{script}",
        )
