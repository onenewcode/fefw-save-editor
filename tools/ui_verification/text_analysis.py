"""Locale-script and Traditional-Han leakage analysis."""

from __future__ import annotations

from .models import SCRIPT_RANGES, TRADITIONAL_ONLY_HAN


def normalize_text(value: str) -> str:
    return " ".join(value.casefold().split())


def text_contains(haystack: str, needle: str) -> bool:
    return normalize_text(needle) in normalize_text(haystack)


def text_matches(line: str, query: str, match: str) -> bool:
    line_text = normalize_text(line)
    query_text = normalize_text(query)
    if match == "exact":
        return line_text == query_text
    if match == "prefix":
        return line_text.startswith(query_text)
    return query_text in line_text


def group_ocr_visual_lines(words: list[dict]) -> list[list[dict]]:
    """Group OCR fragments by visual row, including fragments Tesseract splits."""
    rows: list[list[dict]] = []
    for word in sorted(words, key=lambda item: (item["top"], item["left"])):
        top = word["top"]
        bottom = top + word["height"]
        candidate = None
        for row in reversed(rows[-8:]):
            row_top = min(item["top"] for item in row)
            row_bottom = max(item["top"] + item["height"] for item in row)
            overlap = min(bottom, row_bottom) - max(top, row_top)
            minimum_height = min(word["height"], row_bottom - row_top)
            if minimum_height > 0 and overlap / minimum_height >= 0.5:
                candidate = row
                break
        if candidate is None:
            rows.append([word])
        else:
            candidate.append(word)
    for row in rows:
        row.sort(key=lambda item: item["left"])
    rows.sort(key=lambda row: (min(item["top"] for item in row), min(item["left"] for item in row)))
    return rows


def script_report(text: str, scripts: tuple[str, ...]) -> dict[str, dict]:
    counts = {script: 0 for script in scripts}
    examples = {script: [] for script in scripts}
    for character in text:
        codepoint = ord(character)
        for script in scripts:
            if any(start <= codepoint <= end for start, end in SCRIPT_RANGES[script]):
                counts[script] += 1
                if character not in examples[script] and len(examples[script]) < 12:
                    examples[script].append(character)
    return {
        script: {"count": counts[script], "examples": examples[script]}
        for script in scripts
    }


def script_report_with_exceptions(
    text: str, scripts: tuple[str, ...], exceptions: tuple[str, ...]
) -> tuple[str, dict[str, dict]]:
    """Analyze scripts after removing exact, declared translation labels."""
    analysis_text = text
    for exception in exceptions:
        analysis_text = analysis_text.replace(exception, "")
    return analysis_text, script_report(analysis_text, scripts)


def ocr_token_count(text: str) -> int:
    return sum(character.isalnum() for character in text)


def traditional_only_han_report(text: str) -> dict:
    counts: dict[str, int] = {}
    for character in text:
        if character in TRADITIONAL_ONLY_HAN:
            counts[character] = counts.get(character, 0) + 1
    return {
        "count": sum(counts.values()),
        "examples": sorted(counts),
        "counts": counts,
    }
