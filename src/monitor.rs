//! Following a scan while it runs.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Watches a running scan from another thread, and can stop it.
///
/// Use a new one for each scan. The counts are never reset, and a cancelled
/// monitor stays cancelled.
#[derive(Debug, Default)]
pub struct Monitor {
    files: AtomicU64,
    bytes: AtomicU64,
    cancelled: AtomicBool,
}

impl Monitor {
    /// Files counted so far.
    pub fn files(&self) -> u64 {
        self.files.load(Ordering::Relaxed)
    }

    /// Bytes counted so far.
    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    /// Asks the scan to stop. Folders being listed are abandoned at their next
    /// entry, though a call that Windows has yet to answer cannot be interrupted.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub(crate) fn count(&self, files: u64, bytes: u64) {
        self.files.fetch_add(files, Ordering::Relaxed);
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
    }
}
