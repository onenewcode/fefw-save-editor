//! Asynchronous directory save shared by the toolbar button and keyboard shortcut.

use crate::application::workspace::DiskOutcome;
use fefw_core::error::SaveError;
use nsh_core::prelude::*;

use crate::state::{AppState, FeedbackStore, JobOutcome, WorkspaceOperation, dispatch};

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
    feedback: FeedbackStore,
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
        Ok(()) => match s.prepare_save() {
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
            saving.set(true);
            feedback.success(state.with(|state| state.t("status.save_in_progress")));
            dispatch(
                state.with(|state| state.lifetime_guard.clone()),
                move || job.execute(),
                move |outcome| {
                    // Every state write happens inside one `with`; the signals are written
                    // only after that borrow ends, or their re-render would re-enter it.
                    let (result, dirty) = state.with(|s| {
                        s.end_operation();
                        let result = match outcome {
                            JobOutcome::Done(completion) => {
                                let disk = completion.disk();
                                match s.apply_save(completion) {
                                    Ok(finished) => Ok(s
                                        .t("status.saved_version")
                                        .replace("{number}", &finished.display_number.to_string())),
                                    Err(error) => {
                                        tracing::warn!(%error, ?disk, "save result was rejected");
                                        Err(save_failure_message(s, disk))
                                    }
                                }
                            }
                            JobOutcome::WorkerFailed => {
                                tracing::warn!("the save worker stopped without a completion");
                                Err(s.t("status.save_failed"))
                            }
                        };
                        (result, s.is_dirty())
                    });
                    saving.set(false);
                    match result {
                        Ok(message) => feedback.success(message),
                        Err(message) => feedback.error(message),
                    }
                    is_dirty.set(dirty);
                    drafts_revision.update(|revision| {
                        *revision = revision.wrapping_add(1);
                    });
                },
            );
        }
        Ok(None) => {
            let dirty = state.with(|s| {
                s.end_operation();
                s.is_dirty()
            });
            feedback.success(state.with(|s| s.t("status.no_pending_changes")));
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
            feedback.error(message);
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
