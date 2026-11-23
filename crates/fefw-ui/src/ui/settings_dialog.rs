//! Native preference Selects using the shared workbench theme and controls.

use nsh_core::platform::Os;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::{ThemeMode, colors, layout};

use super::dialog::editor_dialog;
use super::icons::{icon_chevron_down, icon_close};
use super::language_switcher::AVAILABLE_LOCALES;
use super::theme_switcher::AVAILABLE_THEMES;
use super::{
    ButtonSize, ButtonVariant, SelectItem, ui_button, ui_icon_button, workspace_slot_select,
};

/// Canonical repository URL for the project.
pub const GITHUB_REPO_URL: &str = "https://github.com/onenewcode/fefw-save-editor";

/// Renders native preferences while the application retains its theme, language and drafts.
pub fn render_settings_dialog(
    is_open: Signal<bool>,
    state: Stored<AppState>,
    lang_signal: Signal<String>,
    theme_signal: Signal<ThemeMode>,
) -> impl IntoElement {
    let close_button = element_ref();
    let feedback_rev = signal(0_u64);
    let repository_label = localized_label(lang_signal, state, "settings.github");
    when(
        move || is_open.get(),
        move || {
            editor_dialog(
                localized_label(lang_signal, state, "settings.title"),
                move || is_open.set(false),
            )
            .close_on_backdrop_press(true)
            .on_open(move |_: &()| close_button.focus())
            .child(
                view()
                    .test_id("settings-panel")
                    .w_full()
                    .max_w(px(layout::PREFERENCES_WIDTH))
                    .p_6()
                    .gap_4()
                    .rounded(move || px(nsh_base::theme().number("radius-overlay").unwrap_or(10.0)))
                    .border_1()
                    .border_color(colors::BORDER_DEFAULT)
                    .bg(colors::BG_CARD)
                    .text_color(colors::TEXT_PRIMARY)
                    .child(
                        view()
                            .flex_row()
                            .items_start()
                            .gap_4()
                            .child(
                                view()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .gap_1()
                                    .child(
                                        text(localized_label(lang_signal, state, "settings.title"))
                                            .text_lg()
                                            .font_weight(FontWeight::SEMIBOLD),
                                    )
                                    .child(
                                        text(move || {
                                            let _ = feedback_rev.get();
                                            let _ = lang_signal.get();
                                            state.with(|s| {
                                                s.t(if s.config_save_error.is_some() {
                                                    "settings.session_description"
                                                } else {
                                                    "settings.description"
                                                })
                                            })
                                        })
                                        .text_xs()
                                        .text_color(colors::TEXT_MUTED),
                                    ),
                            )
                            .child(
                                ui_icon_button(
                                    localized_label(lang_signal, state, "settings.close_dialog"),
                                    icon_close(16.0),
                                    move || is_open.set(false),
                                )
                                .test_id("settings-close")
                                .element_ref(&close_button),
                            ),
                    )
                    .child(render_appearance(
                        theme_signal,
                        lang_signal,
                        state,
                        feedback_rev,
                    ))
                    .child(render_language(lang_signal, state, feedback_rev))
                    .child(config_save_feedback(lang_signal, state, feedback_rev))
                    .child(
                        view()
                            .test_id("settings-footer")
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_3()
                            .pt_4()
                            .border_t_1()
                            .border_color(colors::BORDER_SUBTLE)
                            .child(
                                text(build_metadata())
                                    .text_xs()
                                    .text_color(colors::TEXT_MUTED)
                                    .flex_1(),
                            )
                            .child(
                                nsh_base::link()
                                    .href(Some(SharedString::from(GITHUB_REPO_URL)))
                                    .accessibility_label(move || Some(repository_label().into()))
                                    .p_1()
                                    .rounded_sm()
                                    .text_color(colors::TEXT_MUTED)
                                    .hover(|s| s.bg(colors::BG_BTN_GHOST_HOVER))
                                    .active(|s| s.bg(colors::BG_BTN_GHOST_ACTIVE))
                                    .focus_visible(|s| {
                                        s.outline(px(2.0)).outline_color(colors::BORDER_FOCUS)
                                    })
                                    .child(text("GitHub").text_xs().underline()),
                            ),
                    ),
            )
        },
    )
}

fn render_appearance(
    theme_signal: Signal<ThemeMode>,
    lang_signal: Signal<String>,
    state: Stored<AppState>,
    feedback_rev: Signal<u64>,
) -> impl IntoElement {
    let label = localized_label(lang_signal, state, "settings.appearance");
    let option_label = move |mode| {
        let key = AVAILABLE_THEMES
            .iter()
            .find(|(candidate, _)| *candidate == mode)
            .map_or("theme.system", |(_, key)| *key);
        localized_label(lang_signal, state, key)()
    };
    setting_row(
        "settings-appearance",
        label,
        workspace_slot_select(
            move || Some(label().into()),
            move || {
                let _ = lang_signal.get();
                AVAILABLE_THEMES
                    .iter()
                    .map(|(mode, key)| {
                        SelectItem::new(mode.config_value(), state.with(|s| s.t(key)))
                    })
                    .collect()
            },
            move || Some(theme_signal.get().config_value().into()),
            select_content(move || option_label(theme_signal.get())),
            || false,
            move |value| {
                if let Some(mode) = value
                    .as_ref()
                    .and_then(|value| ThemeMode::from_config(value.as_str()))
                    && theme_signal.get_untracked() != mode
                {
                    theme_signal.set(mode);
                    state.with(|s| s.set_theme_mode(mode));
                    feedback_rev.update(|revision| *revision = revision.wrapping_add(1));
                }
            },
        ),
    )
}

fn render_language(
    lang_signal: Signal<String>,
    state: Stored<AppState>,
    feedback_rev: Signal<u64>,
) -> impl IntoElement {
    let label = localized_label(lang_signal, state, "settings.language");
    view()
        .gap_2()
        .child(setting_row(
            "settings-language",
            label,
            workspace_slot_select(
                move || Some(label().into()),
                || {
                    AVAILABLE_LOCALES
                        .iter()
                        .map(|(code, name)| SelectItem::new(*code, *name))
                        .collect()
                },
                move || Some(lang_signal.get().into()),
                select_content(move || {
                    let language = lang_signal.get();
                    AVAILABLE_LOCALES
                        .iter()
                        .find(|(code, _)| *code == language)
                        .map_or_else(
                            || SharedString::from(language),
                            |(_, name)| SharedString::from(*name),
                        )
                }),
                || false,
                move |value| {
                    if let Some(code) = value.as_ref()
                        && lang_signal.get_untracked() != code.as_str()
                    {
                        if state.with(|s| s.set_app_language(code.as_str())).is_ok() {
                            lang_signal.set(code.to_string());
                        }
                        feedback_rev.update(|revision| *revision = revision.wrapping_add(1));
                    }
                },
            ),
        ))
        .child(when(
            move || {
                let _ = feedback_rev.get();
                state.with(|s| s.language_pair_error.is_some())
            },
            move || {
                view().role(AccessibilityRole::Alert).child(
                    text(move || {
                        let _ = feedback_rev.get();
                        let _ = lang_signal.get();
                        state.with(|s| s.language_pair_error.clone().unwrap_or_default())
                    })
                    .text_xs()
                    .text_color(colors::STATUS_ERROR),
                )
            },
        ))
}

fn setting_row(
    id: &'static str,
    label: impl IntoReactive<SharedString> + 'static,
    control: impl IntoElement,
) -> View {
    view()
        .flex_row()
        .items_center()
        .gap_4()
        .style_when(move || font_scale() > 1.2, |s| s.flex_col().items_stretch())
        .child(
            text(label)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .flex_1(),
        )
        .child(
            view()
                .test_id(id)
                .w(px(layout::PREFERENCES_SELECT_WIDTH))
                .flex_none()
                .style_when(move || font_scale() > 1.2, |s| s.w_full())
                .child(control),
        )
}

fn select_content(label: impl IntoReactive<SharedString> + 'static) -> View {
    view()
        .flex_row()
        .items_center()
        .w_full()
        .gap_2()
        .child(text(label).text_sm().flex_1().min_w(px(0.0)))
        .child(icon_chevron_down(14.0))
}

fn config_save_feedback(
    lang_signal: Signal<String>,
    state: Stored<AppState>,
    feedback_rev: Signal<u64>,
) -> impl IntoElement {
    when(
        move || {
            let _ = feedback_rev.get();
            state.with(|s| s.config_save_error.is_some())
        },
        move || {
            view()
                .test_id("settings-save-error")
                .role(AccessibilityRole::Alert)
                .gap_3()
                .child(
                    text(localized_label(
                        lang_signal,
                        state,
                        "settings.config_save_session_only",
                    ))
                    .text_sm()
                    .text_color(colors::STATUS_WARNING),
                )
                .child(
                    text(move || {
                        let _ = feedback_rev.get();
                        state.with(|s| s.config_save_error.clone().unwrap_or_default())
                    })
                    .text_xs()
                    .text_color(colors::TEXT_MUTED),
                )
                .child(view().flex_row().child(ui_button(
                    localized_label(lang_signal, state, "settings.retry_save"),
                    ButtonVariant::Secondary,
                    ButtonSize::Md,
                    move || {
                        let _ = state.with(|s| s.save_config());
                        feedback_rev.update(|revision| *revision = revision.wrapping_add(1));
                    },
                )))
        },
    )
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

/// Formats the compiled application version and native runtime platform without hard-coded metadata.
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
