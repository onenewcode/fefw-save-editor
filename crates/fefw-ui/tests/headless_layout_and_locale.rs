//! Workbench geometry, localized controls and retained editor identities across desktop sizes.

mod support;

use std::time::Duration;

use fefw_ui::theme::colors;
use nsh_core::{Bounds, Color, NodeId, Points, geometry::Size, prelude::px};
use nsh_testing::{Headless, LayoutNode};
use support::{
    IsolatedApp, WorkspaceMode, assert_contained, assert_disjoint, assert_no_overflow,
    start_headless_at,
};

const VIEWPORTS: [(f32, f32); 4] = [
    (800.0, 600.0),
    (1000.0, 720.0),
    (1180.0, 740.0),
    (1280.0, 800.0),
];

struct LocaleCase {
    locale: &'static str,
    roster: &'static str,
    sections: [&'static str; 3],
    domains: [(&'static str, &'static str); 5],
    settings: &'static str,
    history: &'static str,
    files: &'static str,
    hp: &'static str,
}

const LOCALES: [LocaleCase; 3] = [
    LocaleCase {
        locale: "en-US",
        roster: "Character Roster",
        sections: ["Profile & Stats", "Inventory", "Skills"],
        domains: [
            ("Units", "Character Roster"),
            ("Convoy", "Storage Warehouse Operations"),
            ("Resources", "Treasury & Game Currencies"),
            ("Supports", "Relationship Matrix Operations"),
            ("Flags", "Flag Registry Explorer"),
        ],
        settings: "Settings",
        history: "History",
        files: "File Details",
        hp: "Current HP",
    },
    LocaleCase {
        locale: "zh-CN",
        roster: "角色阵容",
        sections: ["档案与属性", "背包", "技能"],
        domains: [
            ("角色", "角色阵容"),
            ("仓库", "仓库操作与统计"),
            ("资源", "财政国库与游戏代币"),
            ("支援", "羁绊关系矩阵操作"),
            ("旗标", "全局标记检索器"),
        ],
        settings: "设置",
        history: "版本历史",
        files: "文件详情",
        hp: "当前生命",
    },
    LocaleCase {
        locale: "ja-JP",
        roster: "ユニット一覧",
        sections: ["基本情報・能力", "所持品", "スキル"],
        domains: [
            ("ユニット", "ユニット一覧"),
            ("倉庫", "輸送隊倉庫の操作と統計"),
            ("資源", "財政・ゲーム内通貨"),
            ("支援", "支援関係マトリクス操作"),
            ("フラグ", "フラグ登録簿"),
        ],
        settings: "設定",
        history: "バージョン履歴",
        files: "ファイル詳細",
        hp: "現在 HP",
    },
];

fn node(app: &Headless, id: &str) -> LayoutNode {
    app.screen()
        .layout_nodes()
        .into_iter()
        .find(|node| node.test_id.as_deref() == Some(id) && !node.hidden)
        .unwrap_or_else(|| panic!("visible layout node {id} is mounted"))
}

fn viewport(width: f32, height: f32) -> Bounds<Points> {
    Bounds::new(
        nsh_core::Point::new(px(0.0), px(0.0)),
        Size::new(px(width), px(height)),
    )
}

fn assert_sidebar_layout(app: &Headless, width: f32, height: f32) -> Result<(), String> {
    let commit_visible = app.screen().matches("id:commit-dock")?;
    let sidebar = node(app, "workspace-navigation");
    let footer = node(app, "workspace-footer");
    let canvas = node(app, "workspace-canvas");
    let heading = node(app, "view-header");
    assert!((sidebar.bounds.size.width.0 - 204.0).abs() < 0.5);
    assert!(sidebar.bounds.size.height.0 >= height - sidebar.bounds.origin.y.0 - 1.0);
    assert!(canvas.bounds.origin.x.0 >= sidebar.bounds.right().0 - 0.5);
    assert!(heading.bounds.origin.x.0 >= sidebar.bounds.right().0 - 0.5);
    assert!(canvas.bounds.origin.y.0 >= heading.bounds.bottom().0 - 0.5);
    assert_eq!(heading.bounds.size.height.0, 44.0);
    assert!((footer.bounds.bottom().0 - sidebar.bounds.bottom().0).abs() <= 9.0);
    assert_contained(
        "sidebar",
        &sidebar.bounds,
        "viewport",
        &viewport(width, height),
        "retained navigation",
    );
    assert_contained(
        "footer",
        &footer.bounds,
        "sidebar",
        &sidebar.bounds,
        "pinned footer",
    );
    if commit_visible {
        let save = node(app, "workspace-save");
        let changes = node(app, "nav-changes-count");
        for (label, bounds) in [("save", save.bounds), ("review", changes.bounds)] {
            assert_contained(
                label,
                &bounds,
                "viewport",
                &viewport(width, height),
                "conditional commit row",
            );
        }
        assert_disjoint(
            "save",
            &save.bounds,
            "review",
            &changes.bounds,
            "inline commit row",
        );
        assert!((save.bounds.origin.y.0 - changes.bounds.origin.y.0).abs() < 0.5);
        assert!(save.bounds.size.width.0 < footer.bounds.size.width.0);
        assert!(changes.bounds.origin.y.0 >= footer.bounds.origin.y.0);
    } else {
        assert!(!app.screen().matches("id:workspace-save")?);
        assert!(!app.screen().matches("id:nav-changes-count")?);
    }
    assert!(!app.screen().matches("id:workspace-status")?);
    assert!(!app.screen().matches("id:file-details")?);
    let mut sidebar_commands = vec![
        "nav-domain-units",
        "nav-domain-convoy",
        "nav-domain-economy",
        "nav-domain-supports",
        "nav-domain-flags",
        "nav-history",
        "nav-files",
        "open-settings",
    ];
    if commit_visible {
        sidebar_commands.extend(["workspace-save", "nav-changes-count"]);
    }
    for id in sidebar_commands {
        let command = node(app, id);
        assert_contained(
            id,
            &command.bounds,
            "sidebar",
            &sidebar.bounds,
            "persistent commands",
        );
        let nodes = app.screen().layout_nodes();
        let mut descendants = vec![command.id];
        let mut position = 0;
        while position < descendants.len() {
            let parent = descendants[position];
            descendants.extend(
                nodes
                    .iter()
                    .filter(|child| child.parent == parent)
                    .map(|child| child.id),
            );
            position += 1;
        }
        let labels: Vec<_> = nodes
            .iter()
            .filter(|child| descendants.contains(&child.id) && !child.hidden)
            .filter_map(|child| child.text.as_ref().map(|label| (child, label)))
            .filter(|(_, label)| !label.text.visible_text().trim().is_empty())
            .collect();
        assert!(!labels.is_empty(), "{id} must have visible text");
        for (child, label) in labels {
            assert!(
                child.bounds.size.width.0 > 12.0 && child.bounds.size.height.0 >= 12.0,
                "{id} label collapsed: {:?}",
                child.bounds
            );
            assert_contained(
                &label.text.visible_text(),
                &label.content,
                id,
                &command.bounds,
                "command text",
            );
        }
    }
    let destinations = [
        "nav-domain-units",
        "nav-domain-convoy",
        "nav-domain-economy",
        "nav-domain-supports",
        "nav-domain-flags",
        "nav-history",
        "nav-files",
    ];
    for pair in destinations.windows(2) {
        let first = node(app, pair[0]);
        let second = node(app, pair[1]);
        assert!(second.bounds.origin.y.0 >= first.bounds.bottom().0 - 0.5);
        assert!((first.bounds.origin.x.0 - second.bounds.origin.x.0).abs() < 0.5);
    }
    let settings = node(app, "open-settings");
    assert_contained(
        "settings",
        &settings.bounds,
        "footer",
        &footer.bounds,
        "global settings control",
    );
    assert!(settings.bounds.bottom().0 <= footer.bounds.bottom().0 + 0.5);
    Ok(())
}

fn assert_visible_panel_text_is_disjoint(
    nodes: &[LayoutNode],
    panel: &LayoutNode,
    inside: &[NodeId],
    context: &str,
) {
    let right = panel.bounds.right().0;
    let bottom = panel.bounds.bottom().0;
    let mut visible_text = Vec::new();
    for node in nodes {
        if !inside.contains(&node.id) || node.hidden {
            continue;
        }
        let Some(layout_text) = node.text.as_ref() else {
            continue;
        };
        let text = layout_text.text.visible_text().trim().to_owned();
        if text.is_empty() {
            continue;
        }
        let bounds = layout_text.content;
        let text_right = bounds.right().0;
        assert!(
            bounds.origin.x.0 >= panel.bounds.origin.x.0 - 0.5 && text_right <= right + 0.5,
            "{context}: {text:?} stays inside the scroll panel horizontally: {bounds:?} vs {:?}",
            panel.bounds,
        );
        if bounds.origin.y.0 < panel.bounds.origin.y.0 - 0.5 || bounds.bottom().0 > bottom + 0.5 {
            continue;
        }
        visible_text.push((text, bounds));
    }
    for (index, (first_label, first)) in visible_text.iter().enumerate() {
        for (second_label, second) in &visible_text[index + 1..] {
            assert_disjoint(first_label, first, second_label, second, context);
        }
    }
}

fn no_raw_locale_keys(app: &Headless, context: &str) {
    for value in app.screen().texts() {
        let value = value.trim();
        for prefix in [
            "sidebar.",
            "units.",
            "convoy.",
            "flags.",
            "economy.",
            "supports.",
            "pending.",
            "history.",
            "files.",
            "editor.",
        ] {
            assert!(
                !value.starts_with(prefix),
                "{context} exposes locale key {value}"
            );
        }
    }
}

#[test]
fn all_domains_fit_the_supported_viewports_and_locales() -> Result<(), String> {
    for locale in &LOCALES {
        for (width, height) in VIEWPORTS {
            let _fixture = IsolatedApp::new(locale.locale, "dark", WorkspaceMode::AutoLoad);
            let mut app = start_headless_at(width, height);
            app.wait_for(locale.roster)?;
            for (domain, heading) in locale.domains {
                app.press(&format!("role:button[{domain}]"))?;
                app.wait_for(heading)?;
                assert_sidebar_layout(&app, width, height)?;
                assert_no_overflow(&app, width, height);
                no_raw_locale_keys(&app, locale.locale);
            }
            support::press_recovery_action(&mut app, locale.history)?;
            assert_no_overflow(&app, width, height);
            assert_sidebar_layout(&app, width, height)?;
            support::press_file_details(&mut app)?;
            app.wait_for(&format!("role:dialog[{}]", locale.files))?;
            assert_no_overflow(&app, width, height);
            app.press_key("escape")?;
            app.wait_for_gone("id:inspector-sheet", Duration::from_secs(2))?;
        }
    }
    Ok(())
}

#[test]
fn unit_sections_and_lifecycle_controls_fit_without_tab_wrapping() -> Result<(), String> {
    for locale in &LOCALES {
        for (width, height) in VIEWPORTS {
            let _fixture = IsolatedApp::new(locale.locale, "light", WorkspaceMode::AutoLoad);
            let mut app = start_headless_at(width, height);
            app.wait_for(locale.roster)?;
            let tabs: Vec<_> = ["profile", "inventory", "skills"]
                .map(|id| node(&app, &format!("unit-section-tab-{id}")))
                .into();
            for pair in tabs.windows(2) {
                assert!(
                    (pair[0].bounds.origin.y.0 - pair[1].bounds.origin.y.0).abs() < 0.5,
                    "tabs stay on one row in {}",
                    locale.locale
                );
                assert_disjoint(
                    "first tab",
                    &pair[0].bounds,
                    "next tab",
                    &pair[1].bounds,
                    locale.locale,
                );
            }
            for section in locale.sections {
                app.press(&format!("role:tab[{section}]"))?;
                assert_no_overflow(&app, width, height);
                no_raw_locale_keys(&app, locale.locale);
            }
            for id in ["roster-add", "roster-delete"] {
                assert_contained(
                    id,
                    &node(&app, id).bounds,
                    "viewport",
                    &viewport(width, height),
                    "unit lifecycle actions",
                );
            }
        }
    }
    Ok(())
}

#[test]
fn convoy_reasons_remain_localized_in_both_inspector_modes() -> Result<(), String> {
    for (language, navigation, anomaly, unknown) in [
        (
            "zh-CN",
            "仓库",
            "数量 5 ≠ 1 · 只读保留",
            "此道具缺乏堆叠规则元数据；未推断任何分区。",
        ),
        (
            "ja-JP",
            "倉庫",
            "数量 5 ≠ 1 · 読み取り専用",
            "このアイテムのスタック規則メタデータがありません。区画は推測していません。",
        ),
    ] {
        for (width, height) in [(1000.0, 720.0), (1180.0, 740.0)] {
            let _fixture = IsolatedApp::new(language, "dark", WorkspaceMode::AutoLoad);
            let mut app = start_headless_at(width, height);
            app.press(&format!("role:button[{navigation}]"))?;
            app.wait_for("role:button[/^#1 /]")?;
            app.press("role:button[/^#1 /]")?;
            app.wait_for(if width < 1160.0 {
                "id:inspector-sheet"
            } else {
                "id:convoy-docked-inspector"
            })?;
            app.wait_for(&format!("text:{anomaly}"))?;
            app.wait_for(&format!("text:{unknown}"))?;
            let rendered = app.screen().texts().join("\n");
            for english in [
                "Qty 5 ≠ 1",
                "This item's stackability rule is not verified",
                "Unknown stackability",
            ] {
                assert!(
                    !rendered.contains(english),
                    "{language} inspector leaks English: {english}"
                );
            }
            no_raw_locale_keys(&app, language);
        }
    }
    Ok(())
}

#[test]
fn settings_text_stays_inside_its_panel_without_overlap() -> Result<(), String> {
    for locale in &LOCALES {
        for (width, height) in [(800.0, 600.0), (1000.0, 720.0)] {
            let _fixture = IsolatedApp::new(locale.locale, "light", WorkspaceMode::AutoLoad);
            let mut app = start_headless_at(width, height);
            app.press("id:open-settings >> role:button")?;
            app.wait_for(&format!("role:dialog[{}]", locale.settings))?;
            let panel = node(&app, "settings-panel");
            let nodes = app.screen().layout_nodes();
            let mut inside = Vec::new();
            let mut pending = vec![panel.id];
            while let Some(parent) = pending.pop() {
                for child in nodes.iter().filter(|node| node.parent == parent) {
                    inside.push(child.id);
                    pending.push(child.id);
                }
            }
            support::assert_panel_text_is_contained_and_disjoint(
                &nodes,
                &panel,
                &inside,
                locale.locale,
            );
            assert_contained(
                "settings",
                &panel.bounds,
                "window",
                &viewport(width, height),
                locale.locale,
            );
        }
    }
    Ok(())
}

fn input_ids(app: &Headless) -> Vec<NodeId> {
    app.screen()
        .layout_nodes()
        .into_iter()
        .filter(|node| node.kind == nsh_core::ViewKind::Input && !node.hidden)
        .map(|node| node.id)
        .collect()
}

#[test]
fn resize_and_locale_changes_preserve_the_canvas_and_raw_draft() -> Result<(), String> {
    let _fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
    let mut app = support::start_headless_desktop();
    app.wait_for("label:Level")?;
    app.clear("label:Level")?;
    app.type_text("label:Level", "150")?;
    let canvas = node(&app, "workspace-canvas").id;
    let header = node(&app, "workspace-navigation").id;
    let save = node(&app, "workspace-save").id;
    let inputs = input_ids(&app);
    for (width, height) in VIEWPORTS.into_iter().chain(VIEWPORTS.into_iter().rev()) {
        app.set_viewport(Size::new(px(width), px(height)))?;
        assert_eq!(node(&app, "workspace-canvas").id, canvas);
        assert_eq!(node(&app, "workspace-navigation").id, header);
        assert_eq!(node(&app, "workspace-save").id, save);
        assert_eq!(input_ids(&app), inputs);
        assert_eq!(app.screen().input_text("label:Level")?, Some("150"));
        assert_sidebar_layout(&app, width, height)?;
    }
    app.press("id:open-settings >> role:button")?;
    app.wait_for("role:dialog[Settings]")?;
    support::select_setting(&mut app, "language", "简体中文")?;
    app.wait_for("role:dialog[设置]")?;
    app.wait_for("label:等级")?;
    assert_eq!(node(&app, "workspace-canvas").id, canvas);
    assert_eq!(input_ids(&app), inputs);
    assert_eq!(app.screen().input_text("label:等级")?, Some("150"));
    app.press_key("escape")?;
    app.wait_for_gone("role:dialog", Duration::from_secs(2))?;
    Ok(())
}

#[test]
fn native_chrome_and_scaling_keep_the_commit_dock_reachable() -> Result<(), String> {
    for locale in &LOCALES {
        for os in [
            nsh_core::platform::Os::MacOs,
            nsh_core::platform::Os::Windows,
            nsh_core::platform::Os::Linux,
        ] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let _fixture = IsolatedApp::new(locale.locale, "light", WorkspaceMode::AutoLoad);
                let mut app = support::start_headless_desktop();
                app.wait_for("id:app-root")?;
                app.set_viewport(Size::new(px(800.0), px(600.0)))?;
                app.set_environment("native chrome and scaling", |environment| {
                    environment.os = os;
                    environment.pixel_ratio = scale;
                    environment.safe_area.left = px(if os == nsh_core::platform::Os::MacOs {
                        80.0
                    } else {
                        0.0
                    });
                })?;
                assert_eq!(app.window_ids()?, ["main"]);
                let window_id = node(&app, "app-root").parent;
                assert!(
                    app.screen()
                        .layout_nodes()
                        .iter()
                        .any(|node| node.id == window_id && node.kind == nsh_core::ViewKind::Modal)
                );
                let top = if os == nsh_core::platform::Os::MacOs {
                    30.0
                } else {
                    0.0
                };
                let insets = nsh_core::geometry::Edges {
                    top: px(top),
                    left: px(if os == nsh_core::platform::Os::MacOs {
                        80.0
                    } else {
                        0.0
                    }),
                    ..Default::default()
                };
                app.engine().control().dispatch_event(
                    window_id,
                    nsh_core::EventKind::Window,
                    nsh_core::EventPayload::Window(Box::new(
                        nsh_core::desktop::WindowEvent::TitleBar(insets),
                    )),
                );
                app.wait_until(
                    "the editor consumes its own title bar insets",
                    Duration::from_secs(2),
                    |screen| {
                        screen.layout_nodes().iter().any(|node| {
                            node.test_id.as_deref() == Some("workspace-navigation")
                                && node.bounds.origin.y.0 >= top
                        })
                    },
                )?;
                let header = node(&app, "workspace-navigation");
                assert!(
                    header.bounds.origin.x.0 >= insets.left.0,
                    "{} header respects native left inset: {:?}",
                    locale.locale,
                    header.bounds
                );
                assert!(
                    header.bounds.size.width.0 <= 800.0 - insets.left.0 + 0.5,
                    "{} header fits available width: {:?}",
                    locale.locale,
                    header.bounds
                );
                assert!(
                    header.bounds.origin.y.0
                        >= if os == nsh_core::platform::Os::MacOs {
                            30.0
                        } else {
                            0.0
                        }
                );
                assert_sidebar_layout(&app, 800.0, 600.0)?;
                assert_no_overflow(&app, 800.0, 600.0);
            }
        }
    }
    Ok(())
}

#[test]
fn preferences_reflow_at_larger_text_sizes_in_all_locales() -> Result<(), String> {
    for locale in &LOCALES {
        for appearance in ["light", "dark"] {
            let _fixture = IsolatedApp::new(locale.locale, appearance, WorkspaceMode::AutoLoad);
            let mut app = start_headless_at(800.0, 600.0);
            app.press("id:open-settings >> role:button")?;
            app.wait_for("id:settings-panel")?;
            for scale in [1.0, 1.4, 2.0] {
                app.set_environment("preference text scale", |environment| {
                    environment.font_scale = scale;
                })?;
                let panel = node(&app, "settings-panel");
                let nodes = app.screen().layout_nodes();
                let inside: Vec<_> = row_descendants(&nodes, panel.id)
                    .iter()
                    .map(|node| node.id)
                    .collect();
                assert_visible_panel_text_is_disjoint(&nodes, &panel, &inside, locale.locale);
                assert_contained(
                    "preferences",
                    &panel.bounds,
                    "window",
                    &viewport(800.0, 600.0),
                    locale.locale,
                );
                let appearance_select = node(&app, "settings-appearance");
                let language_select = node(&app, "settings-language");
                for control in [&appearance_select, &language_select] {
                    let inside: Vec<_> = row_descendants(&nodes, control.id)
                        .iter()
                        .map(|node| node.id)
                        .collect();
                    support::assert_panel_text_is_contained_and_disjoint(
                        &nodes,
                        control,
                        &inside,
                        locale.locale,
                    );
                }
                assert_disjoint(
                    "appearance select",
                    &appearance_select.bounds,
                    "language select",
                    &language_select.bounds,
                    locale.locale,
                );
                assert!(
                    (appearance_select.bounds.size.width.0 - language_select.bounds.size.width.0)
                        .abs()
                        <= 0.5,
                    "{} {appearance}: preference Selects keep equal widths at larger text sizes",
                    locale.locale,
                );
                assert!(
                    (appearance_select.bounds.origin.x.0 - language_select.bounds.origin.x.0).abs()
                        <= 0.5,
                    "{} {appearance}: preference Selects share a leading edge",
                    locale.locale,
                );
                if scale >= 2.0 {
                    app.scroll("id:settings-panel", px(10_000.0))?;
                    let panel = node(&app, "settings-panel");
                    let footer = node(&app, "settings-footer");
                    assert_contained(
                        "settings footer",
                        &footer.bounds,
                        "scroll panel",
                        &panel.bounds,
                        locale.locale,
                    );
                    assert_visible_panel_text_is_disjoint(
                        &app.screen().layout_nodes(),
                        &panel,
                        &row_descendants(&app.screen().layout_nodes(), panel.id)
                            .iter()
                            .map(|node| node.id)
                            .collect::<Vec<_>>(),
                        locale.locale,
                    );
                    app.scroll("id:settings-panel", px(-10_000.0))?;
                    assert_contained(
                        "appearance row",
                        &node(&app, "settings-appearance").bounds,
                        "scroll panel",
                        &node(&app, "settings-panel").bounds,
                        locale.locale,
                    );
                }
            }
        }
    }
    Ok(())
}

#[test]
fn preferences_and_file_sheets_fit_both_appearances() -> Result<(), String> {
    for mode in ["light", "dark"] {
        for (width, height) in VIEWPORTS {
            let _fixture = IsolatedApp::new("en-US", mode, WorkspaceMode::AutoLoad);
            let mut app = start_headless_at(width, height);
            app.press("id:open-settings >> role:button")?;
            app.wait_for("role:dialog[Settings]")?;
            assert_no_overflow(&app, width, height);
            app.press_key("escape")?;
            support::press_file_details(&mut app)?;
            app.wait_for("id:inspector-sheet")?;
            assert_contained(
                "sheet",
                &node(&app, "inspector-sheet").bounds,
                "window",
                &viewport(width, height),
                "file inspector",
            );
            assert_no_overflow(&app, width, height);
            app.press_key("escape")?;
            app.wait_for_gone("id:inspector-sheet", Duration::from_secs(2))?;
            app.press("id:workspace-open-folder >> role:button")?;
            app.wait_for("role:dialog[Open Save Folder]")?;
            assert_no_overflow(&app, width, height);
            app.press_key("escape")?;
        }
    }
    Ok(())
}

#[test]
fn theme_selection_repaints_semantic_text_and_hp_labels_are_localized() -> Result<(), String> {
    for locale in &LOCALES {
        let _fixture = IsolatedApp::new(locale.locale, "system", WorkspaceMode::AutoLoad);
        let mut app = start_headless_at(1180.0, 740.0);
        app.wait_for(&format!("label:{}", locale.hp))?;
        app.press("id:open-settings >> role:button")?;
        app.wait_for(&format!("role:dialog[{}]", locale.settings))?;
        for (theme_label, expected) in if locale.locale == "en-US" {
            [
                ("Light", colors::TEXT_HEADING.light),
                ("Dark", colors::TEXT_HEADING.dark),
            ]
        } else if locale.locale == "zh-CN" {
            [
                ("浅色", colors::TEXT_HEADING.light),
                ("深色", colors::TEXT_HEADING.dark),
            ]
        } else {
            [
                ("ライト", colors::TEXT_HEADING.light),
                ("ダーク", colors::TEXT_HEADING.dark),
            ]
        } {
            support::select_setting(&mut app, "appearance", theme_label)?;
            assert_eq!(
                app.screen()
                    .span_style(&format!("text:{}", locale.roster))?
                    .color,
                Color::from(expected)
            );
        }
        no_raw_locale_keys(&app, locale.locale);
    }
    Ok(())
}

fn row_descendants(nodes: &[LayoutNode], root: NodeId) -> Vec<LayoutNode> {
    let mut descendants = Vec::new();
    let mut pending = vec![root];
    while let Some(parent) = pending.pop() {
        for child in nodes.iter().filter(|node| node.parent == parent) {
            descendants.push(child.clone());
            pending.push(child.id);
        }
    }
    descendants
}

fn input_row(nodes: &[LayoutNode], label: &LayoutNode) -> Result<LayoutNode, String> {
    let mut parent = label.parent;
    while let Some(candidate) = nodes.iter().find(|node| node.id == parent) {
        if row_descendants(nodes, candidate.id)
            .iter()
            .any(|node| node.kind == nsh_core::ViewKind::Input)
        {
            return Ok(candidate.clone());
        }
        parent = candidate.parent;
    }
    Err(format!("no numeric row contains label {:?}", label.text))
}

fn assert_numeric_row_geometry(
    nodes: &[LayoutNode],
    row: &LayoutNode,
    label: &LayoutNode,
    suffix: Option<&str>,
    context: &str,
) {
    let children = row_descendants(nodes, row.id);
    let input = children
        .iter()
        .find(|node| node.kind == nsh_core::ViewKind::Input)
        .expect("numeric row contains an input");
    let center = |node: &LayoutNode| node.bounds.origin.y.0 + node.bounds.size.height.0 / 2.0;
    if let Some(suffix) = suffix {
        let suffix = children
            .iter()
            .find(|node| {
                node.text
                    .as_ref()
                    .is_some_and(|text| text.text.visible_text().trim() == suffix)
            })
            .expect("numeric row contains its unit suffix");
        assert!(
            (center(input) - center(suffix)).abs() <= 14.0,
            "{context}: numeric suffix wraps away from its value"
        );
    }
    assert!(
        (center(input) - center(label)).abs() <= 14.0,
        "{context}: name wraps away from its numeric editor"
    );
    for child in children.iter().filter(|node| !node.hidden) {
        if child.kind == nsh_core::ViewKind::Input {
            assert_contained("input", &child.bounds, "row", &row.bounds, context);
        }
        if let Some(text) = &child.text {
            assert_contained(
                &text.text.visible_text(),
                &text.content,
                "row",
                &row.bounds,
                context,
            );
        }
    }
}

#[test]
fn mastery_and_support_inputs_keep_their_name_suffix_and_row_bounds() -> Result<(), String> {
    for (width, height) in [(800.0, 600.0), (1000.0, 720.0), (1180.0, 740.0)] {
        let _fixture = IsolatedApp::new("en-US", "dark", WorkspaceMode::AutoLoad);
        let mut app = start_headless_at(width, height);
        app.wait_for("Character Roster")?;
        let nodes = app.screen().layout_nodes();
        let sword = nodes
            .iter()
            .find(|node| {
                node.text
                    .as_ref()
                    .is_some_and(|text| text.text.visible_text().trim() == "Sword")
            })
            .ok_or("mastery discipline label is mounted")?;
        let mut parent = sword.parent;
        while let Some(candidate) = nodes.iter().find(|node| node.id == parent) {
            if candidate.scroll.is_some()
                && sword.bounds.origin.y.0 + sword.bounds.size.height.0 > height
            {
                app.scroll(&format!("view:{}", candidate.id), px(3000.0))?;
                break;
            }
            parent = candidate.parent;
        }
        let nodes = app.screen().layout_nodes();
        let sword = nodes
            .iter()
            .find(|node| {
                node.text
                    .as_ref()
                    .is_some_and(|text| text.text.visible_text().trim() == "Sword")
            })
            .ok_or("mastery remains mounted after scrolling")?;
        let row = input_row(&nodes, sword)?;
        assert_numeric_row_geometry(
            &nodes,
            &row,
            sword,
            None,
            &format!("mastery at {width}x{height}"),
        );
        app.wait_for("text:/Range 0–2,560/")?;
        app.press("role:button[Supports]")?;
        app.wait_for("Relationship Matrix Operations")?;
        let nodes = app.screen().layout_nodes();
        let partner = nodes
            .iter()
            .find(|node| {
                node.test_id
                    .as_deref()
                    .is_some_and(|id| id.starts_with("support-partner-name-"))
            })
            .ok_or("support partner row is mounted")?;
        let row = input_row(&nodes, partner)?;
        assert_numeric_row_geometry(
            &nodes,
            &row,
            partner,
            Some("pts"),
            &format!("support at {width}x{height}"),
        );
        app.press("role:radio[Points]")?;
        support::wait_selected(
            &mut app,
            "role:radio[Points]",
            "support order remains operable",
        )?;
    }
    Ok(())
}

#[test]
fn roster_batch_sheet_keeps_its_preview_and_actions_inside_the_window() -> Result<(), String> {
    for (width, height) in [(800.0, 600.0), (1000.0, 720.0), (1180.0, 740.0)] {
        let _fixture = IsolatedApp::new("en-US", "light", WorkspaceMode::AutoLoad);
        let mut app = start_headless_at(width, height);
        app.wait_for("Character Roster")?;
        if width < 920.0 {
            app.press("role:button[Character Roster]")?;
        }
        app.wait_for("role:button[Select]")?;
        app.press("role:button[Select]")?;
        app.press("id:roster-row-0 >> role:button")?;
        app.wait_for("text:1 selected")?;
        app.press("role:button[Batch Edit]")?;
        app.wait_for("role:dialog[Batch Edit Levels]")?;
        let sheet = node(&app, "inspector-sheet");
        assert_contained(
            "batch sheet",
            &sheet.bounds,
            "window",
            &viewport(width, height),
            "batch sheet layout",
        );
        let nodes = app.screen().layout_nodes();
        let contents = row_descendants(&nodes, sheet.id);
        let ids = contents.iter().map(|node| node.id).collect::<Vec<_>>();
        support::assert_panel_text_is_contained_and_disjoint(
            &nodes,
            &sheet,
            &ids,
            "batch sheet text",
        );
        let input = contents
            .iter()
            .find(|node| node.kind == nsh_core::ViewKind::Input)
            .ok_or("batch level input exists")?;
        assert_contained(
            "batch level",
            &input.bounds,
            "sheet",
            &sheet.bounds,
            "batch input layout",
        );
        for label in ["Apply", "Cancel"] {
            let action = app
                .screen()
                .press_target(&format!("id:inspector-sheet >> role:button[{label}]"))?
                .ok_or("batch action is enabled")?;
            let bounds = nodes
                .iter()
                .find(|node| node.id == action)
                .ok_or("batch action has native geometry")?
                .bounds;
            assert_contained(
                label,
                &bounds,
                "sheet",
                &sheet.bounds,
                "batch action layout",
            );
        }
        app.press("id:inspector-sheet >> role:button[Cancel]")?;
        app.wait_for_gone("id:inspector-sheet", Duration::from_secs(2))?;
        app.wait_for("text:1 selected")?;
        assert!(app.screen().enabled("role:button[Batch Edit]")?);
    }
    Ok(())
}
