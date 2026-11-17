//! Inline domain navigation for switching between editor work areas.
//!
//! Follows NSH Design Guides & i18n standards:
//! - One navigation layer beneath the global workspace tabs
//! - Persistent selected, hover, pressed, and keyboard-focus states
//! - Responsive wrapping without a permanently occupied navigation column

use nsh_core::prelude::*;

use crate::state::{AppState, Tab};
use crate::theme::colors;
use crate::ui::{NavPillVariant, nav_pill};

pub fn render_domain_nav(
    active_tab: Signal<Tab>,
    state: Stored<AppState>,
    lang_signal: Signal<String>,
    compact: bool,
) -> impl IntoElement {
    let mut navigation = view()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(px(3.0))
        .p(px(3.0))
        .rounded_md()
        .bg(colors::BG_CARD_SUBTLE)
        .border(px(1.0))
        .border_color(colors::BORDER_SUBTLE);
    navigation = if compact {
        navigation.w_full().justify_start()
    } else {
        navigation.justify_end()
    };

    navigation
        .child(domain_nav_button(
            "nav.units",
            Tab::Units,
            active_tab,
            state,
            lang_signal,
            compact,
        ))
        .child(domain_nav_button(
            "nav.convoy",
            Tab::Convoy,
            active_tab,
            state,
            lang_signal,
            compact,
        ))
        .child(domain_nav_button(
            "nav.economy",
            Tab::Economy,
            active_tab,
            state,
            lang_signal,
            compact,
        ))
        .child(domain_nav_button(
            "nav.supports",
            Tab::Supports,
            active_tab,
            state,
            lang_signal,
            compact,
        ))
        .child(domain_nav_button(
            "nav.flags",
            Tab::Flags,
            active_tab,
            state,
            lang_signal,
            compact,
        ))
}

fn domain_nav_button(
    i18n_key: &'static str,
    tab: Tab,
    active: Signal<Tab>,
    state: Stored<AppState>,
    lang_signal: Signal<String>,
    compact: bool,
) -> impl IntoElement {
    nav_pill(
        move || active.get() == tab,
        NavPillVariant::Surface,
        compact,
        text(move || {
            let _ = lang_signal.get();
            state.with(|s| s.t(i18n_key))
        })
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(move || {
            if active.get() == tab {
                colors::TEXT_HEADING
            } else {
                colors::TEXT_SECONDARY
            }
        }),
        move || active.set(tab),
    )
}
