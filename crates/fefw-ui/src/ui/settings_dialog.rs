//! Dedicated application settings dialog (Appearance, Language, About).
//!
//! Follows NSH Design Guides:
//! - Centered high-contrast modal backdrop
//! - Unified segmented controls for Appearance and Internationalization
//! - Zero misuse of focus ring (`BORDER_FOCUS`) for selection states
//! - Immediate reactive feedback when changing themes or locales
//! - Clean SVG static assets (no unicode emojis)
//! - Safe dismiss via Close button (✕) or Done action

use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::{ThemeMode, colors};
use crate::ui::icons::{icon_gear, icon_monitor, icon_moon, icon_shield, icon_sun};
use crate::ui::language_switcher::AVAILABLE_LOCALES;
use crate::ui::theme_switcher::AVAILABLE_THEMES;
use crate::ui::{ButtonSize, ButtonVariant, segmented_container, segmented_item, ui_button};

/// Canonical repository URL for the project.
pub const GITHUB_REPO_URL: &str = "https://github.com/onenewcode/fefw-save-editor";

/// Renders the modal settings dialog over the application viewport.
pub fn render_settings_dialog(
    is_open: Signal<bool>,
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    lang_signal: Signal<String>,
    theme_signal: Signal<ThemeMode>,
) -> impl IntoElement {
    let close_button = element_ref();
    when(
        move || is_open.get(),
        move || {
            // The app-level Escape hook consumes Escape for numeric drafts, so bind the
            // dialog's own newer Escape and disable the native default (one close path).
            on_key_with(
                "escape",
                KeyOptions {
                    when: When::Always,
                    pass_through: false,
                    ..KeyOptions::default()
                },
                move |_| is_open.set(false),
            );
            nsh_base::dialog()
                .label(move || state.with(|s| s.t("settings.title")))
                .close_on_escape(false)
                .close_on_backdrop_press(true)
                .close_on_swipe(false)
                .on_cancel(move |_: &()| is_open.set(false))
                .on_open(move |_: &()| close_button.focus())
                .animation(|| {
                    if reduce_motion() {
                        ModalAnimation::None
                    } else {
                        ModalAnimation::Fade
                    }
                })
                .flex_1()
                .bg(colors::BACKDROP.opacity(0.65))
                .flex_col()
                .items_center()
                .justify_center()
                .p(px(16.0))
                .child(dynamic(move || {
                    let _ = lang_signal.get();
                    let _ = theme_signal.get();

                    let title_text = state.with(|s| s.t("settings.title"));
                    let close_dialog_lbl = state.with(|s| s.t("settings.close_dialog"));

                    view()
                        .flex_col()
                        .w(px(540.0))
                        .p(px(24.0))
                        .bg(colors::BG_CARD)
                        .rounded_lg()
                        .border(px(1.0))
                        .border_color(colors::BORDER_DEFAULT)
                        .gap(px(18.0))
                        // Header: Icon + Title + Badge + Close button
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(icon_gear(18.0))
                                        .child(
                                            text(title_text)
                                                .text_lg()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(colors::TEXT_HEADING),
                                        ),
                                )
                                .child(
                                    ui_button(
                                        "✕",
                                        ButtonVariant::Ghost,
                                        ButtonSize::Sm,
                                        move || {
                                            is_open.set(false);
                                        },
                                    )
                                    .accessibility_label(close_dialog_lbl.clone())
                                    .element_ref(&close_button),
                                ),
                        )
                        // Section 1: Appearance Theme
                        .child(render_appearance_section(theme_signal, state, status_text))
                        // Divider
                        .child(view().w_full().h(px(1.0)).bg(colors::BORDER_SUBTLE))
                        // Section 2: Language & Catalog
                        .child(render_language_section(lang_signal, state, status_text))
                        // Divider
                        .child(view().w_full().h(px(1.0)).bg(colors::BORDER_SUBTLE))
                        // Section 3: About Workbench & Safety
                        .child(render_about_section(state))
                        // Footer: Done Action
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .justify_end()
                                .child(ui_button(
                                    close_dialog_lbl,
                                    ButtonVariant::Primary,
                                    ButtonSize::Md,
                                    move || {
                                        is_open.set(false);
                                    },
                                )),
                        )
                }))
        },
    )
}

fn render_appearance_section(
    theme_signal: Signal<ThemeMode>,
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
    let mut options_row = segmented_container();

    for &(mode, label_key) in &AVAILABLE_THEMES {
        let is_selected = move || theme_signal.get() == mode;

        let icon_el = match mode {
            ThemeMode::System => icon_monitor(14.0).into_elements(),
            ThemeMode::Light => icon_sun(14.0).into_elements(),
            ThemeMode::Dark => icon_moon(14.0).into_elements(),
        };

        let label_text = state.with(|s| s.t(label_key));

        options_row = options_row.child(segmented_item(
            is_selected,
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(icon_el)
                .child(
                    text(label_text)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .number_of_lines(1u32)
                        .text_color(move || {
                            if is_selected() {
                                colors::TEXT_HEADING
                            } else {
                                colors::TEXT_SECONDARY
                            }
                        }),
                ),
            move || {
                if theme_signal.get() != mode {
                    theme_signal.set(mode);
                    let status = state.with(|s| {
                        s.set_theme_mode(mode);
                        s.status_message.clone()
                    });
                    status_text.set(status);
                }
            },
        ));
    }

    let appearance_lbl = state.with(|s| s.t("settings.appearance"));
    let appearance_desc = state.with(|s| s.t("settings.appearance_desc"));

    view()
        .flex_col()
        .gap(px(8.0))
        .child(
            view()
                .flex_col()
                .gap(px(2.0))
                .child(
                    text(appearance_lbl)
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_PRIMARY),
                )
                .child(
                    text(appearance_desc)
                        .text_xs()
                        .text_color(colors::TEXT_MUTED),
                ),
        )
        .child(options_row)
}

fn render_language_section(
    lang_signal: Signal<String>,
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
) -> impl IntoElement {
    let mut options_row = segmented_container();

    for &(code, code_badge, label_key) in &AVAILABLE_LOCALES {
        let is_selected = move || lang_signal.get() == code;
        let label = state.with(|s| s.t(label_key));

        options_row = options_row.child(segmented_item(
            is_selected,
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(
                    text(code_badge)
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(move || {
                            if is_selected() {
                                colors::TEXT_HEADING
                            } else {
                                colors::TEXT_MUTED
                            }
                        }),
                )
                .child(
                    text(label)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .number_of_lines(1u32)
                        .text_color(move || {
                            if is_selected() {
                                colors::TEXT_HEADING
                            } else {
                                colors::TEXT_SECONDARY
                            }
                        }),
                ),
            move || {
                if lang_signal.get() != code {
                    let (changed, status) =
                        state.with(|s| (s.set_app_language(code), s.status_message.clone()));
                    status_text.set(status);
                    if changed {
                        lang_signal.set(code.to_string());
                    }
                }
            },
        ));
    }

    let lang_lbl = state.with(|s| s.t("settings.language"));
    let lang_desc = state.with(|s| s.t("settings.language_desc"));

    view()
        .flex_col()
        .gap(px(8.0))
        .child(
            view()
                .flex_col()
                .gap(px(2.0))
                .child(
                    text(lang_lbl)
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(colors::TEXT_PRIMARY),
                )
                .child(text(lang_desc).text_xs().text_color(colors::TEXT_MUTED)),
        )
        .child(options_row)
}

fn render_about_section(state: Stored<AppState>) -> impl IntoElement {
    let about_lbl = state.with(|s| s.t("settings.about"));
    let about_desc = state.with(|s| s.t("settings.about_details"));
    let github_lbl = state.with(|s| s.t("settings.github"));

    view()
        .flex_col()
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(icon_shield(14.0))
                        .child(
                            text(about_lbl)
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(colors::TEXT_PRIMARY),
                        ),
                )
                .child(ui_button(
                    github_lbl,
                    ButtonVariant::Secondary,
                    ButtonSize::Sm,
                    move || {
                        spawn(async move {
                            let _ = open_url(GITHUB_REPO_URL).await;
                        });
                    },
                )),
        )
        .child(text(about_desc).text_xs().text_color(colors::TEXT_MUTED))
}
