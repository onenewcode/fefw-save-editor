//! Theme registration, retained controls and resolved native state contracts.

#[path = "../examples/ui_gallery.rs"]
mod gallery;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fefw_ui::theme::{ThemeMode, colors};
use nsh_core::platform::{ColorScheme, Idiom, Os};
use nsh_core::{Color, MountItem, NodeId, ViewStyle, geometry::Size, prelude::px, tailwind::state};
use nsh_engine::{EngineConfig, Environment, Root};
use nsh_testing::Headless;

type RenderedStyles = Arc<Mutex<HashMap<NodeId, ViewStyle>>>;

fn start(appearance: ThemeMode) -> (Headless, RenderedStyles) {
    start_at(appearance, 1000.0, 720.0)
}

fn start_at(appearance: ThemeMode, width: f32, height: f32) -> (Headless, RenderedStyles) {
    let mut app = Headless::start(EngineConfig {
        viewport: Size::new(px(width), px(height)),
        environment: Environment {
            os: Os::MacOs,
            idiom: Idiom::Desktop,
            color_scheme: ColorScheme::Light,
            reduce_motion: true,
            ..Environment::default()
        },
        ..EngineConfig::new(Root::new::<gallery::UiGalleryApp>(move || {
            gallery::GalleryProps {
                appearance: appearance.config_value().to_owned(),
            }
        }))
    })
    .expect("the foundation gallery starts");
    let styles = RenderedStyles::default();
    let observed = Arc::clone(&styles);
    app.observe(move |_, batch| {
        let mut styles = observed.lock().expect("rendered style lock poisoned");
        for item in &batch.items {
            match item {
                MountItem::ViewStyle { id, style } => {
                    styles.insert(*id, (**style).clone());
                }
                MountItem::Delete { id } => {
                    styles.remove(id);
                }
                _ => {}
            }
        }
    });
    (app, styles)
}

fn node_id(app: &Headless, test_id: &str) -> NodeId {
    app.screen()
        .layout_nodes()
        .into_iter()
        .find(|node| node.test_id.as_deref() == Some(test_id))
        .unwrap_or_else(|| panic!("gallery node {test_id} is mounted"))
        .id
}

fn control_id(app: &Headless, test_id: &str) -> NodeId {
    let parent = node_id(app, test_id);
    app.screen()
        .layout_nodes()
        .into_iter()
        .find(|node| node.parent == parent)
        .unwrap_or_else(|| panic!("gallery control {test_id} has a native root"))
        .id
}

fn rendered_style(styles: &RenderedStyles, node: NodeId) -> ViewStyle {
    styles
        .lock()
        .expect("rendered style lock poisoned")
        .get(&node)
        .unwrap_or_else(|| panic!("node {node:?} has a native style"))
        .clone()
}

fn background(styles: &RenderedStyles, node: NodeId) -> Color {
    rendered_style(styles, node).background_color
}

fn wait_for_background(
    app: &mut Headless,
    styles: &RenderedStyles,
    node: NodeId,
    expected: Color,
) -> Result<(), String> {
    app.wait_until(
        "the native background updates",
        Duration::from_secs(2),
        |_| background(styles, node) == expected,
    )
    .map_err(|error| {
        format!(
            "{error}; node {node:?} expected {expected:?}, got {:?}",
            background(styles, node)
        )
    })
}

#[test]
fn theme_bindings_and_utility_classes_share_the_palette_and_keep_controls() -> Result<(), String> {
    let (mut app, styles) = start(ThemeMode::Light);
    app.wait_for("Theme: light")?;
    let binding = node_id(&app, "theme-muted-swatch");
    let utility = node_id(&app, "class-muted-swatch");
    let input = node_id(&app, "gallery-draft");
    let ghost = control_id(&app, "gallery-ghost");

    app.type_text("id:gallery-draft", "Retained draft")?;
    for (trigger, expected, appearance) in [
        ("Light", colors::BG_CONTROL_TRACK.light, "Theme: light"),
        ("Dark", colors::BG_CONTROL_TRACK.dark, "Theme: dark"),
        ("Light", colors::BG_CONTROL_TRACK.light, "Theme: light"),
    ] {
        app.press(trigger)?;
        app.wait_for(appearance)?;
        let expected = Color::from(expected);
        wait_for_background(&mut app, &styles, binding, expected)?;
        wait_for_background(&mut app, &styles, utility, expected)?;
        assert_eq!(
            node_id(&app, "gallery-draft"),
            input,
            "appearance preserves input identity"
        );
        assert_eq!(
            control_id(&app, "gallery-ghost"),
            ghost,
            "appearance preserves button identity"
        );
        assert_eq!(
            app.screen().input_text("id:gallery-draft")?,
            Some("Retained draft")
        );
    }
    Ok(())
}

#[test]
fn system_appearance_keeps_the_focused_draft_while_forced_appearance_stays_fixed()
-> Result<(), String> {
    let (mut app, styles) = start(ThemeMode::System);
    app.wait_for("Theme: light")?;
    assert_eq!(app.window_ids()?, ["main"]);
    let initial_bounds = app.window_state("main")?.expect("gallery window").bounds;
    let binding = node_id(&app, "theme-muted-swatch");
    let input = node_id(&app, "gallery-draft");
    app.type_text("id:gallery-draft", "Draft")?;
    app.set_environment("system switches to dark", |environment| {
        environment.color_scheme = ColorScheme::Dark
    })?;
    app.wait_for("Theme: dark")?;
    app.press_key("x")?;
    assert_eq!(app.screen().input_text("id:gallery-draft")?, Some("Draftx"));
    assert_eq!(node_id(&app, "gallery-draft"), input);
    assert_eq!(
        app.window_state("main")?.expect("gallery window").bounds,
        initial_bounds
    );
    wait_for_background(
        &mut app,
        &styles,
        binding,
        Color::from(colors::BG_CONTROL_TRACK.dark),
    )?;

    app.press("Light")?;
    app.wait_for("Theme: light")?;
    app.set_environment("system changes under a forced appearance", |environment| {
        environment.color_scheme = ColorScheme::Dark
    })?;
    wait_for_background(
        &mut app,
        &styles,
        binding,
        Color::from(colors::BG_CONTROL_TRACK.light),
    )?;
    assert!(app.screen().shows("Theme: light"));
    assert_eq!(app.window_ids()?, ["main"]);
    assert_eq!(
        app.window_state("main")?.expect("gallery window").bounds,
        initial_bounds
    );
    Ok(())
}

#[test]
fn ghost_and_selectable_row_expose_distinct_native_interaction_states() -> Result<(), String> {
    for appearance in [ThemeMode::Light, ThemeMode::Dark] {
        let (mut app, styles) = start(appearance);
        app.wait_for("Ghost action")?;
        let ghost = control_id(&app, "gallery-ghost");
        assert_eq!(
            background(&styles, ghost),
            Color::TRANSPARENT,
            "{appearance:?} ghost rests transparent"
        );
        app.hover("text:Ghost action")?;
        let hovered = background(&styles, ghost);
        assert_ne!(hovered, Color::TRANSPARENT);
        app.engine()
            .control()
            .set_states(ghost, state::PRESSED | state::HOVERED);
        app.wait_until(
            "ghost pressed wash is stronger",
            Duration::from_secs(2),
            |_| background(&styles, ghost) != hovered,
        )?;
        assert!(
            rendered_style(&styles, ghost).transform.is_identity(),
            "reduced motion removes press scaling"
        );

        let disabled = control_id(&app, "gallery-disabled");
        let disabled_style = rendered_style(&styles, disabled);
        app.hover("text:Disabled")?;
        assert_eq!(
            rendered_style(&styles, disabled),
            disabled_style,
            "disabled controls ignore hover"
        );

        let row = app
            .screen()
            .press_target("label:Select sample record")?
            .expect("the sample row is pressable");
        app.engine().control().set_states(ghost, 0);
        app.hover("label:Select sample record")?;
        let row_hovered = background(&styles, row);
        app.engine()
            .control()
            .set_states(row, state::PRESSED | state::HOVERED);
        app.wait_until(
            "row pressed wash is stronger",
            Duration::from_secs(2),
            |_| background(&styles, row) != row_hovered,
        )?;
        app.engine().control().set_states(row, 0);
        app.press("label:Select sample record")?;
        assert!(app.screen().selected("label:Select sample record")?);
        app.hover("text:Theme and controls")?;
        app.hover("label:Select sample record")?;
        let selected_surface = match appearance {
            ThemeMode::Dark => colors::BG_SELECTION.dark,
            _ => colors::BG_SELECTION.light,
        };
        wait_for_background(&mut app, &styles, row, Color::from(selected_surface))?;
        app.press("label:Select sample record")?;
        assert!(!app.screen().selected("label:Select sample record")?);
        app.hover("text:Theme and controls")?;
        app.hover("label:Select sample record")?;
        wait_for_background(&mut app, &styles, row, row_hovered)?;
    }
    Ok(())
}

#[test]
fn changing_reduced_motion_updates_an_already_pressed_control() -> Result<(), String> {
    let (mut app, styles) = start(ThemeMode::Light);
    app.wait_for("Ghost action")?;
    let ghost = control_id(&app, "gallery-ghost");
    app.engine().control().set_states(ghost, state::PRESSED);
    wait_for_background(
        &mut app,
        &styles,
        ghost,
        Color::from(colors::BG_BTN_GHOST_ACTIVE.light),
    )?;
    assert!(rendered_style(&styles, ghost).transform.is_identity());

    app.set_environment("motion is enabled", |environment| {
        environment.reduce_motion = false
    })?;
    app.wait_until(
        "press scaling becomes enabled",
        Duration::from_secs(2),
        |_| !rendered_style(&styles, ghost).transform.is_identity(),
    )?;
    app.set_environment("motion is reduced again", |environment| {
        environment.reduce_motion = true
    })?;
    app.wait_until(
        "press scaling stops immediately",
        Duration::from_secs(2),
        |_| rendered_style(&styles, ghost).transform.is_identity(),
    )?;
    Ok(())
}

fn contrast(first: Color, second: Color) -> f64 {
    let luminance = |color: Color| {
        [24, 16, 8]
            .into_iter()
            .zip([0.2126, 0.7152, 0.0722])
            .map(|(shift, weight)| {
                let channel = f64::from((color.0 >> shift) & 0xff) / 255.0;
                let linear = if channel <= 0.04045 {
                    channel / 12.92
                } else {
                    ((channel + 0.055) / 1.055).powf(2.4)
                };
                linear * weight
            })
            .sum::<f64>()
    };
    let first = luminance(first);
    let second = luminance(second);
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

#[test]
fn neutral_choices_keep_aaa_text_contrast_while_pressed() -> Result<(), String> {
    for appearance in [ThemeMode::Light, ThemeMode::Dark] {
        let (mut app, styles) = start(appearance);
        app.wait_for("Mode option")?;
        let pressed_surface = Color::from(match appearance {
            ThemeMode::Dark => colors::BG_BTN_SECONDARY_ACTIVE.dark,
            _ => colors::BG_BTN_SECONDARY_ACTIVE.light,
        });
        for selector in ["text:Mode option", "text:Surface tab"] {
            let control = app
                .screen()
                .press_target(selector)?
                .expect("the choice is pressable");
            app.engine().control().set_states(control, state::PRESSED);
            wait_for_background(&mut app, &styles, control, pressed_surface)?;
            let text_color = app.screen().span_style(selector)?.color;
            let ratio = contrast(text_color, background(&styles, control));
            assert!(
                ratio >= 7.0,
                "{appearance:?} {selector} pressed contrast is {ratio:.2}:1"
            );
            app.engine().control().set_states(control, 0);
        }
    }
    Ok(())
}

#[test]
fn command_labels_remain_readable_inside_dense_control_bounds() -> Result<(), String> {
    for appearance in [ThemeMode::Light, ThemeMode::Dark] {
        let (mut app, _) = start_at(appearance, 800.0, 600.0);
        app.wait_for("Ghost action")?;
        for selector in ["text:Ghost action", "text:Mode option"] {
            assert_eq!(
                app.screen().span_style(selector)?.font_size,
                px(14.0),
                "primary command labels use the readable desktop text size"
            );
            let control = app
                .screen()
                .press_target(selector)?
                .expect("the command is pressable");
            let nodes = app.screen().layout_nodes();
            let bounds = nodes
                .iter()
                .find(|node| node.id == control)
                .expect("the command has layout")
                .bounds;
            assert!(
                bounds.size.height.0 >= 28.0 && bounds.size.height.0 <= 34.0,
                "readable commands fit a dense table row: {bounds:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn gallery_keeps_fields_inside_the_minimum_window() -> Result<(), String> {
    let (mut app, _styles) = start_at(ThemeMode::Light, 800.0, 600.0);
    app.wait_for("Theme and controls")?;
    let draft = app
        .screen()
        .layout_nodes()
        .into_iter()
        .find(|node| node.test_id.as_deref() == Some("gallery-draft"))
        .expect("the gallery draft is mounted");
    let search = app
        .screen()
        .layout_nodes()
        .into_iter()
        .find(|node| node.test_id.as_deref() == Some("search-input"))
        .expect("the gallery search is mounted");
    for (name, node) in [("draft", draft), ("search", search)] {
        assert!(
            node.bounds.size.width.0 >= 700.0,
            "{name} fills the minimum window, got {}pt",
            node.bounds.size.width.0
        );
        assert!(
            node.bounds.origin.x.0 >= 0.0
                && node.bounds.origin.x.0 + node.bounds.size.width.0 <= 800.5,
            "{name} stays inside the minimum window: {:?}",
            node.bounds
        );
    }
    Ok(())
}
