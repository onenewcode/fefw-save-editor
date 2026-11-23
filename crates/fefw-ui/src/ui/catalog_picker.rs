//! Shared catalog choices; features own target validation and write confirmation.

use std::collections::HashMap;
use std::rc::Rc;

use nsh_base::input;
use nsh_core::AccessibilityCurrent;
use nsh_core::keymap::When;
use nsh_core::prelude::*;

use crate::theme::colors;

/// A localized choice projected by the owning feature without granting write permission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogChoice {
    pub id: u32,
    pub label: String,
    pub detail: String,
    pub availability: CandidateAvailability,
}

/// Inputs to the shared searchable, virtualized catalog choice region.
pub struct CatalogChoicesProps {
    pub query: Signal<String>,
    pub choices: Memo<Vec<CatalogChoice>>,
    pub selected: Signal<Option<u32>>,
    pub search_label: Prop<SharedString>,
    pub empty_label: Prop<SharedString>,
    pub test_prefix: &'static str,
    /// Optional selection side effect; previews can instead derive directly from `selected`.
    /// The feature must validate and confirm writes separately.
    pub on_preview: Option<Rc<dyn Fn(u32)>>,
}

fn catalog_choice_row(
    test_id: String,
    label: String,
    detail: String,
    available: bool,
    selected: impl Fn() -> bool + Copy + 'static,
    current: impl Fn() -> bool + Copy + 'static,
    on_choose: impl Fn() + 'static,
) -> View {
    view()
        .test_id(&test_id)
        .w_full()
        .min_h(px(crate::theme::layout::ROSTER_ROW_HEIGHT))
        .p_2()
        .gap_1()
        .rounded_md()
        .role(AccessibilityRole::Option)
        .label(format!("{label} {detail}"))
        .focusable(false)
        .accessibility_state(move || AccessibilityState {
            selected: selected(),
            current: current().then_some(AccessibilityCurrent::True),
            ..AccessibilityState::default()
        })
        .bg(move || {
            if selected() {
                colors::BG_SELECTION
            } else if current() {
                colors::BG_BTN_GHOST_HOVER
            } else {
                colors::TRANSPARENT
            }
        })
        .hover(|style| style.bg(colors::BG_BTN_GHOST_HOVER))
        .active(|style| style.bg(colors::BG_BTN_GHOST_ACTIVE))
        .on_press(move |_: &()| {
            on_choose();
        })
        .child(text(label).text_sm().font_weight(FontWeight::MEDIUM))
        .child(text(detail).text_xs().text_color(if available {
            colors::TEXT_MUTED
        } else {
            colors::STATUS_WARNING
        }))
}

/// Renders catalog search and choice navigation; the feature owns confirmation and mutation.
pub fn catalog_choices(props: CatalogChoicesProps) -> impl IntoElement {
    let CatalogChoicesProps {
        query,
        choices,
        selected,
        search_label,
        empty_label,
        test_prefix,
        on_preview,
    } = props;
    let choices = computed(move || disambiguate_choices(choices.get()));
    let search_ref = element_ref();
    let list_ref = element_ref();
    let focused = signal(false);
    let first_layout = stored(true);
    let highlighted = signal(None::<u32>);
    search_ref.on_focus_in(move || focused.set(true));
    search_ref.on_focus_out(move || focused.set(false));
    effect(move || {
        query.get();
        highlighted.set(None);
        selected.set(None);
    });
    effect(move || {
        let entries = choices.get();
        untracked(|| {
            if highlighted
                .get()
                .is_some_and(|id| !entries.iter().any(|choice| choice.id == id))
            {
                highlighted.set(None);
            }
            if selected
                .get()
                .is_some_and(|id| !entries.iter().any(|choice| choice.id == id))
            {
                selected.set(None);
            }
        });
    });
    let choose = Rc::new(move |id: u32| {
        if choices.get().iter().any(|choice| choice.id == id) {
            selected.set(Some(id));
            if let Some(on_preview) = &on_preview {
                on_preview(id);
            }
        }
    });
    effect({
        let choose = Rc::clone(&choose);
        move || {
            if !focused.get() {
                return;
            }
            for (key, direction) in [("up", -1isize), ("down", 1isize)] {
                on_key_with(
                    key,
                    KeyOptions {
                        when: When::Always,
                        ..KeyOptions::default()
                    },
                    move |_| {
                        let entries = choices.get_untracked();
                        let count = entries.len();
                        if count == 0 {
                            return;
                        }
                        let index = highlighted
                            .get_untracked()
                            .and_then(|id| entries.iter().position(|choice| choice.id == id))
                            .map_or_else(
                                || if direction > 0 { 0 } else { count - 1 },
                                |index| {
                                    (index as isize + direction).rem_euclid(count as isize) as usize
                                },
                            );
                        highlighted.set(Some(entries[index].id));
                        list_ref.scroll_to_index(
                            index as u32,
                            Percentage(0.5),
                            Points::ZERO,
                            false,
                        );
                    },
                );
            }
            for (key, last) in [("home", false), ("end", true)] {
                on_key_with(
                    key,
                    KeyOptions {
                        when: When::Always,
                        ..KeyOptions::default()
                    },
                    move |_| {
                        let entries = choices.get_untracked();
                        let count = entries.len();
                        if count > 0 {
                            let index = if last { count - 1 } else { 0 };
                            highlighted.set(Some(entries[index].id));
                            list_ref.scroll_to_index(
                                index as u32,
                                Percentage(0.5),
                                Points::ZERO,
                                false,
                            );
                        }
                    },
                );
            }
            let choose = Rc::clone(&choose);
            on_key_with(
                "return",
                KeyOptions {
                    when: When::Always,
                    ..KeyOptions::default()
                },
                move |_| {
                    if let Some(id) = highlighted.get_untracked() {
                        choose(id);
                    }
                },
            );
        }
    });
    let search = input()
        .label(move || search_label.get())
        .placeholder(move || search_label.get().to_string())
        .value(move || query.get())
        .on_change(move |value: &str| query.set(value.to_owned()))
        .element_ref(&search_ref)
        .on_layout(move |_: &Bounds<Points>| {
            if first_layout.replace(false) {
                search_ref.focus();
                focused.set(true);
            }
        })
        .w_full()
        .p_2()
        .rounded_md()
        .border_1()
        .border_color(colors::BORDER_DEFAULT)
        .focus_visible(|style| style.outline(px(2.0)).outline_color(colors::BORDER_FOCUS))
        .text_sm()
        .text_color(colors::TEXT_PRIMARY)
        .bg(colors::BG_INPUT)
        .test_id("catalog-search");
    let rows = crate::ui::ui_virtual_list(
        move || choices.get().len(),
        move |position| {
            let choose = Rc::clone(&choose);
            let choice = computed(move || choices.get().get(position.index()).cloned());
            dynamic(move || {
                let index = position.index();
                let Some(choice) = choice.get() else {
                    return view();
                };
                let id = choice.id;
                let available = choice.availability.is_available();
                let choose = Rc::clone(&choose);
                catalog_choice_row(
                    format!("{test_prefix}-{index}"),
                    choice.label,
                    choice.detail,
                    available,
                    move || selected.get() == Some(id),
                    move || highlighted.get() == Some(id),
                    move || choose(id),
                )
            })
        },
    )
    .keys(move || {
        choices
            .get()
            .into_iter()
            .map(|choice| choice.id)
            .collect::<Vec<_>>()
    })
    .estimated_item_size(px(crate::theme::layout::ROSTER_ROW_HEIGHT))
    .element_ref(&list_ref)
    .role(AccessibilityRole::Listbox)
    .empty(
        view()
            .p_3()
            .child(text(move || empty_label.get()).text_sm()),
    );
    view()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap_2()
        .child(search)
        .child(rows)
}

fn disambiguate_choices(mut choices: Vec<CatalogChoice>) -> Vec<CatalogChoice> {
    let mut names = HashMap::new();
    for choice in &choices {
        *names.entry(choice.label.clone()).or_insert(0usize) += 1;
    }
    for choice in &mut choices {
        if names.get(&choice.label).copied().unwrap_or_default() > 1 {
            let identity = format!("0x{:08X}", choice.id);
            choice.detail = if choice.detail.is_empty() {
                identity
            } else {
                format!("{} · {identity}", choice.detail)
            };
        }
    }
    choices
}

/// Why a candidate remains visible without being granted semantics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateUnknownReason {
    MissingMetadata,
    UnresolvedIdentity,
}

/// Availability is data, not a visual-only disabled flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateAvailability {
    Available,
    Disabled,
    Unknown(CandidateUnknownReason),
}

impl CandidateAvailability {
    pub const fn is_available(&self) -> bool {
        matches!(self, Self::Available)
    }
}
