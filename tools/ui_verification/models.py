"""Shared value types and policy constants for UI verification."""

from dataclasses import dataclass
import os
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
HAS_SAFE_DIR_FD = hasattr(os, "O_NOFOLLOW") and os.open in os.supports_dir_fd
REQUIRED_VISUAL_CHECKS = {
    "render_integrity",
    "geometry_aspect_ratio",
    "wcag_contrast",
    "theme_detected",
    "information_density",
}
SUPPORTED_LANGUAGES = {"en-US", "zh-CN", "ja-JP"}
SUPPORTED_THEMES = {"System", "Light", "Dark"}
NATIVE_RENDER_READY_SECONDS = 2.5
SCRIPT_RANGES = {
    "latin": (
        (0x0041, 0x005A),
        (0x0061, 0x007A),
        (0x00C0, 0x024F),
    ),
    "han": ((0x3400, 0x4DBF), (0x4E00, 0x9FFF), (0xF900, 0xFAFF)),
    "hiragana": ((0x3040, 0x309F),),
    "katakana": ((0x30A0, 0x30FF), (0x31F0, 0x31FF)),
    "hangul": ((0x1100, 0x11FF), (0x3130, 0x318F), (0xAC00, 0xD7AF)),
    "cyrillic": ((0x0400, 0x052F),),
    "arabic": ((0x0600, 0x06FF),),
}
TRADITIONAL_ONLY_HAN = set(
    "這們為與來開關選擇變歷錄據檔復舊會時間說讀寫認設體儲將應該顯資視圍於從進階級權獲現載擊總態轉換數專頁圖標問題還無並後隻製"
)


class VerificationError(RuntimeError):
    """An attempted preparation, command or observation failed."""


class NotVerified(VerificationError):
    """The environment or requested scenario lacks the required evidence path."""


@dataclass(frozen=True)
class Options:
    fixture_dir: Path
    app_bin: Path = REPO_ROOT / "target/debug/fefw-ui"
    # Production CLI used for semantic history assertions against `history.redb`.
    cli_bin: Path = REPO_ROOT / "target/debug/fefw-editor"
    output_dir: Path = REPO_ROOT / "target/test-reports"
    scenario_plan: Path | None = None
    window_title: str = "FEFW Save Editor"
    timeout: float = 8.0
    settle: float = 0.4
    ocr_language: str = "eng"
    language: str = "en-US"
    theme: str = "Dark"
    xdotool_path: Path | None = None
    tesseract_path: Path | None = None
    import_path: Path | None = None
    screencapture_path: Path | None = None
    swiftc_path: Path | None = None
    powershell_path: Path | None = None
    tesseract_data: Path | None = None
    native_library_path: Path | None = None


@dataclass(frozen=True)
class RegionRule:
    name: str
    bounds: tuple[float, float, float, float]
    expect_text: tuple[str, ...] = ()
    forbid_text: tuple[str, ...] = ()
    require_scripts: tuple[str, ...] = ()
    forbid_scripts: tuple[str, ...] = ()
    script_exceptions: tuple[str, ...] = ()
    min_edge_density: float | None = None
    min_ocr_tokens: int | None = None


@dataclass(frozen=True)
class EdgeRule:
    side: str
    band_px: int = 3
    max_stddev: float = 8.0


@dataclass(frozen=True)
class FilesystemRule:
    name: str
    root: str
    kind: str
    path: str = "**/*"
    min_count: int | None = None
    max_count: int | None = None
    table: str | None = None


@dataclass(frozen=True)
class ForbiddenFunction:
    description: str
    labels: dict[str, tuple[str, ...]]


@dataclass(frozen=True)
class Scenario:
    id: str
    session: str
    expect_text: tuple[str, ...]
    language: str = "en-US"
    theme: str = "Dark"
    actions: tuple[dict, ...] = ()
    ocr_language: str = "eng"
    forbid_text: tuple[str, ...] = ()
    require_scripts: tuple[str, ...] = ()
    forbid_scripts: tuple[str, ...] = ()
    regions: tuple[RegionRule, ...] = ()
    edge_rules: tuple[EdgeRule, ...] = ()
    filesystem_rules: tuple[FilesystemRule, ...] = ()
    window_size: tuple[int, int] | None = None
    fresh_launch: bool = False
    function_ids: tuple[str, ...] = ()
    forbidden_function_ids: tuple[str, ...] = ()


def click_text(value: str, *, match: str = "exact", occurrence: int = 0) -> dict:
    return {
        "kind": "click_text",
        "value": value,
        "match": match,
        "occurrence": occurrence,
    }
