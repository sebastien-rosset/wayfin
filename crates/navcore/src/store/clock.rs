//! Time for the store: a monotonic instant, a clock trait, the real clock and a manual one.
//!
//! The store itself reads no clock (SPEC-0006, criterion 3): the owner of the store reads one and
//! passes the instant in. `SystemClock` is the only place the real clock is read.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use engine_api::Monotonic;

/// A source of monotonic time.
pub trait Clock: Send + Sync {
    /// The current instant. Never goes backwards.
    fn now(&self) -> Monotonic;
}

/// The real clock: time since it was created.
#[derive(Debug, Clone, Copy)]
pub struct SystemClock {
    start: std::time::Instant,
}

impl SystemClock {
    /// A clock that starts now.
    pub fn new() -> Self {
        // The one place the real clock is read (clippy.toml forbids it elsewhere in this crate).
        #[allow(clippy::disallowed_methods)]
        let start = std::time::Instant::now();
        Self { start }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    #[allow(clippy::disallowed_methods)]
    fn now(&self) -> Monotonic {
        Monotonic::from_nanos(u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX))
    }
}

/// A clock that only moves when told to: for tests, replay and simulation. Clones share the time.
#[derive(Debug, Clone, Default)]
pub struct ManualClock {
    nanos: Arc<AtomicU64>,
}

impl ManualClock {
    /// A clock at the start.
    pub fn new() -> Self {
        Self::default()
    }

    /// Moves the clock to `instant`.
    pub fn set(&self, instant: Monotonic) {
        self.nanos.store(instant.as_nanos(), Ordering::SeqCst);
    }

    /// Moves the clock forward.
    pub fn advance(&self, duration: Duration) {
        let step = u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX);
        // `try_update` with a saturating add: the clock never wraps.
        let _ = self
            .nanos
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |now| {
                Some(now.saturating_add(step))
            });
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Monotonic {
        Monotonic::from_nanos(self.nanos.load(Ordering::SeqCst))
    }
}
