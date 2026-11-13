//! Static SVG Icon Assets for FEFW Save Editor.
//!
//! Follows NSH Design Guides & Impeccable Design Standards:
//! - 100% Vector SVG static assets (no unicode emojis)
//! - Clean declarative macro loader (`define_svg_icons!`) eliminating repetitive boilerplate
//! - Inherits `currentColor` for harmonious theme adaptation
//! - Crisp pixel-aligned rendering across light and dark appearances

use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;

/// Macro to declare static SVG icon loader functions with zero boilerplate.
macro_rules! define_svg_icons {
    ($(($name:ident, $file:literal)),* $(,)?) => {
        $(
            pub fn $name(size: f32) -> impl IntoElement {
                view()
                    .w(px(size))
                    .h(px(size))
                    .items_center()
                    .justify_center()
                    .child(
                        svg(ImageSrc::svg_markup(include_str!(concat!("../../assets/icons/", $file))))
                            .w(px(size))
                            .h(px(size)),
                    )
            }
        )*
    };
}

define_svg_icons! {
    (icon_gear, "gear.svg"),
    (icon_folder, "folder.svg"),
    (icon_swords, "swords.svg"),
    (icon_monitor, "monitor.svg"),
    (icon_sun, "sun.svg"),
    (icon_moon, "moon.svg"),
    (icon_shield, "shield.svg"),
}

/// Returns the platform-appropriate shortcut hint string.
/// On macOS: `⌘1`, `⌘O`, `⌘S`, etc.
/// On Windows and Linux: `Ctrl+1`, `Ctrl+O`, `Ctrl+S`, etc.
pub fn platform_shortcut_hint(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("⌘{key}")
    } else {
        format!("Ctrl+{key}")
    }
}
