//! Native preferences using the shared workbench theme and controls.

use std::path::PathBuf;

use nsh_core::platform::Os;
use nsh_core::prelude::*;

use crate::state::AppState;
use crate::theme::{ThemeMode, colors, layout};

use super::dialog::editor_dialog;
use super::icons::{icon_chevron_down, icon_close};
use super::language_switcher::AVAILABLE_LOCALES;
use super::theme_switcher::AVAILABLE_THEMES;
use super::{
    ButtonSize, ButtonVariant, SegmentedRadioVariant, SelectItem, segmented_radio_group,
    segmented_radio_with_variant, ui_button, ui_icon_button, workspace_slot_select,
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
                scroll()
                    .test_id("settings-panel")
                    .w_full()
                    .max_w(px(layout::PREFERENCES_WIDTH))
                    .max_h(px(568.0))
                    .min_h(px(0.0))
                    .p(move || panel_padding(font_scale()))
                    .rounded(move || px(nsh_base::theme().number("radius-overlay").unwrap_or(10.0)))
                    .border_1()
                    .border_color(colors::BORDER_DEFAULT)
                    .bg(colors::BG_CARD)
                    .text_color(colors::TEXT_PRIMARY)
                    .child(
                        view().w_full().min_w(px(0.0)).flex_col().child(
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
                                            text(localized_label(
                                                lang_signal,
                                                state,
                                                "settings.title",
                                            ))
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
                                        localized_label(
                                            lang_signal,
                                            state,
                                            "settings.close_dialog",
                                        ),
                                        icon_close(16.0),
                                        move || is_open.set(false),
                                    )
                                    .test_id("settings-close")
                                    .element_ref(&close_button),
                                ),
                        ),
                    )
                    .child(
                        view()
                            .test_id("settings-content")
                            .flex_col()
                            .gap_4()
                            .mt_5()
                            .child(
                                view()
                                    .test_id("settings-general")
                                    .flex_col()
                                    .border_t_1()
                                    .border_color(colors::BORDER_SUBTLE)
                                    .child(render_appearance(
                                        theme_signal,
                                        lang_signal,
                                        state,
                                        feedback_rev,
                                    ))
                                    .child(render_language(lang_signal, state, feedback_rev)),
                            )
                            .child(config_save_feedback(lang_signal, state, feedback_rev))
                            .child(render_logging(lang_signal, state)),
                    )
                    .child(
                        view()
                            .test_id("settings-footer")
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap_3()
                            .pt_4()
                            .mt_4()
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

fn render_logging(lang_signal: Signal<String>, state: Stored<AppState>) -> impl IntoElement {
    let log_error = state.with(|app| app.log_error.clone());
    let has_error = log_error.is_some();
    let log_path = absolute_log_path(state.with(|app| app.log_file()));
    let missing = !log_path.exists();
    let action_error = signal(None::<&'static str>);
    let file_to_open = log_path.clone();
    let directory = log_path.parent().map(PathBuf::from);
    let open_label = localized_label(lang_signal, state, "settings.log_open");
    let reveal_label = localized_label(lang_signal, state, "settings.log_reveal");
    let write_failed = localized_label(lang_signal, state, "settings.log_write_failed");

    view()
        .test_id("settings-logging")
        .flex_col()
        .flex_none()
        .gap_2()
        .child(setting_row(
            "settings-log-row",
            localized_label(lang_signal, state, "settings.log_app"),
            view()
                .test_id("settings-log-actions")
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_end()
                .gap_1()
                .child(
                    ui_button(
                        open_label,
                        ButtonVariant::Secondary,
                        ButtonSize::Sm,
                        move || {
                            let path = file_to_open.clone();
                            action_error.set(None);
                            spawn(async move {
                                if let Err(error) = open_path(path).await {
                                    tracing::warn!(%error, "opening the log file failed");
                                    action_error.set(Some("settings.log_open_failed"));
                                }
                            });
                        },
                    )
                    .test_id("settings-log-open")
                    .disabled(move || missing),
                )
                .child(
                    ui_button(
                        reveal_label,
                        ButtonVariant::Ghost,
                        ButtonSize::Sm,
                        move || {
                            if let Some(path) = directory.clone() {
                                action_error.set(None);
                                spawn(async move {
                                    if let Err(error) = reveal_path(path).await {
                                        tracing::warn!(%error, "showing the log folder failed");
                                        action_error.set(Some("settings.log_reveal_failed"));
                                    }
                                });
                            }
                        },
                    )
                    .test_id("settings-log-reveal"),
                ),
        ))
        .child(when(
            move || missing && !has_error,
            move || {
                view()
                    .test_id("settings-log-missing")
                    .bg(colors::TRANSPARENT)
                    .child(
                        text(localized_label(lang_signal, state, "settings.log_missing"))
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                    )
            },
        ))
        .child(when(
            move || has_error,
            move || {
                view()
                    .test_id("settings-log-error")
                    .role(AccessibilityRole::Alert)
                    .gap_1()
                    .child(
                        text(write_failed)
                            .text_xs()
                            .text_color(colors::STATUS_ERROR),
                    )
                    .child(
                        text(log_error.clone().unwrap_or_default())
                            .text_xs()
                            .text_color(colors::TEXT_MUTED),
                    )
            },
        ))
        .child(when(
            move || action_error.with(Option::is_some),
            move || {
                view()
                    .test_id("settings-log-action-error")
                    .role(AccessibilityRole::Alert)
                    .child(
                        text(move || {
                            let _ = lang_signal.get();
                            action_error.with(|key| {
                                key.map(|key| state.with(|app| app.t(key)))
                                    .unwrap_or_default()
                            })
                        })
                        .text_xs()
                        .text_color(colors::STATUS_ERROR),
                    )
            },
        ))
}

fn absolute_log_path(path: PathBuf) -> PathBuf {
    if path.is_relative()
        && let Ok(current_directory) = std::env::current_dir()
    {
        return current_directory.join(path);
    }
    path
}

fn panel_padding(scale: f32) -> Points {
    if scale >= 2.0 {
        px(12.0)
    } else if scale > 1.2 {
        px(16.0)
    } else {
        px(24.0)
    }
}

fn render_appearance(
    theme_signal: Signal<ThemeMode>,
    lang_signal: Signal<String>,
    state: Stored<AppState>,
    feedback_rev: Signal<u64>,
) -> impl IntoElement {
    let label = localized_label(lang_signal, state, "settings.appearance");
    let mut group = segmented_radio_group()
        .test_id("settings-appearance-options")
        .accessibility_label(move || Some(label().into()))
        .w_full();
    for (mode, key) in AVAILABLE_THEMES {
        let selected = move || theme_signal.get() == mode;
        let choice_label = localized_label(lang_signal, state, key);
        group = group.child(segmented_radio_with_variant(
            selected,
            SegmentedRadioVariant::Surface,
            text(choice_label)
                .w_full()
                .min_w(px(0.0))
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_center()
                .text_color(move || {
                    if selected() {
                        colors::TEXT_PRIMARY
                    } else {
                        colors::TEXT_SECONDARY
                    }
                }),
            move || {
                if theme_signal.get_untracked() != mode {
                    theme_signal.set(mode);
                    state.with(|s| s.set_theme_mode(mode));
                    feedback_rev.update(|revision| *revision = revision.wrapping_add(1));
                }
            },
        ));
    }
    setting_row("settings-appearance", label, group)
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
        .min_h(px(54.0))
        .py_2()
        .gap_4()
        .border_b_1()
        .border_color(colors::BORDER_SUBTLE)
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
                .w(px(layout::PREFERENCES_CONTROL_WIDTH))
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
