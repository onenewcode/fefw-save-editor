//! Dedicated application settings sheet (Appearance and Language).
//!
//! Follows NSH Design Guides:
//! - A compact preferences sheet, not a document: two label-left rows instead of prose
//!   sections, headings and dividers
//! - Filled segmented selection (the app's `BG_BTN_ACTIVE`), so the chosen option reads at
//!   rest in both appearances
//! - Build identity is a footer: crate version, runtime platform, and the marked GitHub action
//! - No Save or Done action: appearance and language apply immediately, so a redundant
//!   confirmation would add ceremony to an instant change; the header close, Escape and the
//!   backdrop dismiss
//! - SVG close icon, no text glyph standing in for an icon

use nsh_core::element::AdaptiveColor;
use nsh_core::keymap::When;
use nsh_core::platform::Os;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::{ThemeMode, colors};
use crate::ui::icons::{
    icon_close, icon_external_link, icon_gear, icon_github, icon_monitor, icon_moon, icon_sun,
};
use crate::ui::language_switcher::AVAILABLE_LOCALES;
use crate::ui::theme_switcher::AVAILABLE_THEMES;
use crate::ui::{
    ButtonSize, ButtonVariant, segmented_radio, segmented_radio_group, ui_button,
    ui_button_with_icon, ui_icon_button,
};

/// Canonical repository URL for the project.
pub const GITHUB_REPO_URL: &str = "https://github.com/onenewcode/fefw-save-editor";

/// Renders the compact settings sheet over the application viewport.
pub fn render_settings_dialog(
    is_open: Signal<bool>,
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    lang_signal: Signal<String>,
    theme_signal: Signal<ThemeMode>,
) -> impl IntoElement {
    let close_button = element_ref();
    let feedback_rev = signal(0u64);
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
                .label(localized_label(lang_signal, state, "settings.title"))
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
                .bg(colors::BACKDROP.opacity(0.72))
                .flex_col()
                .items_center()
                .justify_center()
                .p(px(16.0))
                .child({
                    let title_text = localized_label(lang_signal, state, "settings.title");
                    let close_lbl = localized_label(lang_signal, state, "settings.close_dialog");
                    let github_lbl = localized_label(lang_signal, state, "settings.github");

                    view()
                        .flex_col()
                        .w_full()
                        .max_w(px(480.0))
                        .p(px(24.0))
                        .bg(colors::BG_CARD)
                        .rounded_lg()
                        .border(px(1.0))
                        .border_color(colors::BORDER_SUBTLE)
                        .shadow_md()
                        .gap(px(20.0))
                        // Header: the sheet's name and its one dismissal affordance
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
                                        .child(
                                            view()
                                                .text_color(colors::TEXT_SECONDARY)
                                                .child(icon_gear(16.0)),
                                        )
                                        .child(
                                            text(title_text)
                                                .text_lg()
                                                .font_weight(FontWeight::BOLD)
                                                .text_color(colors::TEXT_HEADING),
                                        ),
                                )
                                .child(
                                    ui_icon_button(
                                        close_lbl,
                                        view()
                                            .text_color(colors::TEXT_SECONDARY)
                                            .child(icon_close(16.0)),
                                        move || {
                                            is_open.set(false);
                                        },
                                    )
                                    .element_ref(&close_button),
                                ),
                        )
                        // The two settings, as labeled rows: scan the label, act on the control
                        .child(
                            view()
                                .flex_col()
                                .gap(px(12.0))
                                .child(render_appearance_row(
                                    theme_signal,
                                    lang_signal,
                                    state,
                                    status_text,
                                    feedback_rev,
                                ))
                                .child(render_language_row(
                                    lang_signal,
                                    state,
                                    status_text,
                                    feedback_rev,
                                ))
                                .child(when(
                                    move || {
                                        let _ = feedback_rev.get();
                                        let _ = lang_signal.get();
                                        state.with(|s| s.config_save_error.is_some())
                                    },
                                    move || {
                                        let (msg, retry_lbl, err_detail) = state.with(|s| {
                                            (
                                                s.t("settings.config_save_session_only"),
                                                s.t("settings.retry_save"),
                                                s.config_save_error.clone().unwrap_or_default(),
                                            )
                                        });
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(8.0))
                                            .p(px(10.0))
                                            .rounded_md()
                                            .bg(colors::BG_CARD_SUBTLE)
                                            .border(px(1.0))
                                            .border_color(colors::STATUS_WARNING)
                                            .child(
                                                view()
                                                    .flex_1()
                                                    .flex_col()
                                                    .gap(px(2.0))
                                                    .child(
                                                        text(msg)
                                                            .text_xs()
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(colors::STATUS_WARNING),
                                                    )
                                                    .child(
                                                        text(err_detail)
                                                            .text_xs()
                                                            .text_color(colors::TEXT_MUTED),
                                                    ),
                                            )
                                            .child(ui_button(
                                                retry_lbl,
                                                ButtonVariant::Secondary,
                                                ButtonSize::Sm,
                                                move || {
                                                    let status = state.with(|s| {
                                                        let _ = s.save_config();
                                                        s.status_message.clone()
                                                    });
                                                    status_text.set(status);
                                                    feedback_rev.update(|v| *v = v.wrapping_add(1));
                                                },
                                            ))
                                    },
                                )),
                        )
                        // Footer: build identity on the reading edge, the one external action
                        // on the trailing edge
                        .child(
                            view().flex_col().gap(px(16.0)).child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(16.0))
                                    .child(
                                        text(build_metadata())
                                            .text_xs()
                                            .text_color(colors::TEXT_MUTED)
                                            .number_of_lines(1u32),
                                    )
                                    .child(
                                        ui_button_with_icon(
                                            view()
                                                .text_color(colors::TEXT_PRIMARY)
                                                .child(icon_github(16.0)),
                                            github_lbl,
                                            ButtonVariant::Secondary,
                                            ButtonSize::Md,
                                            move || {
                                                spawn(async move {
                                                    let _ = open_url(GITHUB_REPO_URL).await;
                                                });
                                            },
                                        )
                                        .child(
                                            view()
                                                .text_color(colors::TEXT_MUTED)
                                                .child(icon_external_link(13.0)),
                                        ),
                                    ),
                            ),
                        )
                })
        },
    )
}

/// The appearance row: a visible label and a radio group that applies the theme immediately.
fn render_appearance_row(
    theme_signal: Signal<ThemeMode>,
    lang_signal: Signal<String>,
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    feedback_rev: Signal<u64>,
) -> impl IntoElement {
    let mut options_row = segmented_radio_group();

    for &(mode, label_key) in &AVAILABLE_THEMES {
        let is_selected = move || theme_signal.get() == mode;

        let icon_el = match mode {
            ThemeMode::System => icon_monitor(14.0).into_elements(),
            ThemeMode::Light => icon_sun(14.0).into_elements(),
            ThemeMode::Dark => icon_moon(14.0).into_elements(),
        };

        let label_text = localized_label(lang_signal, state, label_key);
        let tint = segment_text_color(is_selected);

        options_row = options_row.child(segmented_radio(
            is_selected,
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(view().text_color(tint).child(icon_el))
                .child(
                    text(label_text)
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .number_of_lines(1u32)
                        .text_color(tint),
                ),
            move || {
                if theme_signal.get() != mode {
                    theme_signal.set(mode);
                    let status = state.with(|s| {
                        s.set_theme_mode(mode);
                        s.status_message.clone()
                    });
                    status_text.set(status);
                    feedback_rev.update(|v| *v = v.wrapping_add(1));
                }
            },
        ));
    }

    labeled_row(
        localized_label(lang_signal, state, "settings.appearance"),
        options_row,
    )
}

/// The language row: a visible label and a radio group that switches interface and data copy.
fn render_language_row(
    lang_signal: Signal<String>,
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    feedback_rev: Signal<u64>,
) -> impl IntoElement {
    let mut options_row = segmented_radio_group();

    for &(code, name) in &AVAILABLE_LOCALES {
        let is_selected = move || lang_signal.get() == code;

        options_row = options_row.child(segmented_radio(
            is_selected,
            text(name)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .number_of_lines(1u32)
                .text_color(segment_text_color(is_selected)),
            move || {
                if lang_signal.get() != code {
                    let (changed, status) =
                        state.with(|s| (s.set_app_language(code), s.status_message.clone()));
                    status_text.set(status);
                    feedback_rev.update(|v| *v = v.wrapping_add(1));
                    if changed {
                        lang_signal.set(code.to_string());
                    }
                }
            },
        ));
    }

    view()
        .flex_col()
        .gap(px(6.0))
        .child(labeled_row(
            localized_label(lang_signal, state, "settings.language"),
            options_row,
        ))
        .child(when(
            move || {
                let _ = feedback_rev.get();
                let _ = lang_signal.get();
                state.with(|s| s.language_pair_error.is_some())
            },
            move || {
                let err = state.with(|s| s.language_pair_error.clone().unwrap_or_default());
                text(err)
                    .text_xs()
                    .text_color(colors::STATUS_ERROR)
                    .pl(px(104.0))
            },
        ))
}

/// A settings row: label on the leading edge, control filling the rest, equal label column
/// so both rows align. NSH 0.5's RadioGroup has no label prop, so a named parent group
/// supplies the setting's context while the native group owns keyboard navigation.
fn labeled_row(
    label: impl Fn() -> String + Copy + 'static,
    control: nsh_base::RadioGroupElement,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .gap(px(16.0))
        .role(AccessibilityRole::Group)
        .label(label)
        .child(
            text(label)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(colors::TEXT_PRIMARY)
                .w(px(88.0))
                .number_of_lines(1u32),
        )
        .child(control.flex_1())
}

fn localized_label(
    lang_signal: Signal<String>,
    state: Stored<AppState>,
    key: &'static str,
) -> impl Fn() -> String + Copy {
    move || {
        let _ = lang_signal.get();
        state.with(|s| s.t(key))
    }
}

fn segment_text_color(
    is_selected: impl Fn() -> bool + 'static + Copy,
) -> impl Fn() -> AdaptiveColor + Copy + 'static {
    move || {
        if is_selected() {
            colors::TEXT_ON_PRIMARY
        } else {
            colors::TEXT_SECONDARY
        }
    }
}

/// The app version and the platform it is running on, e.g. `v0.1.0 · macOS 27.0 · Apple Silicon`.
///
/// The version comes from the crate, not a hand-maintained string; the OS version is NSH's
/// runtime environment and the architecture is the compiled target.
fn build_metadata() -> String {
    let (major, minor) = os_version();
    let platform = match os() {
        Os::MacOs => "macOS",
        Os::Ios => "iOS",
        Os::Android => "Android",
        Os::Windows => "Windows",
        Os::Linux => "Linux",
        Os::Web => "Web",
    };
    let architecture = match (os(), std::env::consts::ARCH) {
        (Os::MacOs, "aarch64") => "Apple Silicon",
        (Os::MacOs, "x86_64") => "Intel",
        (_, architecture) => architecture,
    };
    let version = env!("CARGO_PKG_VERSION");
    if major == 0 && minor == 0 {
        format!("v{version} · {platform} · {architecture}")
    } else {
        format!("v{version} · {platform} {major}.{minor} · {architecture}")
    }
}
