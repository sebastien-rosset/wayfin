//! The cell through which readers get the latest snapshot (ADR-0027, SPEC-0006 Decision 3).
//!
//! A std `RwLock<Arc<Snapshot>>` behind two methods. The lock is held for one pointer copy by a
//! reader and one pointer swap by the writer, and no guard leaves this module, so no reader can
//! delay the writer or another reader by more than that. A later cell (`arc-swap`, under its own
//! ADR) changes only the body of this file.

use std::sync::{Arc, PoisonError, RwLock};

use super::Snapshot;

/// The latest published snapshot, or list of another kind (the alerts). Clones share it.
#[derive(Debug)]
pub struct SnapshotCell<T = Snapshot> {
    inner: Arc<RwLock<Arc<T>>>,
}

// Not derived: a clone shares the value, so it asks nothing of `T`.
impl<T> Clone for SnapshotCell<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

// The only module that may take the lock (clippy.toml forbids the lock calls elsewhere in this
// crate, `try_` forms included). A poisoned lock is recovered: the value inside is a whole `Arc`,
// so a panic in another thread cannot leave it half written. The allow is on the two methods that
// take the lock, not on the impl, so a method added here is checked.
impl<T> SnapshotCell<T> {
    /// A cell holding `initial`.
    pub fn new(initial: Arc<T>) -> Self {
        Self {
            inner: Arc::new(RwLock::new(initial)),
        }
    }

    /// The latest snapshot: one pointer copy under the lock.
    #[allow(clippy::disallowed_methods)]
    pub fn load(&self) -> Arc<T> {
        let guard = self.inner.read().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(&guard)
    }

    /// Publishes a snapshot: one pointer swap under the lock. The old snapshot is dropped after the
    /// lock is released, so a large snapshot never frees memory while readers wait. Only its owner in
    /// this crate publishes: readers hold a clone of the cell and can call `load` and nothing else.
    #[allow(clippy::disallowed_methods)]
    pub(crate) fn store(&self, snapshot: Arc<T>) {
        let old = {
            let mut guard = self.inner.write().unwrap_or_else(PoisonError::into_inner);
            std::mem::replace(&mut *guard, snapshot)
        };
        drop(old);
    }
}

#[cfg(test)]
// The test takes the lock itself, to poison it: allowed here, in the one module that may.
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;

    #[test]
    fn poisoned_threads_do_not_stop_the_cell() {
        let cell = SnapshotCell::new(Arc::new(Snapshot::empty()));
        let before = cell.load();
        // A thread panics while holding the write lock.
        let inner = Arc::clone(&cell.inner);
        let result = std::thread::spawn(move || {
            let _guard = inner.write().unwrap_or_else(PoisonError::into_inner);
            panic!("a writer panics holding the lock");
        })
        .join();
        assert!(result.is_err(), "guard: the thread did panic");
        assert!(cell.inner.is_poisoned(), "guard: the lock is poisoned");
        // Readers and the writer carry on.
        assert!(Arc::ptr_eq(&cell.load(), &before));
        let next = Arc::new(Snapshot::empty());
        cell.store(Arc::clone(&next));
        assert!(Arc::ptr_eq(&cell.load(), &next));
    }
}
