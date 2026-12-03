//! Standalone startup labels before any test-driven viewport or preference change.

mod support;

use std::time::Duration;

use fefw_ui::app::{FefwSaveEditorApp, FefwSaveEditorAppProps};
use fefw_ui::config::AppConfig;
use nsh_core::desktop::{WindowMode, WindowPlacement};
use nsh_core::platform::{Environment, Idiom, Os};
use nsh_core::prelude::*;
use nsh_engine::{EngineConfig, Root};
use nsh_testing::Headless;

fn assert_label(app: &Headless, selector: &str) -> Result<(), String> {
    let layout = app
        .screen()
        .layout(selector)?
        .ok_or_else(|| format!("missing startup label {selector}"))?;
    assert!(
        !layout.hidden
            && !layout.clipped
            && layout.bounds.size.width.0 > 0.0
            && layout.bounds.size.height.0 > 0.0,
        "{selector} must have visible startup geometry: {layout:?}",
    );
    Ok(())
}

#[test]
fn standalone_cold_start_renders_eager_roster_and_tab_labels_before_resize() -> Result<(), String> {
    for (locale, title, count, add, delete, tabs) in [
        (
            "zh-CN",
            "角色阵容",
            "2 个单位",
            "新增",
            "删除",
            ["档案与属性", "背包", "技能"],
        ),
        (
            "en-US",
            "Character Roster",
            "2 units",
            "Add",
            "Delete",
            ["Profile & Stats", "Inventory", "Skills"],
        ),
        (
            "ja-JP",
            "ユニット一覧",
            "2 ユニット",
            "追加",
            "削除",
            ["基本情報・能力", "所持品", "スキル"],
        ),
    ] {
        let directory = tempfile::tempdir().map_err(|error| error.to_string())?;
        let saves = directory.path().join("saves");
        std::fs::create_dir(&saves).map_err(|error| error.to_string())?;
        std::fs::write(saves.join("Auto"), support::synthetic_save_bytes())
            .map_err(|error| error.to_string())?;
        let placement = WindowPlacement::new(
            WindowMode::Normal,
            Bounds::new(
                Point::new(px(40.0), px(50.0)),
                Size::new(px(1226.0), px(740.0)),
            ),
        );
        let config = AppConfig {
            last_game_folder: Some(saves),
            current_language: Some(locale.to_owned()),
            theme_mode: Some("dark".to_owned()),
            window_placement: Some(placement),
            ..AppConfig::default()
        };
        std::fs::write(
            directory.path().join("config.json"),
            serde_json::to_vec(&config).map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
        let app_dir: SharedString = directory.path().to_string_lossy().into_owned().into();
        let mut app = Headless::start(EngineConfig {
            viewport: Size::new(px(1180.0), px(740.0)),
            environment: Environment {
                os: Os::MacOs,
                idiom: Idiom::Desktop,
                ..Environment::default()
            },
            ..EngineConfig::new(Root::new::<FefwSaveEditorApp>(move || {
                FefwSaveEditorAppProps {
                    app_dir: Some(app_dir.clone()).into(),
                    catalog_dir: None.into(),
                    ..Default::default()
                }
            }))
        })
        .map_err(|error| error.to_string())?;
        app.wait_for("id:roster-add")?;
        app.wait(Duration::from_millis(500))?;
        assert_eq!(
            app.window_state("main")?
                .expect("standalone window")
                .placement,
            placement
        );
        let selectors = [
            format!("text:{title}"),
            format!("text:{count}"),
            format!("id:roster-add >> role:button >> text:{add}"),
            format!("id:roster-delete >> role:button >> text:{delete}"),
            format!(
                "id:unit-section-tab-profile >> role:tab >> text:{}",
                tabs[0]
            ),
            format!(
                "id:unit-section-tab-inventory >> role:tab >> text:{}",
                tabs[1]
            ),
            format!("id:unit-section-tab-skills >> role:tab >> text:{}", tabs[2]),
        ];
        for selector in &selectors {
            assert_label(&app, selector)?;
        }
        app.set_viewport(Size::new(px(1227.0), px(740.0)))?;
        app.set_viewport(Size::new(px(1226.0), px(740.0)))?;
        let _ = app.settle();
        for selector in &selectors {
            assert_label(&app, selector)?;
        }
    }
    Ok(())
}
