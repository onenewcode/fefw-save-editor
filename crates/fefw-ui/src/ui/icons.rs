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
                    .test_id(stringify!($name))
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
    (icon_chevron_down, "chevron-down.svg"),
    (icon_chevron_left, "chevron-left.svg"),
    (icon_chevron_right, "chevron-right.svg"),
    (icon_gear, "gear.svg"),
    (icon_folder, "folder.svg"),
    (icon_swords, "swords.svg"),
    (icon_users, "users.svg"),
    (icon_coins, "coins.svg"),
    (icon_monitor, "monitor.svg"),
    (icon_sun, "sun.svg"),
    (icon_moon, "moon.svg"),
    (icon_shield, "shield.svg"),
    (icon_close, "x.svg"),
    (icon_github, "github.svg"),
    (icon_external_link, "external-link.svg"),
    (icon_search, "search.svg"),
    (icon_check, "check.svg"),
    (icon_alert_triangle, "alert-triangle.svg"),
    (icon_info, "info.svg"),
    (icon_history, "clock.svg"),
    (icon_more, "more-horizontal.svg"),
}
