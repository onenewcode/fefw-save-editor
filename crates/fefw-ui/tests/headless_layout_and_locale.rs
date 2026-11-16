//! Layout bounds, minimum-window, and rendered locale contracts.

mod support;

use support::{IsolatedApp, WorkspaceMode, start_headless, start_headless_at};

fn visible_text_nodes_outside_horizontally(
    headless: &nsh_testing::Headless,
    width: f32,
    height: f32,
) -> Vec<String> {
    let mut overflow = Vec::new();
    for node in headless.screen().layout_nodes() {
        let Some(layout_text) = node.text.as_ref() else {
            continue;
        };
        let text = layout_text.text.visible_text();
        let text = text.trim();
        let visible_band = node.bounds.origin.y.0 < height
            && node.bounds.origin.y.0 + node.bounds.size.height.0 > 0.0;
        if node.hidden || text.is_empty() || !visible_band {
            continue;
        }
        let bounds = layout_text.content;
        let right = bounds.origin.x.0 + bounds.size.width.0;
        if bounds.origin.x.0 < -0.5 || right > width + 0.5 {
            overflow.push(format!(
                "{text:?} at ({:.1},{:.1}) size {:.1}x{:.1}",
                bounds.origin.x.0, bounds.origin.y.0, bounds.size.width.0, bounds.size.height.0,
            ));
        }
    }
    overflow
}

fn assert_visible_text_fits(headless: &nsh_testing::Headless, width: f32, height: f32) {
    let overflow = visible_text_nodes_outside_horizontally(headless, width, height);
    assert!(
        overflow.is_empty(),
        "{width}x{height} visible-row text exceeds the window horizontally: {overflow:#?}"
    );
}

#[test]
fn unit_workspace_keeps_controls_inside_supported_window_sizes() -> Result<(), String> {
    for (width, height) in [(1280.0, 840.0), (1000.0, 720.0), (800.0, 600.0)] {
        let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
        let mut headless = start_headless_at(width, height);
        headless.wait_for("Unit Studio")?;
        headless.wait_for("role:button[Add Character…]")?;
        headless.wait_for("Level")?;
        // The field states its own range next to the value, and the dense grids state theirs.
        headless.wait_for("1–99")?;
        headless.wait_for("0–999")?;
        headless.wait_for("text:/Range 0–50/")?;

        for selector in [
            "role:button[Add Character…]",
            "role:button[Delete Unit…]",
            "role:button[Save File]",
            "role:button[Files]",
            "role:button[Changes]",
            "role:button[History]",
            "role:button[Recovery]",
            "role:button[Settings]",
        ] {
            assert!(
                headless.screen().matches(selector)?,
                "{selector} is unavailable at {width}x{height}"
            );
        }
        assert_visible_text_fits(&headless, width, height);

        // The new-record dialog must also fit the minimum supported window.
        headless.press("role:button[Add Character…]")?;
        headless.wait_for("role:dialog[Add Character]")?;
        headless.wait_for("role:dialog[Add Character] >> role:button[Add Character]")?;
        headless.wait_for("role:dialog[Add Character] >> role:button[Cancel]")?;
        assert_visible_text_fits(&headless, width, height);
        headless.press("role:dialog[Add Character] >> role:button[Cancel]")?;
        headless.wait_for("Character Roster")?;

        headless.press("role:button[History]")?;
        headless.wait_for("Version History Catalog")?;
        assert_visible_text_fits(&headless, width, height);
        headless.press("role:button[Settings]")?;
        headless.wait_for("role:dialog[Settings]")?;
        assert_visible_text_fits(&headless, width, height);
    }
    Ok(())
}

struct LocaleCase {
    locale: &'static str,
    unit_title: &'static str,
    roster: &'static str,
    convoy_nav: &'static str,
    convoy_title: &'static str,
    economy_nav: &'static str,
    economy_title: &'static str,
    supports_nav: &'static str,
    supports_title: &'static str,
    flags_nav: &'static str,
    flags_title: &'static str,
    files_nav: &'static str,
    files_title: &'static str,
    changes_nav: &'static str,
    changes_title: &'static str,
    history_nav: &'static str,
    history_title: &'static str,
    recovery_nav: &'static str,
    recovery_title: &'static str,
    settings_nav: &'static str,
    settings_title: &'static str,
    about: &'static str,
    github: &'static str,
    expect_han: bool,
    expect_kana: bool,
}

const LOCALE_CASES: &[LocaleCase] = &[
    LocaleCase {
        locale: "en-US",
        unit_title: "Characters & Unit Studio",
        roster: "Character Roster",
        convoy_nav: "Convoy Storage",
        convoy_title: "Storage Warehouse Operations",
        economy_nav: "Treasury & Rules",
        economy_title: "Treasury & Game Currencies",
        supports_nav: "Support Matrix",
        supports_title: "Social Relationship Matrix",
        flags_nav: "Flag Registry",
        flags_title: "Game Flag Registry",
        files_nav: "Files",
        files_title: "Workspace Files Registry",
        changes_nav: "Changes",
        changes_title: "Pending Changes",
        history_nav: "History",
        history_title: "Version History Catalog",
        recovery_nav: "Recovery",
        recovery_title: "Crash Recovery",
        settings_nav: "Settings",
        settings_title: "Settings",
        about: "About FEFW Studio",
        github: "GitHub Repository",
        expect_han: false,
        expect_kana: false,
    },
    LocaleCase {
        locale: "zh-CN",
        unit_title: "角色与属性工坊",
        roster: "角色阵容",
        convoy_nav: "运输队仓库",
        convoy_title: "仓库操作与统计",
        economy_nav: "财政与战役规则",
        economy_title: "财政国库与游戏代币",
        supports_nav: "羁绊支援矩阵",
        supports_title: "羁绊关系矩阵操作",
        flags_nav: "全局 Flag 检索器",
        flags_title: "全局 Flag 检索器",
        files_nav: "文件",
        files_title: "工作区文件清单",
        changes_nav: "待保存变更",
        changes_title: "待保存变更",
        history_nav: "版本历史",
        history_title: "版本历史目录",
        recovery_nav: "恢复",
        recovery_title: "崩溃恢复",
        settings_nav: "设置",
        settings_title: "偏好设置",
        about: "关于 FEFW 存档工坊",
        github: "GitHub 代码仓库",
        expect_han: true,
        expect_kana: false,
    },
    LocaleCase {
        locale: "ja-JP",
        unit_title: "ユニットと能力値工房",
        roster: "ユニット一覧",
        convoy_nav: "輸送隊倉庫",
        convoy_title: "輸送隊倉庫の操作と統計",
        economy_nav: "財政と難易度設定",
        economy_title: "財政・ゲーム内通貨",
        supports_nav: "支援会話マトリクス",
        supports_title: "支援関係マトリクス操作",
        flags_nav: "フラグ登録簿",
        flags_title: "フラグ登録簿",
        files_nav: "ファイル",
        files_title: "ワークスペースファイル一覧",
        changes_nav: "未保存の変更",
        changes_title: "未保存の変更",
        history_nav: "バージョン履歴",
        history_title: "バージョン履歴",
        recovery_nav: "復元",
        recovery_title: "クラッシュ復元",
        settings_nav: "設定",
        settings_title: "環境設定",
        about: "FEFW スタジオについて",
        github: "GitHub リポジトリ",
        expect_han: true,
        expect_kana: true,
    },
];

fn assert_locale_scripts(
    headless: &nsh_testing::Headless,
    locale: &str,
    expect_han: bool,
    expect_kana: bool,
) {
    let text = headless.screen().texts().join(" ");
    assert_eq!(
        text.chars().any(is_han),
        expect_han,
        "{locale} Han-script visibility differs from its locale: {text}"
    );
    assert_eq!(
        text.chars().any(is_kana),
        expect_kana,
        "{locale} Kana visibility differs from its locale: {text}"
    );
    if locale == "zh-CN" {
        let traditional = text
            .chars()
            .filter(|character| "這們為與來開關選擇變歷錄據檔復舊會時間說讀寫認設體儲將應該顯資視圍於從進階級權獲現載擊總態轉換數專頁圖標問題還無並後隻製".contains(*character))
            .collect::<String>();
        assert!(
            traditional.is_empty(),
            "zh-CN screen leaked Traditional-only Han: {traditional}"
        );
    }
}

fn press_named(
    headless: &mut nsh_testing::Headless,
    label: &str,
    width: f32,
    height: f32,
) -> Result<(), String> {
    headless.press(&format!("role:button[{label}] >> nth=0"))?;
    assert_visible_text_fits(headless, width, height);
    Ok(())
}

#[test]
fn rendered_locale_text_matches_the_selected_language_across_all_views() -> Result<(), String> {
    for case in LOCALE_CASES {
        let _app = IsolatedApp::new(case.locale, "dark", WorkspaceMode::AutoLoad);
        let mut headless = start_headless_at(1000.0, 720.0);
        headless.wait_for(case.unit_title)?;
        headless.wait_for(case.roster)?;
        assert_locale_scripts(&headless, case.locale, case.expect_han, case.expect_kana);

        for (nav, title) in [
            (case.convoy_nav, case.convoy_title),
            (case.economy_nav, case.economy_title),
            (case.supports_nav, case.supports_title),
            (case.flags_nav, case.flags_title),
            (case.files_nav, case.files_title),
            (case.changes_nav, case.changes_title),
            (case.history_nav, case.history_title),
            (case.recovery_nav, case.recovery_title),
        ] {
            press_named(&mut headless, nav, 1000.0, 720.0)?;
            headless.wait_for(title)?;
            assert_visible_text_fits(&headless, 1000.0, 720.0);
            assert_locale_scripts(&headless, case.locale, case.expect_han, case.expect_kana);
        }

        press_named(&mut headless, case.settings_nav, 1000.0, 720.0)?;
        headless.wait_for(case.settings_title)?;
        headless.wait_for(case.about)?;
        headless.wait_for(case.github)?;
        assert_locale_scripts(&headless, case.locale, case.expect_han, case.expect_kana);
    }
    Ok(())
}

#[test]
fn light_dark_and_system_modes_resolve_the_shipped_semantic_colors() -> Result<(), String> {
    for (mode, expected) in [
        (
            "light",
            nsh_core::Color::from(fefw_ui::theme::colors::TEXT_HEADING.light),
        ),
        (
            "dark",
            nsh_core::Color::from(fefw_ui::theme::colors::TEXT_HEADING.dark),
        ),
    ] {
        let _app = IsolatedApp::new("en-US", mode, WorkspaceMode::AutoLoad);
        let mut headless = start_headless();
        headless.wait_for("Unit Studio")?;
        headless.press("role:button[History]")?;
        headless.wait_for("Version History Catalog")?;
        let actual = headless
            .screen()
            .span_style("text:Version History Catalog")?
            .color;
        assert_eq!(
            actual, expected,
            "{mode} heading does not use its semantic token"
        );
    }

    let _app = IsolatedApp::new("en-US", "system", WorkspaceMode::AutoLoad);
    let mut headless = start_headless();
    headless.wait_for("Unit Studio")?;
    headless.press("role:button[History]")?;
    headless.wait_for("Version History Catalog")?;
    headless.press("role:button[Settings]")?;
    headless.wait_for("role:dialog[Settings]")?;
    assert!(
        headless
            .screen()
            .selected("role:dialog[Settings] >> role:radio[System]")?
    );
    for (mode, expected) in [
        (
            "Light",
            nsh_core::Color::from(fefw_ui::theme::colors::TEXT_HEADING.light),
        ),
        (
            "Dark",
            nsh_core::Color::from(fefw_ui::theme::colors::TEXT_HEADING.dark),
        ),
    ] {
        headless.press(&format!("role:dialog[Settings] >> role:radio[{mode}]"))?;
        headless.wait_for(&format!("role:radio[{mode}]"))?;
        let actual = headless
            .screen()
            .span_style("text:Version History Catalog")?
            .color;
        assert_eq!(
            actual, expected,
            "switching to {mode} did not repaint semantic text"
        );
    }
    Ok(())
}

fn is_han(character: char) -> bool {
    matches!(
        character as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
    )
}

fn is_kana(character: char) -> bool {
    matches!(
        character as u32,
        0x3040..=0x309F | 0x30A0..=0x30FF | 0x31F0..=0x31FF
    )
}

/// The unit inspector must show every area at the desktop baseline without page scrolling.
///
/// The redesign specification (03 §3.1, §3.3) requires the roster to serve locating while the
/// detail serves editing, with the detail's areas all reachable in one screen. A single long
/// column that hides carried items and skill lists below the fold fails that requirement.
#[test]
fn unit_inspector_shows_every_area_without_page_scrolling() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless_at(1280.0, 840.0);
    headless.wait_for("Unit Studio")?;

    // Every area heading is on screen at once: identity, stats, masteries, arts, items.
    for heading in [
        "9 Gained Combat Attributes",
        "Skill & Weapon Proficiencies",
        "Combat arts & skills",
        "Carried Equipment & Items",
    ] {
        assert!(
            headless.screen().shows(heading),
            "the unit inspector hides the {heading:?} area at 1280x840"
        );
    }

    let overflow = lowest_visible_text_bottom(&headless) - 840.0;
    assert!(
        overflow <= 0.0,
        "the unit inspector runs {overflow:.1}pt past the 1280x840 viewport, so content is cut off"
    );
    Ok(())
}

/// The unit inspector must expose combat arts and passive skills, which the record carries.
#[test]
fn unit_inspector_shows_combat_arts_and_skill_lists() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless_at(1280.0, 840.0);
    headless.wait_for("Unit Studio")?;
    headless.wait_for("Combat arts & skills")?;
    let text = headless.screen().texts().join("\n");
    assert!(
        text.contains("Equipped arts") && text.contains("Equipped skills"),
        "the arts & skills area does not group the record's skill lists: {text}"
    );
    assert!(
        text.contains("Combat arts & skills"),
        "the arts & skills area has no heading: {text}"
    );
    Ok(())
}

/// The largest bottom edge among visible text nodes, in the window's points.
fn lowest_visible_text_bottom(headless: &nsh_testing::Headless) -> f32 {
    headless
        .screen()
        .layout_nodes()
        .into_iter()
        .filter(|node| !node.hidden)
        .filter_map(|node| node.text.map(|text| (text, node.bounds)))
        .filter(|(text, _)| !text.text.visible_text().trim().is_empty())
        .map(|(_, bounds)| bounds.origin.y.0 + bounds.size.height.0)
        .fold(0.0f32, f32::max)
}
