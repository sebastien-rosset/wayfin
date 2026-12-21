//! Time for the store: a monotonic instant, a clock trait, the real clock and a manual one.
//!
//! The store itself reads no clock (SPEC-0006, criterion 3): the owner of the store reads one and
//! passes the instant in. `SystemClock` is the only place the real clock is read.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// A point on a monotonic clock, in nanoseconds from an arbitrary start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Monotonic(u64);

impl Monotonic {
    /// The start of the clock.
    pub const ZERO: Monotonic = Monotonic(0);

    /// An instant from nanoseconds.
    pub const fn from_nanos(nanos: u64) -> Self {
        Self(nanos)
    }

    /// An instant from milliseconds, saturating at the largest instant.
    pub const fn from_millis(millis: u64) -> Self {
        Self(millis.saturating_mul(1_000_000))
    }

    /// An instant from whole seconds, saturating at the largest instant.
    pub const fn from_secs(secs: u64) -> Self {
        Self(secs.saturating_mul(1_000_000_000))
    }

    /// Nanoseconds from the start of the clock.
    pub const fn as_nanos(self) -> u64 {
        self.0
    }

    /// This instant plus a duration, saturating at the largest instant.
    pub fn plus(self, duration: Duration) -> Self {
        let nanos = u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX);
        Self(self.0.saturating_add(nanos))
    }

    /// The time from `earlier` to this instant; zero if `earlier` is later.
    pub fn since(self, earlier: Monotonic) -> Duration {
        Duration::from_nanos(self.0.saturating_sub(earlier.0))
    }
}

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
        Monotonic(u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX))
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
        self.nanos.store(instant.0, Ordering::SeqCst);
    }

    /// Moves the clock forward.
    pub fn advance(&self, duration: Duration) {
        let step = u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX);
        // `fetch_update` with a saturating add: the clock never wraps.
        let _ = self
            .nanos
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |now| {
                Some(now.saturating_add(step))
            });
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Monotonic {
        Monotonic(self.nanos.load(Ordering::SeqCst))
    }
}
