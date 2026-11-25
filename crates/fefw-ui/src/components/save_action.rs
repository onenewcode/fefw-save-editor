//! Asynchronous directory save shared by the toolbar button and keyboard shortcut.

use crate::application::workspace::DiskOutcome;
use fefw_core::error::SaveError;
use nsh_core::prelude::*;

use crate::state::operations::WorkspaceCoordinator;
use crate::state::{AppState, JobOutcome, WorkspaceOperation, dispatch};

/// Why a save never reached its worker.
enum SaveRefusal {
    /// Another operation owns the workspace; `status.operation_busy` already localized it.
    Busy(String),
    /// Plan construction refused the save (unsettled drafts or a transaction error).
    Plan(SaveError),
}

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
    // Build the plan on the engine (cheap, borrows live state), run the disk/redb
    // transaction on a blocking worker, and install the result back on the engine
    // after the completion proves the frozen workspace binding still matches.
    // `prepare_save` already refuses unsettled drafts, so claiming the workspace first
    // keeps this adapter to one refusal vocabulary: busy, or a plan error.
    let prepared = state.with(|s| match s.begin_operation(WorkspaceOperation::Save) {
        Err(message) => Err(SaveRefusal::Busy(message)),
        Ok(()) => match WorkspaceCoordinator::prepare_save(s) {
            Ok(prepared) => Ok(prepared),
            Err(error) => {
                // The workspace only stays claimed while a job is in flight.
                s.end_operation();
                Err(SaveRefusal::Plan(error))
            }
        },
    });
    match prepared {
        Ok(Some(job)) => {
            let announced = state.with(|s| {
                s.status_message = Some((s.t("status.save_in_progress"), false));
                s.status_message.clone()
            });
            saving.set(true);
            status_text.set(announced);
            dispatch(
                move || job.execute(),
                move |outcome| {
                    // Every state write happens inside one `with`; the signals are written
                    // only after that borrow ends, or their re-render would re-enter it.
                    let (message, dirty) = state.with(|s| {
                        s.end_operation();
                        match outcome {
                            JobOutcome::Done(completion) => {
                                let disk = completion.disk();
                                match WorkspaceCoordinator::apply_save(s, completion) {
                                    Ok(finished) => {
                                        // `apply_save` owns the state transition; the status
                                        // text is the adapter's job.
                                        let text = s.t("status.saved_version").replace(
                                            "{number}",
                                            &finished.display_number.to_string(),
                                        );
                                        s.status_message = Some((text, false));
                                    }
                                    Err(error) => {
                                        tracing::warn!(%error, ?disk, "save result was rejected");
                                        let text = save_failure_message(s, disk);
                                        s.status_message = Some((text, true));
                                    }
                                }
                            }
                            JobOutcome::WorkerFailed => {
                                tracing::warn!("the save worker stopped without a completion");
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
                },
            );
        }
        Ok(None) => {
            let (message, dirty) = state.with(|s| {
                s.end_operation();
                s.is_dirty = false;
                s.status_message = Some((s.t("status.no_pending_changes"), false));
                (s.status_message.clone(), s.is_dirty)
            });
            status_text.set(message);
            is_dirty.set(dirty);
        }
        Err(refusal) => {
            // Preparing fails for a reason worth naming: unsettled drafts block the plan,
            // a busy workspace keeps its own message, and anything else is a write failure.
            let message = state.with(|s| match refusal {
                SaveRefusal::Busy(message) => message,
                SaveRefusal::Plan(error) => {
                    tracing::warn!(%error, "could not prepare the save");
                    if s.drafts.is_empty() {
                        s.t("status.save_failed")
                    } else {
                        s.t("status.unsettled_before_save")
                    }
                }
            });
            status_text.set(Some((message, true)));
        }
    }
}

/// Localized status text for one failed save completion.
///
/// A failed rollback names the recovery state; anything that never reached the disk is a
/// generic failure.
fn save_failure_message(state: &AppState, disk: DiskOutcome) -> String {
    let key = match disk {
        DiskOutcome::RecoveryRequired => "status.save_recovery_required",
        DiskOutcome::NotWritten | DiskOutcome::Committed | DiskOutcome::RolledBack => {
            "status.save_failed"
        }
    };
    state.t(key)
}
