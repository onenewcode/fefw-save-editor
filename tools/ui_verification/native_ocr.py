"""Parse Tesseract TSV output and resolve text targets."""

from __future__ import annotations

import csv
import io

from .models import VerificationError
from .text_analysis import group_ocr_visual_lines, normalize_text


def parse_ocr_words(output: str) -> list[dict]:
    """Parse valid words with geometry from Tesseract TSV output."""
    rows = csv.DictReader(io.StringIO(output), delimiter="\t")
    words: list[dict] = []
    for row in rows:
        word = (row.get("text") or "").strip()
        if not word:
            continue
        try:
            left = int(row["left"])
            top = int(row["top"])
            width = int(row["width"])
            height = int(row["height"])
            confidence = float(row["conf"])
        except (KeyError, TypeError, ValueError) as error:
            raise VerificationError(
                "Tesseract returned malformed TSV geometry"
            ) from error
        if width <= 0 or height <= 0:
            continue
        words.append(
            {
                "text": word,
                "left": left,
                "top": top,
                "width": width,
                "height": height,
                "confidence": confidence,
            }
        )
    return words


def _matching_words(
    visual_line: list[dict],
    normalized_words: list[str],
    query: str,
    match: str,
) -> list[dict]:
    query_tokens = query.split()
    token_count = len(query_tokens)
    for start in range(len(visual_line) - token_count + 1):
        end = start + token_count
        candidate = " ".join(normalized_words[start:end])
        if (
            (match == "exact" and candidate == query)
            or (match == "prefix" and candidate.startswith(query))
            or (match == "contains" and query in candidate)
        ):
            return visual_line[start:end]

    if match == "contains" and token_count == 1:
        return next(
            (
                [word]
                for word, normalized in zip(
                    visual_line, normalized_words, strict=True
                )
                if query in normalized
            ),
            [],
        )
    return []


def _match_quality(
    visual_line: list[dict],
    normalized_words: list[str],
    query: str,
    match: str,
    target_words: list[dict],
) -> int:
    """Rank a matched line: exact word sequence (0), prefix (1), substring (2)."""
    start = next(
        index
        for index, word in enumerate(visual_line)
        if word is target_words[0]
    )
    end = start + len(target_words)
    candidate = " ".join(normalized_words[start:end])
    if candidate == query:
        return 0
    if candidate.startswith(query):
        return 1
    return 2


def locate_text_matches(
    output: str,
    value: str,
    match: str,
    occurrence: int,
) -> dict:
    """Locate visual OCR lines and return the requested occurrence."""
    query = normalize_text(value)
    matches = []
    for visual_line in group_ocr_visual_lines(parse_ocr_words(output)):
        normalized_words = [
            normalize_text(word["text"]) for word in visual_line
        ]
        target_words = _matching_words(
            visual_line,
            normalized_words,
            query,
            match,
        )
        if not target_words:
            continue
        # Prefer the most specific line: an exact target word sequence beats a prefix, which
        # beats a substring, and a short line beats a long toolbar row that merely mentions the
        # same word ("Refresh Files" before the "Files" tab).
        quality = _match_quality(
            visual_line, normalized_words, query, match, target_words
        )
        line_left = min(word["left"] for word in visual_line)
        line_top = min(word["top"] for word in visual_line)
        line_right = max(
            word["left"] + word["width"] for word in visual_line
        )
        line_bottom = max(
            word["top"] + word["height"] for word in visual_line
        )
        left = min(word["left"] for word in target_words)
        top = min(word["top"] for word in target_words)
        right = max(word["left"] + word["width"] for word in target_words)
        bottom = max(word["top"] + word["height"] for word in target_words)
        matches.append(
            {
                "line": " ".join(word["text"] for word in visual_line),
                "bounds": [left, top, right - left, bottom - top],
                "line_bounds": [
                    line_left,
                    line_top,
                    line_right - line_left,
                    line_bottom - line_top,
                ],
                "words": visual_line,
                "quality": quality,
                "line_words": len(visual_line),
            }
        )

    matches.sort(
        key=lambda item: (
            item["quality"],
            item["line_words"],
            item["bounds"][1],
            item["bounds"][0],
        )
    )
    if occurrence >= len(matches):
        raise VerificationError(
            f"click_text target {value!r} matched {len(matches)} line(s), "
            f"but occurrence {occurrence} was requested"
        )
    return {
        "query": value,
        "match": match,
        "occurrence": occurrence,
        "match_count": len(matches),
        "chosen": matches[occurrence],
    }

# Complementary layouts: sparse text (11) and page-like blocks (3).
OCR_PAGE_SEGMENTATION_MODES = ("11", "3")


def prepare_image(path: Path) -> Path:
    """Write a grayscale, contrast-normalized copy for OCR.

    Colored controls (white text on a primary fill) are invisible to Tesseract on the raw
    capture; autocontrasted grayscale reads them without changing the geometry the TSV
    coordinates refer to.
    """
    from PIL import Image, ImageOps

    target = path.with_name(path.stem + ".ocr.png")
    try:
        with Image.open(path) as image:
            ImageOps.autocontrast(image.convert("L")).save(target)
    except (OSError, ValueError):
        return path
    return target


def read_text(invoke, path: Path, language: str) -> str:
    """Read visible text with complementary sparse and page layouts."""
    prepared = prepare_image(path)
    try:
        return "\n".join(
            invoke(
                "tesseract",
                [str(prepared), "stdout", "-l", language, "--psm", psm],
            )
            for psm in OCR_PAGE_SEGMENTATION_MODES
        )
    finally:
        if prepared != path:
            prepared.unlink(missing_ok=True)


def locate_text(
    invoke,
    path: Path,
    language: str,
    value: str,
    match: str,
    occurrence: int,
) -> dict:
    """Locate an OCR target in one native screenshot."""
    from .native_ocr import locate_text_matches

    prepared = prepare_image(path)
    try:
        last_error = None
        for psm in OCR_PAGE_SEGMENTATION_MODES:
            output = invoke(
                "tesseract",
                [
                    str(prepared),
                    "stdout",
                    "-l",
                    language,
                    "--psm",
                    psm,
                    "tsv",
                ],
            )
            try:
                location = locate_text_matches(output, value, match, occurrence)
            except VerificationError as error:
                last_error = error
                continue
            location["psm"] = psm
            return location
        assert last_error is not None
        raise last_error
    finally:
        if prepared != path:
            prepared.unlink(missing_ok=True)
