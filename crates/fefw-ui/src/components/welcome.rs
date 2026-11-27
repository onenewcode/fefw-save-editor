//! A compact workspace entry with native folder selection and recent folders.

use std::path::PathBuf;
use std::rc::Rc;

use nsh_core::prelude::*;

use crate::state::{AppState, PreferencesStore};
use crate::theme::{colors, layout};
use crate::ui::{ButtonSize, ButtonVariant, icon_folder, ui_button, ui_button_with_icon};

pub fn render_welcome_screen(
    state: Stored<AppState>,
    lang_signal: Signal<String>,
    folder_dialog_open: Signal<bool>,
    open_folder: Rc<dyn Fn()>,
    open_recent: Rc<dyn Fn(PathBuf)>,
) -> impl IntoElement {
    let preferences = PreferencesStore::for_state(state);
    let open_ref = element_ref();
    let was_open = stored(false);
    effect(move || {
        let open = folder_dialog_open.get();
        if was_open.replace(open) && !open {
            open_ref.focus();
        }
    });
    let recent_folders = state.with(|app| {
        app.config
            .recent_folders
            .iter()
            .filter(|folder| folder.is_dir())
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
    });
    let recent_counts = signal(std::collections::HashMap::<PathBuf, usize>::new());
    if !recent_folders.is_empty() {
        let folders = recent_folders.clone();
        crate::state::dispatch(
            state.with(|app| app.lifetime_guard.clone()),
            move || {
                let reader = crate::application::storage::workspace_reader::WorkspaceReader::with_default_config();
                folders.into_iter().filter_map(|folder| {
                    let listing = reader.enumerate_entries(&folder, &crate::application::workspace::CoveragePolicy::default()).ok()?;
                    let count = listing.entries.iter().filter(|entry| matches!(entry.entry_type, crate::application::storage::workspace_reader::RegisteredEntryType::ManagedRegularFile)).count();
                    Some((folder, count))
                }).collect::<std::collections::HashMap<_, _>>()
            },
            move |outcome| {
                if let crate::state::JobOutcome::Done(counts) = outcome {
                    recent_counts.try_set(counts);
                }
            },
        );
    }
    let text_for = move |key: &'static str| {
        let _ = lang_signal.get();
        preferences.text(key)
    };
    view()
        .test_id("welcome-screen")
        .flex_1()
        .min_h(px(0.0))
        .bg(colors::BG_APP)
        .child(
            scroll()
                .test_id("welcome-scroll")
                .flex_1()
                .min_h(px(0.0))
                .child(
                    view()
                        .w_full()
                        .min_h(move || window().height)
                        .items_center()
                        .justify_center()
                        .p_6()
                        .child(
                            view()
                                .w_full()
                                .max_w(px(layout::WELCOME_MAX_WIDTH))
                                .flex_col()
                                .gap_6()
                                .child(
                                    view()
                                        .flex_col()
                                        .gap_3()
                                        .child(
                                            text(move || text_for("empty_state.title"))
                                                .text_lg()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(colors::TEXT_HEADING),
                                        )
                                        .child(
                                            text(move || text_for("empty_state.desc"))
                                                .text_sm()
                                                .text_color(colors::TEXT_MUTED),
                                        )
                                        .child(
                                            view().flex_row().child(
                                                ui_button_with_icon(
                                                    icon_folder(16.0),
                                                    move || text_for("empty_state.open_folder_btn"),
                                                    ButtonVariant::Primary,
                                                    ButtonSize::Md,
                                                    move || open_folder(),
                                                )
                                                .element_ref(&open_ref),
                                            ),
                                        )
                                        .child(
                                            text(move || text_for("empty_state.safety"))
                                                .text_xs()
                                                .text_color(colors::TEXT_MUTED),
                                        ),
                                )
                                .when(!recent_folders.is_empty(), |content| {
                                    content.child(
                                        view()
                                            .flex_col()
                                            .gap_2()
                                            .child(
                                                text(move || {
                                                    text_for("empty_state.recent_folders")
                                                })
                                                .text_xs()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(colors::TEXT_MUTED),
                                            )
                                            .children(recent_folders.into_iter().enumerate().map(
                                                move |(index, folder)| {
                                                    let open_recent = Rc::clone(&open_recent);
                                                    let path = folder.display().to_string();
                                                    let name = folder
                                                        .file_name()
                                                        .map(|name| {
                                                            name.to_string_lossy().into_owned()
                                                        })
                                                        .unwrap_or_else(|| path.clone());
                                                    let count_path = folder.clone();
                                                    view()
                                                    .test_id(&format!("welcome-recent-{index}"))
                                                    .w_full()
                                                    .min_w(px(0.0))
                                                    .child(
                                                        ui_button(
                                                            "",
                                                            ButtonVariant::Ghost,
                                                            ButtonSize::Sm,
                                                            move || open_recent(folder.clone()),
                                                        )
                                                        .w_full()
                                                        .min_w(px(0.0))
                                                        .accessibility_label(path.clone())
                                                        .child(
                                                            view()
                                                                .w_full()
                                                                .min_w(px(0.0))
                                                                .flex_col()
                                                                .gap_1()
                                                                .child(
                                                                    text(name)
                                                                        .w_full()
                                                                        .truncate()
                                                                        .text_sm()
                                                                        .font_weight(
                                                                            FontWeight::MEDIUM,
                                                                        )
                                                                        .text_color(
                                                                            colors::TEXT_PRIMARY,
                                                                        ),
                                                                )
                                                                .child(
                                                                    text(path)
                                                                        .w_full()
                                                                        .truncate()
                                                                        .text_xs()
                                                                        .text_color(
                                                                            colors::TEXT_MUTED,
                                                                        ),
                                                                )
                                                                .child(
                                                                    text(move || {
                                                                        recent_counts.with(
                                                                            |counts| {
                                                                                counts
                                                        .get(&count_path)
                                                        .map(|count| {
                                                            text_for("empty_state.file_summary")
                                                                .replace(
                                                                    "{count}",
                                                                    &count.to_string(),
                                                                )
                                                        })
                                                        .unwrap_or_else(|| {
                                                            text_for("empty_state.summary_pending")
                                                        })
                                                                            },
                                                                        )
                                                                    })
                                                                    .text_xs()
                                                                    .text_color(colors::TEXT_MUTED),
                                                                ),
                                                        ),
                                                    )
                                                },
                                            )),
                                    )
                                }),
                        ),
                ),
        )
}
