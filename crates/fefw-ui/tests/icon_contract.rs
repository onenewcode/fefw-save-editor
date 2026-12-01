//! Guards the SVG-only icon policy across presentation sources, tests, examples, and locale packs.

use std::fs;
use std::path::Path;

fn icon_placeholder(character: char) -> bool {
    matches!(
        character as u32,
        0x00A9
            | 0x00AE
            | 0x203C
            | 0x2049
            | 0x2122
            | 0x2139
            | 0x2190..=0x21FF
            | 0x2300..=0x23FF
            | 0x24C2
            | 0x2500..=0x27FF
            | 0x2934..=0x2935
            | 0x2B00..=0x2BFF
            | 0x3030
            | 0x303D
            | 0x3297
            | 0x3299
            | 0x1F000..=0x1FAFF
            | 0xFE0E..=0xFE0F
            | 0x20E3
    )
}

fn collect_placeholders(directory: &Path, violations: &mut Vec<String>) {
    for entry in fs::read_dir(directory).expect("icon policy source directory must exist") {
        let path = entry
            .expect("icon policy source entry must be readable")
            .path();
        if path.is_dir() {
            collect_placeholders(&path, violations);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "rs" || extension == "yml")
        {
            let source = fs::read_to_string(&path).expect("icon policy sources must be UTF-8");
            for (line_index, line) in source.lines().enumerate() {
                for character in line
                    .chars()
                    .filter(|character| icon_placeholder(*character))
                {
                    violations.push(format!(
                        "{}:{}: U+{:04X}",
                        path.display(),
                        line_index + 1,
                        character as u32
                    ));
                }
            }
        }
    }
}

fn presentation_placeholders(root: &Path) -> Vec<String> {
    let mut violations = Vec::new();
    for directory in ["src", "tests", "examples", "locales"] {
        collect_placeholders(&root.join(directory), &mut violations);
    }
    violations.sort();
    violations
}

#[test]
fn presentation_uses_svg_icons_instead_of_unicode_placeholders() {
    let violations = presentation_placeholders(Path::new(env!("CARGO_MANIFEST_DIR")));
    assert!(
        violations.is_empty(),
        "replace icon placeholders with SVG assets:\n{}",
        violations.join("\n")
    );
}

#[test]
fn icon_policy_keeps_localized_text_and_punctuation() {
    assert!(
        "角色阵容、ユニット一覧 · 0x01 — 12…"
            .chars()
            .all(|character| !icon_placeholder(character))
    );
    for codepoint in [
        0x00A9, 0x00AE, 0x203C, 0x2049, 0x2122, 0x2139, 0x2192, 0x2315, 0x24C2, 0x25B2, 0x26A0,
        0x2713, 0x2715, 0x2934, 0x2935, 0x3030, 0x303D, 0x3297, 0x3299, 0x1F4C1,
    ] {
        assert!(
            icon_placeholder(
                char::from_u32(codepoint).expect("policy example must be valid Unicode")
            ),
            "U+{codepoint:04X} must use SVG"
        );
    }
}

#[test]
fn presentation_scan_includes_nested_examples_and_preserves_locale_text() {
    let root = tempfile::tempdir().expect("icon policy fixture must be created");
    for directory in ["src", "tests", "examples/nested", "locales"] {
        fs::create_dir_all(root.path().join(directory))
            .expect("icon policy fixture directory must be created");
    }
    let example = root.path().join("examples").join("nested").join("icon.rs");
    let placeholder = char::from_u32(0x2139).expect("information symbol must be valid Unicode");
    fs::write(&example, format!("text(\"{placeholder}\")"))
        .expect("icon policy example fixture must be written");
    fs::write(
        root.path().join("locales/zh-CN.yml"),
        "title: 角色阵容、ユニット一覧 · 0x01 — 12…",
    )
    .expect("icon policy locale fixture must be written");

    assert_eq!(
        presentation_placeholders(root.path()),
        vec![format!("{}:1: U+2139", example.display())],
        "nested examples must be scanned while localized text remains valid"
    );
}

#[test]
fn line_assets_share_current_color_and_the_same_stroke_weight() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icons");
    let mut count = 0;
    for entry in fs::read_dir(directory).expect("icon assets must exist") {
        let path = entry.expect("icon asset must be readable").path();
        if path.extension().is_none_or(|extension| extension != "svg") {
            continue;
        }
        count += 1;
        if path.file_name().is_some_and(|name| name == "github.svg") {
            continue;
        }
        let source = fs::read_to_string(&path).expect("SVG assets must be UTF-8");
        assert!(
            source.contains("stroke=\"currentColor\""),
            "{} must inherit the semantic foreground",
            path.display()
        );
        let attribute = |name: &str| {
            source
                .split_once(&format!("{name}=\""))
                .and_then(|(_, rest)| rest.split_once('"').map(|(value, _)| value))
                .unwrap_or_else(|| panic!("{} has no {name}", path.display()))
        };
        let width: f32 = attribute("viewBox")
            .split_whitespace()
            .nth(2)
            .expect("SVG viewBox must include a width")
            .parse()
            .expect("SVG width must be numeric");
        let stroke: f32 = attribute("stroke-width")
            .parse()
            .expect("SVG stroke width must be numeric");
        assert!(
            (stroke * 16.0 / width - 1.5).abs() < 0.001,
            "{} must draw a 1.5pt stroke at 16pt",
            path.display()
        );
    }
    assert!(
        count <= 22,
        "keep the shared icon family within its 22-asset budget, found {count}"
    );
}
