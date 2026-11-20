//! Asynchronous directory save shared by the toolbar button and keyboard shortcut.

use std::time::Duration;

use fefw_core::error::SaveError;
use nsh_core::prelude::*;

use crate::state::operations::WorkspaceCoordinator;
use crate::state::{AppState, WorkspaceOperation};

/// Starts one save transaction and publishes its result without blocking rendering.
pub fn save_workspace(
    state: Stored<AppState>,
    status_text: Signal<Option<(String, bool)>>,
    is_dirty: Signal<bool>,
    drafts_revision: Signal<u64>,
    saving: Signal<bool>,
) {
    if saving.get_untracked() {
        return;
    }
    // Build the plan on the engine (cheap, borrows live state), run
    // the disk/redb transaction on a blocking worker, and apply the
    // result back on the engine after checking its generation.
    let prepared = state.with(|s| {
        if let Some(busy) = s.busy_operation {
            let message = s
                .t("status.operation_busy")
                .replace("{operation}", busy.as_str());
            s.status_message = Some((message, true));
            return Err(SaveError::Corrupted(
                "another workspace operation is in progress".to_string(),
            ));
        }
        WorkspaceCoordinator::prepare_save(s)
    });
    match prepared {
        Ok(Some(job)) => {
            let payload = job.payload_clone();
            let generation = job.generation();
            let announced = state.with(|s| {
                s.busy_operation = Some(WorkspaceOperation::Save);
                s.status_message = Some((s.t("status.save_in_progress"), false));
                s.status_message.clone()
            });
            saving.set(true);
            status_text.set(announced);
            // The worker runs on the runtime's blocking threads. Its
            // result is picked up by a short engine-timer poll: an
            // engine task awaiting a foreign runtime handle would
            // never be woken, and a blocking join would stall the
            // engine turn this change is meant to free.
            let slot: std::sync::Arc<std::sync::Mutex<Option<Result<_, String>>>> =
                std::sync::Arc::new(std::sync::Mutex::new(None));
            {
                let slot = std::sync::Arc::clone(&slot);
                blocking(move || {
                    let outcome = job.execute().map_err(|error| error.to_string());
                    if let Ok(mut slot) = slot.lock() {
                        *slot = Some(outcome);
                    }
                });
            }
            spawn(async move {
                let outcome = loop {
                    let taken = slot.lock().ok().and_then(|mut slot| slot.take());
                    if let Some(outcome) = taken {
                        break outcome;
                    }
                    timer(Duration::from_millis(10)).await;
                };
                let outcome = outcome.map_err(SaveError::Corrupted);
                // Everything that touches state happens inside one
                // `with`; the signals are written only after that
                // borrow ends, or their re-render would re-enter it.
                let (message, dirty) = state.with(|s| {
                    s.busy_operation = None;
                    match outcome {
                        Ok((_, record)) => {
                            match WorkspaceCoordinator::apply_save(s, generation, &record, &payload)
                            {
                                Ok(outcome) => {
                                    // `apply_save` owns the state
                                    // transition; the status text is
                                    // the adapter's job, as before.
                                    s.status_message = Some(save_status(s, outcome));
                                }
                                Err(error) => {
                                    tracing::warn!(%error, "stale save result");
                                    s.status_message = Some((s.t("status.save_failed"), true));
                                }
                            }
                        }
                        _ => {
                            s.status_message = Some((s.t("status.save_failed"), true));
                        }
                    }
                    (s.status_message.clone(), s.is_dirty())
                });
                saving.set(false);
                status_text.set(message);
                is_dirty.set(dirty);
                drafts_revision.update(|revision| {
                    *revision = revision.wrapping_add(1);
                });
            });
        }
        Ok(None) => {
            let (message, dirty) = state.with(|s| {
                s.is_dirty = false;
                s.status_message = Some((s.t("status.no_pending_changes"), false));
                (s.status_message.clone(), s.is_dirty())
            });
            status_text.set(message);
            is_dirty.set(dirty);
        }
        Err(error) => {
            // Preparing fails for a reason worth naming: unsettled
            // drafts block the plan, and the adapter says so instead
            // of reporting a generic write failure.
            tracing::warn!(%error, "could not prepare the save");
            let message = state.with(|s| {
                if !s.drafts.is_empty() {
                    s.t("status.unsettled_before_save")
                } else {
                    s.t("status.save_failed")
                }
            });
            status_text.set(Some((message, true)));
        }
    }
}

/// Localized result of a completed directory save.
fn save_status(s: &AppState, outcome: crate::state::operations::SaveOutcome) -> (String, bool) {
    use crate::state::operations::SaveOutcome;
    match outcome {
        SaveOutcome::Saved { display_number, .. } => (
            s.t("status.saved_version")
                .replace("{number}", &display_number.to_string()),
            false,
        ),
        SaveOutcome::NoChange => (s.t("status.no_pending_changes"), false),
    }
}
