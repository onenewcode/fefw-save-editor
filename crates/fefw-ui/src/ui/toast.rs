//! Non-blocking success feedback with native toast lifecycle and hover pause.

use std::time::Duration;

use nsh_base::{
    Anchor, ToastManager, ToastMotion, ToastOptions, ToastStackState, ToastTransitionStatus, theme,
    toast, toast_stack,
};
use nsh_core::{prelude::*, time::now};

use crate::theme::motion;

type ToastEntry = (u64, SharedString, ToastTransitionStatus);

/// Root-owned transient notifications; messages never take layout space from the workbench.
#[derive(Clone, Copy)]
pub struct ToastFeedback {
    manager: Stored<ToastManager<u64, SharedString>>,
    entries: Signal<Vec<ToastEntry>>,
    next_id: Stored<u64>,
}

impl ToastFeedback {
    /// Creates one notification collection under the current owner.
    pub fn new() -> Self {
        Self {
            manager: stored(ToastManager::new(toast_motion())),
            entries: signal(Vec::new()),
            next_id: stored(0),
        }
    }

    /// Adds a message for three seconds, pausing its timeout while hovered.
    pub fn push(self, message: String) {
        let id = self.next_id.with(|next| {
            *next = next.wrapping_add(1);
            *next
        });
        self.manager.with(|manager| {
            manager.push(
                id,
                message.into(),
                ToastOptions::timeout(Some(Duration::from_secs(3))),
                now(),
            );
        });
        self.sync();
    }

    /// Removes notifications when their workspace is replaced.
    pub fn clear(self) {
        self.manager.replace(ToastManager::new(toast_motion()));
        self.entries.set(Vec::new());
    }

    fn sync(self) {
        self.entries.set(self.manager.with(|manager| {
            manager
                .visible(3)
                .map(|(id, message, status)| (*id, message.clone(), status))
                .collect()
        }));
    }
}

impl Default for ToastFeedback {
    fn default() -> Self {
        Self::new()
    }
}

fn toast_motion() -> ToastMotion {
    ToastMotion {
        duration: if reduce_motion() {
            Duration::ZERO
        } else {
            Duration::from_millis(motion::DUR_BASE as u64)
        },
        exit_duration: if reduce_motion() {
            Duration::ZERO
        } else {
            Duration::from_millis(motion::DUR_INSTANT as u64)
        },
        collapsed_peek: px(4.0),
        expanded_gap: px(8.0),
        collapsed_visible: 3,
        ..ToastMotion::sonner()
    }
}

/// Mounts a bottom-right stack without intercepting keys or covering the conditional Save row.
pub fn ui_toast_stack(feedback: ToastFeedback) -> impl IntoElement {
    let stack_state = ToastStackState::new();
    set_interval(Duration::from_millis(50), move || {
        if feedback
            .manager
            .with(|manager| manager.advance(now(), stack_state.is_expanded()).changed)
        {
            feedback.sync();
        }
    });
    view()
        .test_id("toast-stack")
        .absolute()
        .right_4()
        .bottom_4()
        .w(px(340.0))
        .max_w(relative(0.8))
        .child(
            toast_stack()
                .placement(Anchor::BottomRight)
                .state(stack_state)
                .motion(toast_motion)
                .close_on_escape(false)
                .w_full()
                .child(each(
                    feedback.entries,
                    |(id, _, _)| *id,
                    move |entry, _| {
                        toast()
                            .transition_status(move || entry.get().2)
                            .accessibility_label(move || Some(entry.get().1))
                            .swipe_direction(None)
                            .on_dismiss_request(move || {
                                feedback.manager.with(|manager| {
                                    manager.dismiss(&entry.get().0, now());
                                });
                                feedback.sync();
                            })
                            .p_3()
                            .rounded_lg()
                            .border_1()
                            .border_color(move || theme().border)
                            .bg(move || theme().popover)
                            .shadow_md()
                            .transition_all()
                            .duration(move || {
                                if reduce_motion() {
                                    0.0
                                } else {
                                    motion::DUR_BASE
                                }
                            })
                            .starting_class(move || {
                                (!reduce_motion()).then(|| "opacity-0 translate-y-2".into())
                            })
                            .ending_class(move || (!reduce_motion()).then(|| "opacity-0".into()))
                            .child(
                                text(move || entry.get().1)
                                    .text_sm()
                                    .text_color(move || theme().popover_foreground),
                            )
                    },
                )),
        )
}
