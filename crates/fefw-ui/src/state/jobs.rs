//! Engine-thread completion for one blocking workspace worker.
//!
//! Every long-running use case (open, save, export, history delete) hands its owned job to
//! a blocking worker and installs the result back on the engine thread. This module owns the
//! one dispatch shape they share:
//!
//! - the worker writes its value into a slot;
//! - an engine task polls the slot instead of awaiting a foreign runtime handle, which the
//!   engine would never wake;
//! - the worker's `JoinHandle` ends the poll if the job panics, so a dead worker reports
//!   [`JobOutcome::WorkerFailed`] instead of leaving the caller's busy flag set forever.
//!
//! Callers spawn the completion under a long-lived owner (the app root, or the pane that
//! outlives its card), because an owner that is disposed cancels the task with it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use nsh_core::prelude::*;

/// The value a blocking worker produced, or the fact that it never produced one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobOutcome<T> {
    /// The worker ran to completion and returned `T`.
    Done(T),
    /// The worker stopped without a value (it panicked, or the slot was lost).
    WorkerFailed,
}

/// Runs `job` on a blocking worker and calls `complete` on the engine thread.
///
/// The callback runs in the engine task the caller spawned; it is the place to install the
/// result, clear the workspace operation guard, and publish status signals.
pub fn dispatch<T, F>(job: impl FnOnce() -> T + Send + 'static, complete: F)
where
    T: Send + 'static,
    F: FnOnce(JobOutcome<T>) + 'static,
{
    let slot: Arc<Mutex<Option<T>>> = Arc::new(Mutex::new(None));
    let worker = {
        let slot = Arc::clone(&slot);
        blocking(move || {
            let value = job();
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(value);
            }
        })
    };
    spawn(async move {
        let outcome = loop {
            if let Some(value) = slot.lock().ok().and_then(|mut slot| slot.take()) {
                break JobOutcome::Done(value);
            }
            if worker.is_finished() {
                break JobOutcome::WorkerFailed;
            }
            timer(Duration::from_millis(10)).await;
        };
        complete(outcome);
    });
}
