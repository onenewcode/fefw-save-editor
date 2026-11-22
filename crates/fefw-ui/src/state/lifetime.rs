//! Shared ownership of resources supplied by an embedded editor's host.

use std::any::Any;
use std::fmt;
use std::sync::Arc;

/// Keeps host resources alive until the editor and its workspace workers release them.
///
/// An embedded host can provide this as NSH context before mounting the editor. The editor
/// retains it after its file handles, and each dispatched workspace worker retains it until
/// its result is consumed or discarded. This permits temporary directories to be removed
/// after their history databases close, including on Windows.
#[derive(Clone)]
pub struct AppLifetimeGuard {
    _owner: Arc<dyn Any + Send + Sync>,
}

impl AppLifetimeGuard {
    /// Takes ownership of a resource whose destructor releases the host's storage.
    pub fn new(owner: impl Any + Send + Sync) -> Self {
        Self {
            _owner: Arc::new(owner),
        }
    }
}

impl fmt::Debug for AppLifetimeGuard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppLifetimeGuard").finish_non_exhaustive()
    }
}
