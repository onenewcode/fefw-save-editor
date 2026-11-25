//! Static contracts for the locale packs shipped with the native UI.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_yaml::Value;

use fefw_ui::ui::settings_dialog::GITHUB_REPO_URL;

fn locale_files() -> Vec<PathBuf> {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
    let mut files = fs::read_dir(directory)
        .expect("locale directory should be readable")
        .map(|entry| entry.expect("locale entry should be readable").path())
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| matches!(extension, "yml" | "yaml"))
        })
        .collect::<Vec<_>>();
    files.sort();
    files
}

fn flatten(value: &Value, path: &mut Vec<String>, output: &mut BTreeMap<String, String>) {
    match value {
        Value::Mapping(mapping) => {
            for (key, child) in mapping {
                let key = key.as_str().expect("locale mapping keys should be strings");
                path.push(key.to_owned());
                flatten(child, path, output);
                path.pop();
            }
        }
        Value::Sequence(sequence) => {
            for (index, child) in sequence.iter().enumerate() {
                path.push(format!("[{index}]"));
                flatten(child, path, output);
                path.pop();
            }
        }
        Value::String(text) => {
            output.insert(path.join("."), text.clone());
        }
        other => panic!(
            "locale value at {} should be a string, found {other:?}",
            path.join(".")
        ),
    }
}

fn load_locales() -> BTreeMap<String, BTreeMap<String, String>> {
    locale_files()
        .into_iter()
        .map(|path| {
            let code = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .expect("locale file should have a UTF-8 stem")
                .to_owned();
            let value: Value = serde_yaml::from_str(
                &fs::read_to_string(&path).expect("locale file should be readable"),
            )
            .expect("locale YAML should parse");
            let mut entries = BTreeMap::new();
            flatten(&value, &mut Vec::new(), &mut entries);
            (code, entries)
        })
        .collect()
}

fn rust_sources() -> Vec<PathBuf> {
    fn visit(directory: &Path, output: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(directory)
            .expect("UI source directory should be readable")
            .map(|entry| entry.expect("UI source entry should be readable"))
        {
            let path = entry.path();
            if path.is_dir() {
                visit(&path, output);
            } else if path.extension().and_then(|value| value.to_str()) == Some("rs") {
                output.push(path);
            }
        }
    }

    let mut sources = Vec::new();
    visit(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut sources,
    );
    // The application layer produces stable pending-field ids (`convoy.slots`,
    // `economy.settings`, ...) that are not locale keys; only presentation code
    // carries user-facing copy.
    sources.retain(|path| {
        !path
            .components()
            .any(|part| part.as_os_str() == "application")
    });
    sources.sort();
    sources
}

fn referenced_locale_keys(
    sources: &[PathBuf],
    locale_prefixes: &BTreeSet<&str>,
) -> BTreeSet<String> {
    sources
        .iter()
        .flat_map(|path| {
            fs::read_to_string(path)
                .expect("UI source should be readable")
                .split('"')
                .skip(1)
                .step_by(2)
                .filter_map(|literal| {
                    let (prefix, suffix) = literal.split_once('.')?;
                    let key_shape = !literal.chars().any(char::is_whitespace)
                        && !literal
                            .chars()
                            .any(|character| matches!(character, '{' | '}' | '/' | '\\'))
                        && literal.chars().all(|character| {
                            character.is_ascii_alphanumeric() || "._-".contains(character)
                        });
                    (key_shape && locale_prefixes.contains(prefix) && !suffix.is_empty())
                        .then(|| literal.to_owned())
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn placeholders(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut remainder = text;
    while let Some(start) = remainder.find('{') {
        remainder = &remainder[start + 1..];
        let Some(end) = remainder.find('}') else {
            break;
        };
        let name = &remainder[..end];
        if !name.is_empty()
            && name
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '_')
        {
            found.insert(name.to_owned());
        }
        remainder = &remainder[end + 1..];
    }
    found
}

fn has_script(text: &str, ranges: &[(u32, u32)]) -> bool {
    text.chars().any(|character| {
        let codepoint = character as u32;
        ranges
            .iter()
            .any(|&(start, end)| (start..=end).contains(&codepoint))
    })
}

const HAN: &[(u32, u32)] = &[(0x3400, 0x4DBF), (0x4E00, 0x9FFF), (0xF900, 0xFAFF)];
const KANA: &[(u32, u32)] = &[(0x3040, 0x30FF), (0x31F0, 0x31FF)];
// Characters with a distinct simplified form. Ambiguous forms shared by both
// scripts (for example 后, 发 and 只) are intentionally excluded.
const TRADITIONAL_ONLY_HAN: &str = "這們為與來開關選擇變歷錄據檔復舊會時間說讀寫認設體儲將應該顯資視圍於從進階級權獲現載擊總態轉換數專頁圖標問題還無並後隻製";

fn traditional_han(text: &str) -> Vec<char> {
    let mut found = text
        .chars()
        .filter(|character| TRADITIONAL_ONLY_HAN.contains(*character))
        .collect::<Vec<_>>();
    found.sort_unstable();
    found.dedup();
    found
}

#[test]
fn locale_keys_and_placeholders_match_across_languages() {
    let locales = load_locales();
    assert_eq!(
        locales.keys().map(String::as_str).collect::<Vec<_>>(),
        ["en-US", "ja-JP", "zh-CN"]
    );
    let reference = locales.get("en-US").expect("English locale should exist");
    for (code, entries) in &locales {
        assert_eq!(
            entries.keys().collect::<Vec<_>>(),
            reference.keys().collect::<Vec<_>>(),
            "{code} must define the exact same keys as en-US"
        );
        for (key, english) in reference {
            let translated = entries
                .get(key)
                .unwrap_or_else(|| panic!("{code} is missing {key}"));
            assert_eq!(
                placeholders(translated),
                placeholders(english),
                "{code}.{key} must preserve translation placeholders"
            );
            assert!(!translated.is_empty(), "{code}.{key} must not be empty");
            assert!(
                !translated.contains(['\0', '\u{FFFD}']),
                "{code}.{key} contains invalid replacement characters"
            );
        }
    }
}

#[test]
fn locale_copy_uses_the_typographic_ellipsis() {
    for (code, entries) in load_locales() {
        let offenders = entries
            .iter()
            .filter_map(|(key, text)| text.contains("...").then_some(key))
            .collect::<Vec<_>>();
        assert!(
            offenders.is_empty(),
            "{code} uses three periods instead of one ellipsis: {offenders:?}"
        );
    }
}

#[test]
fn locale_scripts_do_not_leak_into_the_wrong_interface_language() {
    let locales = load_locales();
    for (code, entries) in &locales {
        let text = entries.values().cloned().collect::<Vec<_>>().join(" ");
        match code.as_str() {
            "en-US" => {
                assert!(!has_script(&text, HAN), "English UI text contains Han");
                assert!(!has_script(&text, KANA), "English UI text contains Kana");
            }
            "zh-CN" => {
                assert!(has_script(&text, HAN), "Simplified Chinese UI has no Han");
                assert!(
                    !has_script(&text, KANA),
                    "Simplified Chinese UI contains Kana"
                );
            }
            "ja-JP" => {
                assert!(has_script(&text, HAN), "Japanese UI has no Han");
                assert!(has_script(&text, KANA), "Japanese UI has no Kana");
            }
            unexpected => panic!("unexpected shipped locale {unexpected}"),
        }
    }
}

#[test]
fn simplified_chinese_does_not_ship_traditional_only_han() {
    let locales = load_locales();
    let simplified = locales
        .get("zh-CN")
        .expect("Simplified Chinese locale should exist");
    let leaked = simplified
        .iter()
        .filter_map(|(key, text)| {
            let characters = traditional_han(text);
            (!characters.is_empty()).then(|| format!("{key}: {characters:?}"))
        })
        .collect::<Vec<_>>();
    assert!(
        leaked.is_empty(),
        "zh-CN contains Traditional-only characters: {leaked:?}"
    );
}

#[test]
fn traditional_han_detector_rejects_known_leaks_without_ambiguous_false_positives() {
    assert_eq!(traditional_han("繁體中文檔案設定"), vec!['檔', '設', '體']);
    assert!(
        traditional_han("中文界面，皇后执行内容项目代码").is_empty(),
        "ambiguous characters must remain valid in Simplified Chinese"
    );
}

#[test]
fn every_source_referenced_locale_key_ships_in_every_language() {
    let locales = load_locales();
    let reference = locales.get("en-US").expect("English locale should exist");
    let prefixes = reference
        .keys()
        .filter_map(|key| key.split('.').next())
        .collect::<BTreeSet<_>>();
    let mut referenced = referenced_locale_keys(&rust_sources(), &prefixes);
    // These are stable pending field ids, not locale keys. The textual scanner
    // must not reinterpret them as missing nested locale keys.
    for key in [
        "settings.difficulty",
        "settings.mode",
        "settings.playthrough",
    ] {
        assert!(
            !key.contains(' '),
            "field id {key} must be a stable literal"
        );
        referenced.remove(key);
    }
    assert!(
        !referenced.is_empty(),
        "no source locale keys were discovered"
    );
    let missing = referenced
        .into_iter()
        .filter(|key| !reference.contains_key(key))
        .collect::<Vec<_>>();
    assert!(
        missing.is_empty(),
        "UI source references missing locale keys: {missing:?}"
    );

    for category in [
        "met",
        "recruited",
        "support",
        "achievement",
        "feature",
        "class",
        "general",
    ] {
        let key = format!("flags.categories.{category}");
        assert!(
            reference.contains_key(&key),
            "missing dynamic locale key {key}"
        );
        for (code, entries) in &locales {
            assert!(
                entries.contains_key(&key),
                "{code} is missing dynamic locale key {key}"
            );
        }
    }
}

#[test]
fn pending_and_history_review_keys_are_registered_in_every_language() {
    const KEYS: &[&str] = &[
        "pending.discard_stale",
        "pending.discard_unavailable",
        "pending.draft_owner_unknown",
        "pending.whole_file_badge",
        "pending.whole_file_fallback",
        "history.compare_historical_notice",
        "history.export_no_baseline_change",
    ];

    for (code, entries) in load_locales() {
        for key in KEYS {
            assert!(
                entries
                    .get(*key)
                    .is_some_and(|value| !value.trim().is_empty()),
                "{code} is missing a nonempty {key}"
            );
        }
    }
}

#[test]
fn convoy_reason_keys_are_registered_and_localized_in_every_language() {
    const KEYS: &[&str] = &[
        "convoy.capability.unknown_profile",
        "convoy.capability.unknown_format",
        "convoy.capability.unsupported_build",
        "convoy.capability.missing_metadata",
        "convoy.capability.unknown_scope",
        "convoy.capability.read_only_scope",
        "convoy.capability.no_topology",
        "convoy.capability.no_codec",
        "convoy.capability.version_mismatch",
        "convoy.capability.unknown_catalog_fingerprint",
        "convoy.capability.uninitialized",
        "convoy.capability.anomalous",
        "convoy.capability.layout_unknown",
        "convoy.capability.missing_block",
        "convoy.capability.missing_record",
        "convoy.capability.protected_file",
        "convoy.capability.readable",
        "convoy.capability.verified",
        "convoy.capability.other",
        "convoy.stackability.regular",
        "convoy.stackability.stack",
        "convoy.stackability.unknown",
        "convoy.stackability.unknown.missing_catalog_rule",
        "convoy.stackability.unknown.unknown_profile",
        "convoy.stackability.unknown.incomplete_profile",
        "convoy.stackability.unknown.unknown_codec_version",
        "convoy.stackability.unknown.unknown_save_version",
        "convoy.stackability.unknown.unknown_catalog_fingerprint",
        "convoy.scope.missing",
        "convoy.scope.one_transporter",
        "convoy.rule.quantity_anomaly",
    ];
    let locales = load_locales();
    let english = locales.get("en-US").expect("English locale should exist");
    for key in KEYS {
        let en = english
            .get(*key)
            .unwrap_or_else(|| panic!("en-US is missing {key}"));
        assert!(!en.trim().is_empty(), "en-US.{key} must not be empty");
        for code in ["zh-CN", "ja-JP"] {
            let translated = locales
                .get(code)
                .and_then(|entries| entries.get(*key))
                .unwrap_or_else(|| panic!("{code} is missing {key}"));
            assert!(
                !translated.trim().is_empty(),
                "{code}.{key} must not be empty"
            );
            assert_ne!(
                translated, en,
                "{code}.{key} must not fall back to English copy"
            );
            assert!(
                !translated.contains("convoy."),
                "{code}.{key} must not expose a raw locale key"
            );
        }
    }
}

#[test]
fn retired_application_actions_do_not_return_to_the_ui() {
    const RETIRED: &[&str] = &[
        "action.undo",
        "action.redo",
        "action.open",
        "action.save_as",
        "units.clone_unit",
        "units.units_cloned",
        "convoy.quantity_updated",
        "convoy.all_quantities_max",
        "convoy.batch_actions",
        "convoy.auto_repair",
        "convoy.max_all_qty",
        "convoy.repair_btn",
        "convoy.clear_btn",
        "convoy.repair",
        "action.repair",
        "action.max_all",
    ];

    for (code, entries) in load_locales() {
        for key in RETIRED {
            assert!(
                !entries.contains_key(*key),
                "{code} still ships retired application action {key}"
            );
        }
    }

    for source in rust_sources() {
        let text = fs::read_to_string(&source).expect("UI source should be readable");
        for key in RETIRED {
            assert!(
                !text.contains(&format!("\"{key}\"")),
                "{} still references retired application action {key}",
                source.display()
            );
        }
    }
}

#[test]
fn settings_metadata_and_canonical_repository_url_are_shipped() {
    assert_eq!(
        GITHUB_REPO_URL,
        "https://github.com/onenewcode/fefw-save-editor"
    );
    for (code, entries) in load_locales() {
        assert!(
            entries
                .get("settings.github")
                .is_some_and(|value| !value.trim().is_empty()),
            "{code} must ship the visible repository action"
        );
        for key in [
            "settings.about",
            "settings.about_desc",
            "settings.about_details",
            "settings.preferences",
        ] {
            assert!(
                !entries.contains_key(key),
                "{code} still ships retired settings copy at {key}"
            );
        }
    }
}

#[test]
fn language_switch_rejects_a_missing_catalog_without_changing_state() {
    use fefw_ui::state::AppState;

    // Point the catalog locator at an empty directory so every catalog load fails, while the
    // UI bundles stay available.
    let empty = tempfile::tempdir().expect("catalog directory");
    let previous = std::env::var_os("FEFW_DATA_DIR");
    // SAFETY: this binary's only environment writer, and no other test in it resolves a catalog
    // while the variable is set.
    unsafe {
        std::env::set_var("FEFW_DATA_DIR", empty.path());
    }

    let mut state = AppState::new();
    let before_language = state.current_language.clone();
    let before_ui = state.i18n.current_locale();
    let before_catalog = state
        .catalog
        .read()
        .map(|catalog| catalog.active_language().to_string())
        .unwrap_or_default();

    let switched = state.set_app_language("ja-JP");

    match previous {
        Some(value) => unsafe { std::env::set_var("FEFW_DATA_DIR", value) },
        None => unsafe { std::env::remove_var("FEFW_DATA_DIR") },
    }

    assert!(
        !switched,
        "a language whose catalog cannot load must not report success"
    );
    assert_eq!(
        state.current_language, before_language,
        "preference unchanged"
    );
    assert_eq!(
        state.i18n.current_locale(),
        before_ui,
        "UI locale unchanged"
    );
    assert_eq!(
        state
            .catalog
            .read()
            .map(|catalog| catalog.active_language().to_string())
            .unwrap_or_default(),
        before_catalog,
        "catalog unchanged"
    );
    assert!(
        state
            .status_message
            .as_ref()
            .is_some_and(|(_, is_error)| *is_error),
        "the failure must be reported as an error"
    );
}
