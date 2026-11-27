//! Development gallery for the shared theme and editor controls.

use fefw_ui::theme::{self, ThemeMode, colors};
use fefw_ui::ui::{
    BadgeVariant, ButtonSize, ButtonVariant, NavPillVariant, choice_chip, icon_folder, icon_gear,
    icon_moon, icon_sun, nav_pill, search_input_box_fluid, text_input, ui_badge, ui_button,
    ui_button_with_icon, ui_selectable_row,
};
use nsh_core::element::desktop::window as desktop_window;
use nsh_core::prelude::*;

/// Starting appearance for the development gallery.
#[derive(Debug, Clone, PartialEq, Props)]
pub struct GalleryProps {
    /// The appearance demonstrated before an appearance control is pressed.
    pub appearance: String,
}

/// Shows the shared controls without opening a workspace or changing preferences.
#[component]
pub fn UiGalleryApp(props: GalleryProps, _cx: Scope<NoEvent>) -> impl IntoElement {
    desktop_window()
        .id("main")
        .title("FEFW shared UI gallery".to_owned())
        .default_size(window())
        .content(move || gallery_content(props.appearance.clone()))
}

fn gallery_content(initial_appearance: String) -> impl IntoElement {
    let appearance = signal(ThemeMode::from_config(&initial_appearance).unwrap_or_default());
    let draft = signal(String::new());
    let query = signal(String::new());
    let selected = signal(false);
    let presses = signal(0_u32);
    effect(move || theme::apply_theme(appearance.get()));

    view()
        .flex_1()
        .min_w(px(0.0))
        .p_4()
        .gap_4()
        .bg(move || theme::semantic("background"))
        .text_color(move || theme::semantic("foreground"))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    text("Theme and controls")
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(
                    text(move || {
                        if dark() {
                            "Theme: dark"
                        } else {
                            "Theme: light"
                        }
                    })
                    .text_sm(),
                ),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(ui_button_with_icon(
                    icon_sun(16.0),
                    "Light",
                    ButtonVariant::Secondary,
                    ButtonSize::Md,
                    move || appearance.set(ThemeMode::Light),
                ))
                .child(ui_button_with_icon(
                    icon_moon(16.0),
                    "Dark",
                    ButtonVariant::Secondary,
                    ButtonSize::Md,
                    move || appearance.set(ThemeMode::Dark),
                ))
                .child(ui_button(
                    "System",
                    ButtonVariant::Secondary,
                    ButtonSize::Md,
                    move || appearance.set(ThemeMode::System),
                )),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(swatch("Canvas", || theme::semantic("background")))
                .child(swatch("Sidebar", || theme::semantic("sidebar")))
                .child(swatch("Card", || theme::semantic("card")))
                .child(swatch("Popover", || theme::semantic("popover"))),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(
                    view()
                        .test_id("theme-muted-swatch")
                        .flex_1()
                        .p_3()
                        .rounded_md()
                        .bg(move || theme::semantic("muted"))
                        .child(text("Token binding").text_sm()),
                )
                .child(
                    view()
                        .test_id("class-muted-swatch")
                        .flex_1()
                        .p_3()
                        .rounded_md()
                        .app_class(Some(SharedString::from("bg-muted")))
                        .child(text("Token utility class").text_sm()),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(ui_button(
                    "Save changes",
                    ButtonVariant::Primary,
                    ButtonSize::Md,
                    move || presses.update(|count| *count += 1),
                ))
                .child(view().test_id("gallery-ghost").child(ui_button(
                    "Ghost action",
                    ButtonVariant::Ghost,
                    ButtonSize::Md,
                    || {},
                )))
                .child(ui_button_with_icon(
                    icon_folder(16.0),
                    "Open folder",
                    ButtonVariant::Secondary,
                    ButtonSize::Md,
                    || {},
                ))
                .child(ui_button_with_icon(
                    icon_gear(16.0),
                    "Settings",
                    ButtonVariant::Ghost,
                    ButtonSize::Md,
                    || {},
                ))
                .child(
                    view().test_id("gallery-disabled").child(
                        ui_button("Disabled", ButtonVariant::Primary, ButtonSize::Md, || {})
                            .disabled(true),
                    ),
                ),
        )
        .child(text(move || format!("Save actions: {}", presses.get())).text_sm())
        .child(
            view()
                .flex_col()
                .gap_3()
                .w_full()
                .child(
                    text_input("Draft", "Type to check retained input", draft)
                        .test_id("gallery-draft")
                        .w_full(),
                )
                .child(
                    view()
                        .w_full()
                        .child(search_input_box_fluid("Search", "Search", query, false)),
                ),
        )
        .child(ui_selectable_row(
            move || selected.get(),
            SharedString::from("Select sample record"),
            move || selected.update(|value| *value = !*value),
            text("Sample record").text_sm(),
        ))
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(ui_badge("Saved", BadgeVariant::Success))
                .child(ui_badge("Read-only", BadgeVariant::Info))
                .child(ui_badge("Quantity anomaly", BadgeVariant::Warning))
                .child(ui_badge("Write failed", BadgeVariant::Danger)),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(choice_chip(
                    "Mode option",
                    || false,
                    colors::BG_BTN_ACTIVE,
                    || {},
                ))
                .child(nav_pill(
                    || false,
                    NavPillVariant::Surface,
                    false,
                    text("Surface tab")
                        .text_sm()
                        .text_color(move || theme::semantic("foreground")),
                    || {},
                )),
        )
}

fn swatch(label: &'static str, surface: impl Fn() -> AdaptiveColor + 'static) -> impl IntoElement {
    view()
        .flex_1()
        .p_3()
        .rounded_md()
        .border_1()
        .border_color(move || theme::semantic("border"))
        .bg(surface)
        .child(text(label).text_sm())
}

#[cfg(not(test))]
fn main() -> impl std::process::Termination {
    #[cfg(target_os = "linux")]
    use nsh_platform_linux::{AppOptions, AppSource, Root, run_app};
    #[cfg(target_os = "macos")]
    use nsh_platform_macos::{AppOptions, AppSource, Root, run_app};
    #[cfg(target_os = "windows")]
    use nsh_platform_windows::{AppOptions, AppSource, Root, run_app};

    let appearance = if std::env::args().any(|argument| argument == "--dark") {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    let root = Root::new::<UiGalleryApp>(move || GalleryProps {
        appearance: appearance.config_value().to_owned(),
    });
    run_app(
        AppSource::Rust(root),
        AppOptions {
            title: "FEFW shared UI gallery".to_owned(),
            app_id: "io.github.fefw-save-editor.ui-gallery".to_owned(),
            size: (1000, 720),
            ..Default::default()
        },
    )
}
