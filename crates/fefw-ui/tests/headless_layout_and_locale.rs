//! Layout bounds, minimum-window, and rendered locale contracts.

mod support;

use std::time::Duration;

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

/// The visible text node labelled `label`, if any.
fn text_node<'a>(
    nodes: &'a [nsh_testing::LayoutNode],
    label: &str,
) -> Option<&'a nsh_testing::LayoutNode> {
    nodes.iter().find(|node| {
        node.text
            .as_ref()
            .is_some_and(|text| text.text.visible_text().trim() == label)
    })
}

/// Ancestors of `id`, nearest first.
fn ancestors(nodes: &[nsh_testing::LayoutNode], id: nsh_core::NodeId) -> Vec<nsh_core::NodeId> {
    let parent_of = |id| {
        nodes
            .iter()
            .find(|node| node.id == id)
            .map(|node| node.parent)
    };
    let mut chain = Vec::new();
    let mut current = id;
    while let Some(parent) = parent_of(current) {
        chain.push(parent);
        if parent == nsh_core::ROOT_ID {
            break;
        }
        current = parent;
    }
    chain
}

/// All descendants of `root`, including text views.
fn descendants(
    nodes: &[nsh_testing::LayoutNode],
    root: nsh_core::NodeId,
) -> Vec<nsh_testing::LayoutNode> {
    let mut found = Vec::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        for node in nodes.iter().filter(|node| node.parent == id) {
            found.push(node.clone());
            stack.push(node.id);
        }
    }
    found
}

/// The smallest view holding every text in `labels`: a dialog panel.
fn text_common_ancestor(
    nodes: &[nsh_testing::LayoutNode],
    labels: &[&str],
) -> Option<(nsh_testing::LayoutNode, Vec<nsh_core::NodeId>)> {
    let ids: Vec<_> = labels
        .iter()
        .map(|label| text_node(nodes, label).map(|node| node.id))
        .collect::<Option<_>>()?;
    let first = *ids.first()?;
    for ancestor in ancestors(nodes, first) {
        let inside = descendants(nodes, ancestor);
        if ids
            .iter()
            .all(|id| inside.iter().any(|node| node.id == *id))
        {
            let panel = nodes.iter().find(|node| node.id == ancestor)?.clone();
            let inside_ids = inside.iter().map(|node| node.id).collect();
            return Some((panel, inside_ids));
        }
    }
    None
}

/// Asserts every text inside `panel` stays within its bounds and no two texts overlap.
fn assert_panel_text_is_contained_and_disjoint(
    nodes: &[nsh_testing::LayoutNode],
    panel: &nsh_testing::LayoutNode,
    inside: &[nsh_core::NodeId],
    context: &str,
) {
    let panel_left = panel.bounds.origin.x.0;
    let panel_top = panel.bounds.origin.y.0;
    let panel_right = panel_left + panel.bounds.size.width.0;
    let panel_bottom = panel_top + panel.bounds.size.height.0;
    let mut texts = Vec::new();
    for node in nodes {
        if !inside.contains(&node.id) || node.hidden {
            continue;
        }
        let Some(layout_text) = node.text.as_ref() else {
            continue;
        };
        let label = layout_text.text.visible_text().trim().to_owned();
        if label.is_empty() {
            continue;
        }
        let content = layout_text.content;
        let right = content.origin.x.0 + content.size.width.0;
        let bottom = content.origin.y.0 + content.size.height.0;
        assert!(
            content.origin.x.0 >= panel_left - 0.5
                && right <= panel_right + 0.5
                && content.origin.y.0 >= panel_top - 0.5
                && bottom <= panel_bottom + 0.5,
            "{context}: {label:?} escapes its panel {panel_bounds:?}: {content:?}",
            panel_bounds = panel.bounds,
        );
        texts.push((label, content));
    }
    for (index, (first_label, first)) in texts.iter().enumerate() {
        for (second_label, second) in &texts[index + 1..] {
            let overlap_x = (first.origin.x.0 + first.size.width.0)
                .min(second.origin.x.0 + second.size.width.0)
                - first.origin.x.0.max(second.origin.x.0);
            let overlap_y = (first.origin.y.0 + first.size.height.0)
                .min(second.origin.y.0 + second.size.height.0)
                - first.origin.y.0.max(second.origin.y.0);
            assert!(
                overlap_x <= 0.5 || overlap_y <= 0.5,
                "{context}: {first_label:?} and {second_label:?} overlap: {first:?} / {second:?}"
            );
        }
    }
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
        headless.wait_for("Character Roster")?;
        for tab in [
            "Overview & Growth",
            "Masteries",
            "Combat Arts",
            "Passive Skills",
            "Carried Items",
            "Advanced",
        ] {
            assert!(
                headless.screen().matches(&format!("role:tab[{tab}]"))?,
                "{tab} section tab is unavailable at {width}x{height}"
            );
        }
        headless.wait_for("id:roster-add >> role:button")?;
        headless.wait_for("Level")?;
        // The overview states its own range next to the value.
        headless.wait_for("1–99")?;
        headless.press("role:tab[Overview & Growth]")?;
        headless
            .wait_for("text:/Read-back evidence is required for 9 Gained Combat Attributes/")?;
        headless.wait_for("text:/Range 0–50/")?;
        headless.press("role:tab[Masteries]")?;
        headless.wait_for("Skill & Weapon Proficiencies")?;
        headless.press("role:tab[Overview & Growth]")?;
        headless.wait_for("Level")?;

        for selector in [
            "id:roster-add >> role:button",
            "id:roster-delete >> role:button",
            "role:button[Save All]",
            "role:button[Changes]",
            "role:combobox[More]",
            "role:combobox[Choose save slot]",
        ] {
            assert!(
                headless.screen().matches(selector)?,
                "{selector} is unavailable at {width}x{height}"
            );
        }
        assert_visible_text_fits(&headless, width, height);

        // The new-record dialog must also fit the minimum supported window.
        headless.press("id:roster-add >> role:button")?;
        headless.wait_for("role:dialog[Add Character]")?;
        headless.wait_for("role:dialog[Add Character] >> role:button[Add Character]")?;
        headless.wait_for("role:dialog[Add Character] >> role:button[Cancel]")?;
        assert_visible_text_fits(&headless, width, height);
        headless.press("role:dialog[Add Character] >> role:button[Cancel]")?;
        headless.wait_for("Character Roster")?;

        // The support order control shares the rank-filter row; its pills must stay above the
        // table, inside the window, non-overlapping and pressable at every width.
        headless.press("role:button[Supports]")?;
        headless.wait_for("Partner")?;
        assert_visible_text_fits(&headless, width, height);
        {
            let nodes = headless.screen().layout_nodes();
            let header_y = nodes
                .iter()
                .find(|node| {
                    node.text.as_ref().is_some_and(|text| {
                        let visible = text.text.visible_text();
                        let value = visible.trim();
                        value == "Derived Rank" || value == "Rank"
                    })
                })
                .map(|node| node.bounds.origin.y.0)
                .ok_or_else(|| format!("no support table header at {width}x{height}"))?;
            let pill = |label: &str| -> Result<(f32, f32, f32, f32), String> {
                nodes
                    .iter()
                    .filter(|node| node.text.is_some() && node.bounds.origin.y.0 < header_y)
                    .find(|node| {
                        node.text
                            .as_ref()
                            .is_some_and(|text| text.text.visible_text().trim() == label)
                    })
                    .map(|node| {
                        let b = node.bounds;
                        (
                            b.origin.x.0,
                            b.origin.y.0,
                            b.origin.x.0 + b.size.width.0,
                            b.origin.y.0 + b.size.height.0,
                        )
                    })
                    .ok_or_else(|| format!("no {label} support order pill at {width}x{height}"))
            };
            let default_pill = pill("Default")?;
            let points_pill = pill("Points")?;
            for (label, bounds) in [("Default", default_pill), ("Points", points_pill)] {
                assert!(
                    bounds.3 < header_y,
                    "the {label} support order pill must stay above the table header at \
                     {width}x{height}"
                );
                assert!(
                    bounds.2 <= width,
                    "the {label} support order pill must stay inside the window at {width}x{height}"
                );
            }
            assert!(
                default_pill.2 <= points_pill.0 + 0.5,
                "the support order pills must not overlap at {width}x{height}: \
                 Default {default_pill:?}, Points {points_pill:?}"
            );
        }
        {
            // Every rendered support row must keep its cells inside the row, and each row's "pts"
            // suffix must sit on its points input's line: a points column narrower than the input
            // wraps the suffix onto a second line, which a window-edge check cannot see. Cells are
            // taken from the row container's descendants so the status bar or the next row can
            // never leak into the comparison.
            let nodes = headless.screen().layout_nodes();
            let titles: Vec<nsh_testing::LayoutNode> = nodes
                .iter()
                .filter(|node| {
                    node.text
                        .as_ref()
                        .is_some_and(|text| text.text.visible_text().trim().starts_with('#'))
                })
                .cloned()
                .collect();
            assert!(!titles.is_empty(), "no support row at {width}x{height}");
            for title in &titles {
                // The row is the smallest ancestor that spans the table but stays one row tall.
                let row = ancestors(&nodes, title.id)
                    .into_iter()
                    .filter_map(|id| nodes.iter().find(|node| node.id == id))
                    .find(|node| {
                        node.bounds.size.width.0 > 500.0 && node.bounds.size.height.0 <= 64.0
                    })
                    .ok_or_else(|| format!("no row container at {width}x{height}"))?;
                let cells: Vec<(f32, f32, f32, String)> = descendants(&nodes, row.id)
                    .into_iter()
                    .filter(|node| node.kind == nsh_core::ViewKind::Input || node.text.is_some())
                    .map(|node| {
                        let b = node.bounds;
                        let label = node
                            .text
                            .as_ref()
                            .map(|text| text.text.visible_text().trim().to_string())
                            .unwrap_or_else(|| "input".to_string());
                        (
                            b.origin.y.0,
                            b.origin.x.0,
                            b.origin.x.0 + b.size.width.0,
                            label,
                        )
                    })
                    .collect();
                // Containment, not text-box adjacency: a text node's box can span its whole cell,
                // so neighbouring boxes touch legitimately; what must hold is that no cell's
                // content leaves the row.
                for cell in &cells {
                    assert!(
                        cell.1 >= row.bounds.origin.x.0 - 0.5
                            && cell.2 <= row.bounds.origin.x.0 + row.bounds.size.width.0 + 0.5,
                        "support row cell leaves the row at {width}x{height}: {:?} in {:?}",
                        cell,
                        row.bounds
                    );
                }
                let input_y = cells
                    .iter()
                    .find(|cell| cell.3 == "input")
                    .map(|cell| cell.0)
                    .ok_or_else(|| {
                        format!("no points input in a support row at {width}x{height}")
                    })?;
                let suffix_y = cells
                    .iter()
                    .find(|cell| cell.3 == "pts")
                    .map(|cell| cell.0)
                    .ok_or_else(|| format!("no points suffix at {width}x{height}"))?;
                assert!(
                    (suffix_y - input_y).abs() <= 14.0,
                    "the points suffix must sit on the input's line at {width}x{height}: \
                     input {input_y}, suffix {suffix_y}"
                );
            }
        }
        headless.press("role:radio[Points]").map_err(|error| {
            format!("pressing support Points order at {width}x{height}: {error}")
        })?;
        support::wait_selected(
            &mut headless,
            "role:radio[Points]",
            &format!("the support Points order pill must be pressable at {width}x{height}"),
        )?;
        headless.press("role:radio[Default]")?;

        // The flag order control lives on the search row (its own row below 1100pt); its pills
        // must stay above the table and pressable at every width.
        headless.press("role:button[Flags]")?;
        headless.wait_for("Flag Hash")?;
        assert_visible_text_fits(&headless, width, height);
        {
            let nodes = headless.screen().layout_nodes();
            let header_y = nodes
                .iter()
                .find(|node| {
                    node.text
                        .as_ref()
                        .is_some_and(|text| text.text.visible_text().trim() == "Flag Hash")
                })
                .map(|node| node.bounds.origin.y.0)
                .ok_or_else(|| format!("no flag table header at {width}x{height}"))?;
            let pill = |label: &str| -> Result<(f32, f32, f32, f32), String> {
                nodes
                    .iter()
                    .filter(|node| node.text.is_some() && node.bounds.origin.y.0 < header_y)
                    .find(|node| {
                        node.text
                            .as_ref()
                            .is_some_and(|text| text.text.visible_text().trim() == label)
                    })
                    .map(|node| {
                        let b = node.bounds;
                        (
                            b.origin.x.0,
                            b.origin.y.0,
                            b.origin.x.0 + b.size.width.0,
                            b.origin.y.0 + b.size.height.0,
                        )
                    })
                    .ok_or_else(|| format!("no {label} flag order pill at {width}x{height}"))
            };
            let hash_pill = pill("Hash")?;
            let value_pill = pill("Value")?;
            for (label, bounds) in [("Hash", hash_pill), ("Value", value_pill)] {
                assert!(
                    bounds.3 < header_y,
                    "the {label} flag order pill must stay above the table header at {width}x{height}"
                );
                assert!(
                    bounds.2 <= width,
                    "the {label} flag order pill must stay inside the window at {width}x{height}"
                );
            }
            assert!(
                hash_pill.2 <= value_pill.0 + 0.5,
                "the flag order pills must not overlap at {width}x{height}: Hash {hash_pill:?}, \
                 Value {value_pill:?}"
            );
            // The order pills share the category row on wide windows and take their own row
            // below it on narrow ones, so they never land inside the wrapped category pills.
            let category_y = nodes
                .iter()
                .filter(|node| node.text.is_some() && node.bounds.origin.y.0 < header_y)
                .find(|node| {
                    node.text
                        .as_ref()
                        .is_some_and(|text| text.text.visible_text().trim() == "All")
                })
                .map(|node| node.bounds.origin.y.0)
                .ok_or_else(|| format!("no flag category pill at {width}x{height}"))?;
            if width >= 1100.0 {
                assert!(
                    (hash_pill.1 - category_y).abs() < 0.5,
                    "wide windows must keep the order pills on the category row at \
                     {width}x{height}: category {category_y}, Hash {}",
                    hash_pill.1
                );
            } else {
                assert!(
                    hash_pill.1 > category_y,
                    "narrow windows must put the order pills on their own row below the \
                     categories at {width}x{height}: category {category_y}, Hash {}",
                    hash_pill.1
                );
            }
        }
        headless
            .press("role:radio[Value]")
            .map_err(|error| format!("pressing flag Value order at {width}x{height}: {error}"))?;
        support::wait_selected(
            &mut headless,
            "role:radio[Value]",
            &format!("the flag Value order pill must be pressable at {width}x{height}"),
        )?;
        headless.press("role:radio[Hash]")?;

        // The warehouse order control shares the category row; its pills must stay inside the
        // card, above the table header, side by side, and pressable at every width.
        headless.press("role:button[Convoy]")?;
        headless.wait_for("role:radio[Equipment & Items]")?;
        headless.wait_for("role:radio[Materials & Supplies]")?;
        assert_visible_text_fits(&headless, width, height);
        if width >= 1000.0 {
            headless.wait_until(
                &format!("the convoy pager at {width}x{height}"),
                Duration::from_secs(10),
                |screen| screen.matches("text:/Page 1 of 2/").unwrap_or(false),
            )?;
            let nodes = headless.screen().layout_nodes();
            let header_y = nodes
                .iter()
                .find(|node| {
                    node.text
                        .as_ref()
                        .is_some_and(|text| text.text.visible_text().trim() == "Item Name")
                })
                .map(|node| node.bounds.origin.y.0)
                .ok_or_else(|| format!("no convoy table header at {width}x{height}"))?;
            // Only nodes above the table header count: the header has its own "Slot" column
            // title, which would otherwise satisfy the lookup and make the assertion meaningless.
            let pill = |label: &str| -> Result<(f32, f32, f32, f32), String> {
                nodes
                    .iter()
                    .filter(|node| node.text.is_some() && node.bounds.origin.y.0 < header_y)
                    .find(|node| {
                        node.text
                            .as_ref()
                            .is_some_and(|text| text.text.visible_text().trim() == label)
                    })
                    .map(|node| {
                        let b = node.bounds;
                        (
                            b.origin.x.0,
                            b.origin.y.0,
                            b.origin.x.0 + b.size.width.0,
                            b.origin.y.0 + b.size.height.0,
                        )
                    })
                    .ok_or_else(|| format!("no {label} pill at {width}x{height}"))
            };
            let slot_pill = pill("Slot")?;
            let name_pill = pill("Name")?;
            for (label, bounds) in [("Slot", slot_pill), ("Name", name_pill)] {
                assert!(
                    bounds.3 < header_y,
                    "the {label} order pill must stay above the table header at {width}x{height}"
                );
                assert!(
                    bounds.2 <= width,
                    "the {label} order pill must stay inside the window at {width}x{height}"
                );
            }
            assert!(
                slot_pill.2 <= name_pill.0 + 0.5,
                "the order pills must not overlap at {width}x{height}: Slot {slot_pill:?}, Name {name_pill:?}"
            );
        }
        headless
            .press("role:radio[Name]")
            .map_err(|error| format!("pressing Name order at {width}x{height}: {error}"))?;
        support::wait_selected(
            &mut headless,
            "role:radio[Name]",
            &format!("the Name order pill must be pressable at {width}x{height}"),
        )?;
        headless.press("role:radio[Slot]")?;
        support::wait_selected(
            &mut headless,
            "role:radio[Slot]",
            &format!("the Slot order pill must be pressable at {width}x{height}"),
        )?;

        support::press_recovery_action(&mut headless, "History")?;
        headless.wait_for("Version History Catalog")?;
        assert_visible_text_fits(&headless, width, height);
        support::press_recovery_action(&mut headless, "Settings")?;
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
    settings_nav: &'static str,
    settings_title: &'static str,
    github: &'static str,
    expect_han: bool,
    expect_kana: bool,
}

const LOCALE_CASES: &[LocaleCase] = &[
    LocaleCase {
        locale: "en-US",
        unit_title: "Character Roster",
        roster: "Character Roster",
        convoy_nav: "Convoy",
        convoy_title: "Storage Warehouse Operations",
        economy_nav: "Resources",
        economy_title: "Treasury & Game Currencies",
        supports_nav: "Supports",
        supports_title: "Relationship Matrix Operations",
        flags_nav: "Flags",
        flags_title: "Flag Registry Explorer",
        files_nav: "Save info (read-only)",
        files_title: "File Details",
        changes_nav: "Changes",
        changes_title: "Pending Changes",
        history_nav: "History",
        history_title: "Version History Catalog",
        settings_nav: "Settings",
        settings_title: "Settings",
        github: "GitHub Repository",
        expect_han: false,
        expect_kana: false,
    },
    LocaleCase {
        locale: "zh-CN",
        unit_title: "角色阵容",
        roster: "角色阵容",
        convoy_nav: "仓库",
        convoy_title: "仓库操作与统计",
        economy_nav: "资源",
        economy_title: "财政国库与游戏代币",
        supports_nav: "支援",
        supports_title: "羁绊关系矩阵操作",
        flags_nav: "旗标",
        flags_title: "全局标记检索器",
        files_nav: "存档信息（只读）",
        files_title: "文件详情",
        changes_nav: "待保存变更",
        changes_title: "待保存变更",
        history_nav: "版本历史",
        history_title: "版本历史目录",
        settings_nav: "设置",
        settings_title: "偏好设置",
        github: "GitHub 代码仓库",
        expect_han: true,
        expect_kana: false,
    },
    LocaleCase {
        locale: "ja-JP",
        unit_title: "ユニット一覧",
        roster: "ユニット一覧",
        convoy_nav: "倉庫",
        convoy_title: "輸送隊倉庫の操作と統計",
        economy_nav: "資源",
        economy_title: "財政・ゲーム内通貨",
        supports_nav: "支援",
        supports_title: "支援関係マトリクス操作",
        flags_nav: "フラグ",
        flags_title: "フラグ登録簿",
        files_nav: "セーブ情報（読み取り専用）",
        files_title: "ファイル詳細",
        changes_nav: "未保存の変更",
        changes_title: "未保存の変更",
        history_nav: "バージョン履歴",
        history_title: "バージョン履歴",
        settings_nav: "設定",
        settings_title: "環境設定",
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
    // Language autonyms are always written in their own script, so an English screen shows
    // 简体中文 and 日本語 as options by design; they are not untranslated interface copy.
    let script_text = text.replace("简体中文", "").replace("日本語", "");
    assert_eq!(
        script_text.chars().any(is_han),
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
    headless.press(&format!("role:button[/{label}/] >> nth=0"))?;
    assert_visible_text_fits(headless, width, height);
    Ok(())
}

#[test]
fn roster_header_and_filter_row_stay_inside_the_roster_card() -> Result<(), String> {
    for (width, height) in [(1280.0, 840.0), (800.0, 600.0)] {
        let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
        let mut headless = start_headless_at(width, height);
        headless.wait_for("Character Roster")?;
        headless.wait_for("role:button[Select]")?;
        let nodes = headless.screen().layout_nodes();
        let panel = text_common_ancestor(&nodes, &["Character Roster", "Select"])
            .map(|(panel, _)| panel)
            .ok_or_else(|| format!("no roster card at {width}x{height}"))?;
        let left = panel.bounds.origin.x.0;
        let right = left + panel.bounds.size.width.0;
        for node in descendants(&nodes, panel.id) {
            if node.hidden || node.bounds.size.width.0 == 0.0 {
                continue;
            }
            let node_left = node.bounds.origin.x.0;
            let node_right = node_left + node.bounds.size.width.0;
            assert!(
                node_left >= left - 0.5 && node_right <= right + 0.5,
                "roster card content leaves the card at {width}x{height}: \
                 {node_left:.1}..{node_right:.1} outside {left:.1}..{right:.1}"
            );
        }
    }
    Ok(())
}

/// The roster lifecycle actions stay short and share one row: the visible labels are the
/// compact `Add` / `Delete` pair, stable test ids keep the selectors unambiguous, and the
/// compact search field matches the action height.
#[test]
fn roster_lifecycle_actions_share_one_short_row() -> Result<(), String> {
    for lang in ["en-US", "ja-JP", "zh-CN"] {
        let (add_short, del_short) = match lang {
            "en-US" => ("Add", "Delete"),
            "ja-JP" => ("追加", "削除"),
            "zh-CN" => ("新增", "删除"),
            _ => unreachable!(),
        };
        for (width, height) in [(1280.0, 840.0), (800.0, 600.0)] {
            let _app = IsolatedApp::new(lang, "dark", WorkspaceMode::AutoLoad);
            let mut headless = start_headless_at(width, height);
            headless.wait_for("#01")?;
            for selector in [
                "id:roster-add >> role:button",
                "id:roster-delete >> role:button",
            ] {
                assert!(
                    headless.screen().matches(selector)?,
                    "{lang} at {width}x{height}: missing action {selector}"
                );
            }
            let nodes = headless.screen().layout_nodes();
            let add = text_node(&nodes, add_short)
                .ok_or_else(|| format!("{lang} at {width}x{height}: no visible {add_short}"))?;
            let del = text_node(&nodes, del_short)
                .ok_or_else(|| format!("{lang} at {width}x{height}: no visible {del_short}"))?;
            assert!(
                (add.bounds.origin.y.0 - del.bounds.origin.y.0).abs() < 0.5
                    && (add.bounds.size.height.0 - del.bounds.size.height.0).abs() < 0.5,
                "{lang} at {width}x{height}: lifecycle actions are not on one row"
            );
            let icon = text_node(&nodes, "⌕")
                .ok_or_else(|| format!("{lang} at {width}x{height}: no search icon"))?;
            let panel = text_common_ancestor(&nodes, &["⌕", add_short])
                .map(|(panel, _)| panel)
                .ok_or_else(|| format!("{lang} at {width}x{height}: no roster panel"))?;
            for node in [add, del] {
                let left = node.bounds.origin.x.0;
                let right = left + node.bounds.size.width.0;
                assert!(
                    left >= panel.bounds.origin.x.0 - 0.5
                        && right <= panel.bounds.origin.x.0 + panel.bounds.size.width.0 + 0.5,
                    "{lang} at {width}x{height}: action label escapes the roster panel"
                );
            }
            let search = nodes
                .iter()
                .find(|node| node.id == icon.parent)
                .ok_or_else(|| format!("{lang} at {width}x{height}: no search container"))?;
            let action = nodes
                .iter()
                .find(|node| node.id == add.parent)
                .ok_or_else(|| format!("{lang} at {width}x{height}: no action button"))?;
            assert!(
                (search.bounds.size.height.0 - action.bounds.size.height.0).abs() < 0.5,
                "{lang} at {width}x{height}: search height {:.1} != action height {:.1}",
                search.bounds.size.height.0,
                action.bounds.size.height.0
            );
        }
    }
    Ok(())
}

#[test]
fn mastery_rows_keep_name_rank_and_read_only_value_on_one_line() -> Result<(), String> {
    for (width, height) in [(1280.0, 840.0), (800.0, 600.0)] {
        let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
        let mut headless = start_headless_at(width, height);
        headless.press("role:tab[Masteries]")?;
        headless.wait_for("Skill & Weapon Proficiencies")?;
        headless
            .wait_for("text:/Read-back evidence is required for Skill & Weapon Proficiencies/")?;
        let nodes = headless.screen().layout_nodes();
        let label = text_node(&nodes, "Sword")
            .ok_or_else(|| format!("no mastery label at {width}x{height}"))?;
        let center = |node: &nsh_testing::LayoutNode| {
            node.bounds.origin.y.0 + node.bounds.size.height.0 / 2.0
        };
        let label_center = center(label);
        let nearest = |matches: &dyn Fn(&nsh_testing::LayoutNode) -> bool| {
            nodes
                .iter()
                .filter(|node| matches(node))
                .min_by(|first, second| {
                    (center(first) - label_center)
                        .abs()
                        .partial_cmp(&(center(second) - label_center).abs())
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        };
        let rank = nearest(&|node| {
            node.text
                .as_ref()
                .is_some_and(|text| text.text.visible_text().trim() == "C")
        })
        .ok_or_else(|| format!("no mastery rank at {width}x{height}"))?;
        let value = nearest(&|node| {
            node.text
                .as_ref()
                .is_some_and(|text| text.text.visible_text().trim() == "400")
        })
        .ok_or_else(|| format!("no read-only mastery value at {width}x{height}"))?;
        for (what, node) in [("rank", rank), ("value", value)] {
            assert!(
                (center(node) - label_center).abs() <= 8.0,
                "the {what} must sit on the mastery name's line at {width}x{height}: \
                 label center {label_center:.1}, {what} center {:.1}",
                center(node)
            );
        }
        assert!(
            !headless.screen().matches("role:button[Max All (S+)]")?,
            "the read-only mastery view must not expose the old batch writer at {width}x{height}"
        );
        assert!(
            nearest(&|node| node.kind == nsh_core::ViewKind::Input).is_none_or(|node| (center(
                node
            )
                - label_center)
                .abs()
                > 8.0),
            "the read-only mastery row must not expose an input writer at {width}x{height}"
        );
    }
    Ok(())
}

#[test]
fn rendered_locale_text_matches_the_selected_language_across_all_views() -> Result<(), String> {
    for case in LOCALE_CASES {
        let _app = IsolatedApp::new(case.locale, "dark", WorkspaceMode::AutoLoad);
        let mut headless = start_headless_at(1000.0, 720.0);
        headless.wait_for(case.unit_title)?;
        headless.wait_for(case.roster)?;
        headless.set_environment("desktop platform metadata", |environment| {
            environment.os = nsh_core::platform::Os::MacOs;
            environment.os_version = (26, 2);
            environment.idiom = nsh_core::platform::Idiom::Desktop;
        })?;
        assert_locale_scripts(&headless, case.locale, case.expect_han, case.expect_kana);

        for (nav, title) in [
            (case.convoy_nav, case.convoy_title),
            (case.economy_nav, case.economy_title),
            (case.supports_nav, case.supports_title),
            (case.flags_nav, case.flags_title),
            (case.changes_nav, case.changes_title),
        ] {
            press_named(&mut headless, nav, 1000.0, 720.0)?;
            headless.wait_for(title)?;
            assert_visible_text_fits(&headless, 1000.0, 720.0);
            assert_locale_scripts(&headless, case.locale, case.expect_han, case.expect_kana);
        }

        support::press_recovery_action(&mut headless, case.history_nav)?;
        headless.wait_for(case.history_title)?;
        assert_visible_text_fits(&headless, 1000.0, 720.0);
        assert_locale_scripts(&headless, case.locale, case.expect_han, case.expect_kana);

        support::press_recovery_action(&mut headless, case.files_nav)?;
        headless.wait_for(case.files_title)?;
        assert_visible_text_fits(&headless, 1000.0, 720.0);
        assert_locale_scripts(&headless, case.locale, case.expect_han, case.expect_kana);

        support::press_recovery_action(&mut headless, case.settings_nav)?;
        headless.wait_for(case.settings_title)?;
        headless.wait_for("text:/^v.* · macOS 26\\.2 · /")?;
        headless.wait_for(case.github)?;
        let nodes = headless.screen().layout_nodes();
        let (panel, inside) =
            text_common_ancestor(&nodes, &["English", "简体中文", "日本語", case.github])
                .ok_or_else(|| format!("no settings panel for {}", case.locale))?;
        assert_panel_text_is_contained_and_disjoint(
            &nodes,
            &panel,
            &inside,
            &format!("{} settings", case.locale),
        );
        assert_locale_scripts(&headless, case.locale, case.expect_han, case.expect_kana);
    }
    Ok(())
}

#[test]
fn convoy_reason_copy_stays_localized_without_raw_keys_in_zh_and_ja() -> Result<(), String> {
    for (locale, nav, title, expected_anomaly, expected_unknown, forbidden_english) in [
        (
            "zh-CN",
            "仓库",
            "槽位详情",
            "数量 5 ≠ 1 · 只读保留",
            "此道具的堆叠规则尚未验证",
            [
                "Qty 5 ≠ 1",
                "This item's stackability rule is not verified",
                "Unknown stackability",
            ],
        ),
        (
            "ja-JP",
            "倉庫",
            "スロット詳細",
            "数量 5 ≠ 1 · 読み取り専用",
            "このアイテムのスタック規則は未検証です",
            [
                "Qty 5 ≠ 1",
                "This item's stackability rule is not verified",
                "Unknown stackability",
            ],
        ),
    ] {
        let _app = IsolatedApp::new(locale, "dark", WorkspaceMode::AutoLoad);
        let mut headless = start_headless_at(1280.0, 840.0);
        headless.wait_for("role:button")?;
        headless.press(&format!("role:button[/{nav}/]"))?;
        headless.wait_for("role:button[/^#1 /]")?;
        headless.press("role:button[/^#1 /]")?;
        headless.wait_for(title)?;
        let text = headless.screen().texts().join("\n");
        assert!(
            text.contains(expected_anomaly),
            "{locale} convoy anomaly detail is not localized: {text}"
        );
        assert!(
            text.contains(expected_unknown),
            "{locale} convoy stackability detail is not localized: {text}"
        );
        assert!(
            !text.contains("convoy.stackability.unknown")
                && !text.contains("convoy.rule.quantity_anomaly")
                && !text.contains("convoy.capability."),
            "{locale} convoy detail exposed a raw locale key: {text}"
        );
        for english in forbidden_english {
            assert!(
                !text.contains(english),
                "{locale} convoy detail fell back to English `{english}`: {text}"
            );
        }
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
        headless.wait_for("Character Roster")?;
        support::press_recovery_action(&mut headless, "History")?;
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
    headless.wait_for("Character Roster")?;
    support::press_recovery_action(&mut headless, "History")?;
    headless.wait_for("Version History Catalog")?;
    support::press_recovery_action(&mut headless, "Settings")?;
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

/// Every unit section remains reachable through the persistent local navigation.
#[test]
fn unit_section_navigation_keeps_each_area_reachable_without_page_scrolling() -> Result<(), String>
{
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless_at(1280.0, 840.0);
    headless.wait_for("Character Roster")?;

    for (tab, heading, evidence) in [
        (
            "Overview & Growth",
            "9 Gained Combat Attributes",
            Some("Read-back evidence is required for 9 Gained Combat Attributes"),
        ),
        (
            "Masteries",
            "Skill & Weapon Proficiencies",
            Some("Read-back evidence is required for Skill & Weapon Proficiencies"),
        ),
        ("Combat Arts", "Combat arts & skills", None),
        ("Passive Skills", "Combat arts & skills", None),
        ("Carried Items", "Carried Equipment & Items", None),
        ("Advanced", "Raw Unit Record", Some("Record byte range")),
    ] {
        headless.press(&format!("role:tab[{tab}]"))?;
        headless.wait_for(heading)?;
        if let Some(evidence) = evidence {
            headless.wait_for(&format!("text:/{evidence}/"))?;
        }
        let overflow = lowest_visible_text_bottom(&headless) - 840.0;
        assert!(
            overflow <= 0.0,
            "the {tab} section runs {overflow:.1}pt past the 1280x840 viewport, so content is cut off"
        );
    }
    Ok(())
}

/// The Overview current-HP evidence row follows the active language.
#[test]
fn unit_overview_localizes_current_hp_evidence() -> Result<(), String> {
    for (locale, hp_label, evidence, english_fallback) in [
        (
            "zh-CN",
            "生命值",
            "生命值 需要读回证据",
            "Read-back evidence is required for HP",
        ),
        (
            "ja-JP",
            "HP",
            "HP には読み戻し証拠が必要です",
            "Read-back evidence is required for HP",
        ),
    ] {
        let _app = IsolatedApp::new(locale, "dark", WorkspaceMode::AutoLoad);
        let mut headless = start_headless();
        headless.wait_for(&format!("text:/{hp_label}/"))?;
        headless.wait_for(&format!("text:/{evidence}/"))?;
        assert!(
            !headless
                .screen()
                .matches(&format!("text:/{english_fallback}/"))?,
            "{locale} must not render the English HP evidence fallback"
        );
    }
    Ok(())
}

/// The unit inspector must expose combat arts and passive skills, which the record carries.
#[test]
fn unit_inspector_shows_combat_arts_and_skill_lists() -> Result<(), String> {
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless_at(1280.0, 840.0);
    headless.wait_for("Character Roster")?;
    headless.press("role:tab[Combat Arts]")?;
    headless.wait_for("Combat arts & skills")?;
    headless.wait_for("Equipped arts")?;
    let text = headless.screen().texts().join("\n");
    assert!(
        text.contains("Equipped arts") && text.contains("Learned skills"),
        "the arts destination does not show its equipped and shared learned lists: {text}"
    );
    assert!(
        text.contains("Combat arts & skills"),
        "the arts & skills area has no heading: {text}"
    );
    headless.press("role:tab[Passive Skills]")?;
    headless.wait_for("Equipped skills")?;
    let text = headless.screen().texts().join("\n");
    assert!(
        text.contains("Equipped skills") && text.contains("Learned skills"),
        "the traits destination does not show its equipped and shared learned lists: {text}"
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

#[test]
fn roster_multi_select_chrome_and_batch_dialog_fit_supported_windows() -> Result<(), String> {
    for (width, height) in [(1280.0, 840.0), (1000.0, 720.0), (800.0, 600.0)] {
        let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
        let mut headless = start_headless_at(width, height);
        headless.wait_for("Character Roster")?;
        let row_top_before = headless
            .screen()
            .layout_nodes()
            .into_iter()
            .find(|node| node.test_id.as_deref() == Some("roster-row-0"))
            .map(|node| node.bounds.origin.y.0)
            .ok_or_else(|| format!("no roster row before selecting at {width}x{height}"))?;
        headless.press("role:button[Select]")?;
        headless.wait_for("role:button[Done]")?;
        headless
            .press("role:button >> text:/#02/ >> nth=0")
            .map_err(|error| format!("selecting #02 at {width}x{height}: {error}"))?;
        headless.wait_for("text:/1 selected/")?;
        headless.wait_for("role:button[Batch Edit…]")?;
        assert_visible_text_fits(&headless, width, height);
        // The title-row toggle must stay inside the roster column, not just the window.
        let nodes = headless.screen().layout_nodes();
        let row = nodes
            .iter()
            .find(|node| node.test_id.as_deref() == Some("roster-row-0"))
            .map(|node| node.bounds)
            .ok_or_else(|| format!("no roster row at {width}x{height}"))?;
        // Entering multi-select replaces the action row instead of inserting a new bar, so the
        // first row must not move down and shrink the visible roster.
        assert!(
            (row.origin.y.0 - row_top_before).abs() <= 0.5,
            "multi-select must not push the roster down at {width}x{height}: before {row_top_before}, after {}",
            row.origin.y.0
        );
        let left = row.origin.x.0;
        let right = left + row.size.width.0;
        let mut header_texts = Vec::new();
        let delete_label = format!("Delete #{:02}…", 1);
        for label in [
            "Character Roster",
            "Done",
            "1 selected",
            "Batch Edit…",
            "Clear",
            delete_label.as_str(),
        ] {
            let text = text_node(&nodes, label)
                .ok_or_else(|| format!("{label:?} missing at {width}x{height}"))?;
            let content = text.text.as_ref().expect("text node").content;
            assert!(
                content.origin.x.0 >= left - 0.5
                    && content.origin.x.0 + content.size.width.0 <= right + 0.5,
                "{label:?} escapes the roster column at {width}x{height}: {content:?} not inside [{left}, {right}]",
            );
            assert!(
                content.origin.y.0 + content.size.height.0 <= row.origin.y.0 + 0.5,
                "{label:?} must stay above the roster rows at {width}x{height}: {content:?} vs row {row:?}"
            );
            header_texts.push((label, content));
        }
        for (index, (first_label, first)) in header_texts.iter().enumerate() {
            for (second_label, second) in &header_texts[index + 1..] {
                let overlap_x = (first.origin.x.0 + first.size.width.0)
                    .min(second.origin.x.0 + second.size.width.0)
                    - first.origin.x.0.max(second.origin.x.0);
                let overlap_y = (first.origin.y.0 + first.size.height.0)
                    .min(second.origin.y.0 + second.size.height.0)
                    - first.origin.y.0.max(second.origin.y.0);
                assert!(
                    overlap_x <= 0.5 || overlap_y <= 0.5,
                    "{first_label:?} overlaps {second_label:?} at {width}x{height}: {first:?} / {second:?}"
                );
            }
        }

        headless.press("role:button[Batch Edit…]")?;
        headless.wait_for("role:dialog[Batch Edit Levels]")?;
        assert_visible_text_fits(&headless, width, height);
        let nodes = headless.screen().layout_nodes();
        let (panel, inside) =
            text_common_ancestor(&nodes, &["Batch Edit Levels", "Cancel", "Apply"])
                .ok_or_else(|| format!("no batch dialog panel at {width}x{height}"))?;
        assert!(
            panel.bounds.origin.x.0 >= -0.5
                && panel.bounds.origin.y.0 >= -0.5
                && panel.bounds.origin.x.0 + panel.bounds.size.width.0 <= width + 0.5
                && panel.bounds.origin.y.0 + panel.bounds.size.height.0 <= height + 0.5,
            "batch dialog panel is outside the window at {width}x{height}: {:?}",
            panel.bounds
        );
        assert_panel_text_is_contained_and_disjoint(
            &nodes,
            &panel,
            &inside,
            &format!("batch dialog at {width}x{height}"),
        );
        // Dialog text must also stay between the window's top and bottom edges.
        for label in ["Batch Edit Levels", "Cancel", "Apply"] {
            let node = headless
                .screen()
                .layout_nodes()
                .into_iter()
                .find(|node| {
                    node.text
                        .as_ref()
                        .is_some_and(|text| text.text.visible_text().trim() == label)
                })
                .ok_or_else(|| format!("{label:?} missing at {width}x{height}"))?;
            let content = node.text.expect("text node").content;
            let bottom = content.origin.y.0 + content.size.height.0;
            assert!(
                content.origin.y.0 >= -0.5 && bottom <= height + 0.5,
                "{label:?} is vertically cropped at {width}x{height}: {content:?}"
            );
        }

        // A filter that hides the inspected record must explain it inside the roster column
        // and keep its Clear filter action reachable at every supported width.
        headless.press_key("escape")?;
        headless.wait_for_gone(
            "role:dialog[Batch Edit Levels]",
            std::time::Duration::from_secs(3),
        )?;
        headless.type_text("label:Search character name", "Leda")?;
        headless.wait_for("Current character is not in the filtered results.")?;
        headless.wait_for("role:button[Clear filter]")?;
        let notice_nodes = headless.screen().layout_nodes();
        for label in [
            "Current character is not in the filtered results.",
            "Clear filter",
        ] {
            let text = text_node(&notice_nodes, label)
                .ok_or_else(|| format!("{label:?} missing at {width}x{height}"))?;
            let content = text.text.as_ref().expect("text node").content;
            assert!(
                content.origin.x.0 >= left - 0.5
                    && content.origin.x.0 + content.size.width.0 <= right + 0.5
                    && content.origin.y.0 >= -0.5
                    && content.origin.y.0 + content.size.height.0 <= height + 0.5,
                "{label:?} escapes the roster column at {width}x{height}: {content:?}"
            );
        }
        headless.press("role:button[Clear filter]")?;
        headless.wait_for_gone(
            "text:/Current character is not in the filtered results./",
            std::time::Duration::from_secs(3),
        )?;
    }
    Ok(())
}

/// Opens one modal surface, checks that its text stays inside the window, and closes it.
fn check_dialog_fits(
    headless: &mut nsh_testing::Headless,
    opener: &str,
    width: f32,
    height: f32,
    context: &str,
) -> Result<(), String> {
    headless.press(opener)?;
    check_open_dialog_fits(headless, width, height, context)
}

fn check_open_dialog_fits(
    headless: &mut nsh_testing::Headless,
    width: f32,
    height: f32,
    context: &str,
) -> Result<(), String> {
    headless.wait_for("role:dialog")?;
    assert_visible_text_fits(headless, width, height);
    let nodes = headless.screen().layout_nodes();
    let modal = nodes
        .iter()
        .find(|node| node.kind == nsh_core::ViewKind::Modal)
        .ok_or_else(|| format!("{context} did not mount a modal at {width}x{height}"))?;
    let bounds = modal.bounds;
    let right = bounds.origin.x.0 + bounds.size.width.0;
    let bottom = bounds.origin.y.0 + bounds.size.height.0;
    assert!(
        bounds.origin.x.0 >= -0.5
            && bounds.origin.y.0 >= -0.5
            && right <= width + 0.5
            && bottom <= height + 0.5,
        "{context} modal escapes the {width}x{height} window: {bounds:?}"
    );
    // The modal's own content must stay inside the window as well; the views behind it are
    // scrolled out of the window and are not part of this check.
    for node in descendants(&nodes, modal.id) {
        let Some(layout_text) = node.text.as_ref() else {
            continue;
        };
        let label = layout_text.text.visible_text().trim().to_owned();
        if label.is_empty() {
            continue;
        }
        let content = layout_text.content;
        let content_right = content.origin.x.0 + content.size.width.0;
        let content_bottom = content.origin.y.0 + content.size.height.0;
        assert!(
            content.origin.x.0 >= -0.5
                && content.origin.y.0 >= -0.5
                && content_right <= width + 0.5
                && content_bottom <= height + 0.5,
            "{context} dialog text {label:?} escapes the {width}x{height} window: {content:?}"
        );
    }
    headless.press_key("escape")?;
    if headless
        .wait_for_gone("role:dialog", std::time::Duration::from_secs(3))
        .is_err()
    {
        headless.press("role:dialog >> role:button[/Cancel|Close|Done/] >> nth=0")?;
        headless
            .wait_for_gone("role:dialog", std::time::Duration::from_secs(3))
            .map_err(|error| format!("{context} dialog did not close: {error}"))?;
    }
    Ok(())
}

/// Every modal surface reachable from a view keeps its text inside the supported window sizes.
///
/// The screen review could not open these dialogs because the interactive session was locked;
/// this covers their layout and dismissal headlessly.
#[test]
fn dialog_surfaces_fit_supported_windows() -> Result<(), String> {
    for (width, height) in [(1280.0, 872.0), (800.0, 600.0)] {
        let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
        let mut headless = start_headless_at(width, height);
        headless.wait_for("Character Roster")?;

        support::press_recovery_action(&mut headless, "Settings")?;
        check_open_dialog_fits(&mut headless, width, height, "settings")?;
        headless.press_key("escape")?;
        headless.wait_for_gone("role:dialog", std::time::Duration::from_secs(1))?;
        // The prototype shell has one document dropdown; changing folders is its last entry.
        headless.press("role:combobox[/Choose save slot|选择存档槽位|セーブスロットを選択/]")?;
        headless.wait_for("role:listbox")?;
        headless.press("role:option[/Open Game Folder|打开目录|ゲームフォルダーを開く/]")?;
        check_open_dialog_fits(&mut headless, width, height, "directory")?;
        check_dialog_fits(
            &mut headless,
            "id:roster-delete >> role:button",
            width,
            height,
            "delete unit",
        )?;

        support::press_recovery_action(&mut headless, "History")?;
        headless.wait_for("Version History Catalog")?;
        // W1 history actions are disabled until the facade port is wired. The pane is a
        // non-modal surface, so verify its bounded layout and visible disabled state.
        assert!(
            !headless.screen().enabled("role:button[Export…]")?,
            "export must stay disabled until the facade history port is wired"
        );
        assert_visible_text_fits(&headless, width, height);
    }
    Ok(())
}

/// Walks F01–F10 at the design-review viewport and checks each screen's structural
/// anchors from the prototype: the unique file selector, five primary domains, More menu,
/// the six unit sections, and each domain's own heading and gate.
#[test]
fn every_prototype_screen_keeps_its_structural_anchors() -> Result<(), String> {
    const WIDTH: f32 = 1280.0;
    const HEIGHT: f32 = 840.0;
    let _app = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
    let mut headless = start_headless_at(WIDTH, HEIGHT);

    // F01: one document selector, five domains, Changes / Save All / More, no legacy routes.
    headless.wait_for("role:combobox[Choose save slot]")?;
    for domain in ["Units", "Convoy", "Resources", "Supports", "Flags"] {
        assert!(
            headless
                .screen()
                .matches(&format!("role:button[{domain}]"))?,
            "primary domain {domain:?} must be reachable"
        );
    }
    for present in [
        "role:button[/^Changes/]",
        "role:button[Save All]",
        "role:combobox[More]",
    ] {
        assert!(
            headless.screen().matches(present)?,
            "shell control missing: {present}"
        );
    }
    for retired in [
        "role:button[Files]",
        "role:button[Studio]",
        "role:button[History]",
    ] {
        assert!(
            !headless.screen().matches(retired)?,
            "legacy shell route remains: {retired}"
        );
    }
    assert_visible_text_fits(&headless, WIDTH, HEIGHT);

    // F02: six persistent section tabs, in prototype order, all reachable.
    for (index, tab) in [
        "Overview & Growth",
        "Masteries",
        "Combat Arts",
        "Passive Skills",
        "Carried Items",
        "Advanced",
    ]
    .into_iter()
    .enumerate()
    {
        assert!(
            headless.screen().matches(&format!("role:tab[{tab}]"))?,
            "unit section {index} ({tab}) must be visible"
        );
    }
    headless.press("role:tab[Masteries]")?;
    headless.wait_for("Skill & Weapon Proficiencies")?;
    headless.press("role:tab[Combat Arts]")?;
    headless.wait_for("Combat arts & skills")?;
    headless.press("role:tab[Passive Skills]")?;
    headless.wait_for("Combat arts & skills")?;
    headless.press("role:tab[Carried Items]")?;
    headless.wait_for("Carried Equipment & Items")?;
    headless.press("role:tab[Advanced]")?;
    headless.wait_for("Raw Unit Record")?;
    headless.press("role:tab[Overview & Growth]")?;
    headless.wait_for("9 Gained Combat Attributes")?;
    assert_visible_text_fits(&headless, WIDTH, HEIGHT);

    // F05–F08: each primary domain keeps its own heading and no foreign pane leaks in.
    for (domain, heading) in [
        ("Convoy", "Storage Warehouse Operations"),
        ("Resources", "Treasury & Game Currencies"),
        ("Supports", "Relationship Matrix Operations"),
        ("Flags", "Flag Registry Explorer"),
    ] {
        headless.press(&format!("role:button[{domain}]"))?;
        headless.wait_for(heading)?;
        assert!(
            !headless.screen().matches("text:/Character Roster/")? || domain == "Units",
            "{domain} must not render the unit roster"
        );
        assert_visible_text_fits(&headless, WIDTH, HEIGHT);
    }

    // F09: Changes is a review surface with no false "saved" claim while drafts exist.
    headless.press("role:button[/^Changes/]")?;
    headless.wait_for("Pending Changes")?;
    assert_visible_text_fits(&headless, WIDTH, HEIGHT);

    // F10: More exposes exactly the prototype low-frequency destinations.
    headless.press("role:combobox[More]")?;
    headless.wait_for("role:listbox")?;
    for entry in ["Save info (read-only)", "History", "Settings"] {
        assert!(
            headless
                .screen()
                .matches(&format!("role:option[{entry}]"))?,
            "More menu entry missing: {entry}"
        );
    }
    headless.press_key("escape")?;
    headless.wait_for_gone("role:listbox", std::time::Duration::from_secs(2))?;
    Ok(())
}
