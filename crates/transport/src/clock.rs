//! The time that lines are stamped with: since an instant, or on a clock that can be paused and run
//! faster, for a replay (SPEC-0238).

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// A clock that runs at a speed and can stand. It never goes back.
#[derive(Debug)]
pub struct RunClock {
    origin: Instant,
    state: Mutex<State>,
}

#[derive(Debug, Clone, Copy)]
struct State {
    /// When the speed or the pause last changed, since the origin.
    changed: Duration,
    /// What the clock showed then.
    shown: Duration,
    speed: f64,
    paused: bool,
}

impl State {
    fn at(self, real: Duration) -> Duration {
        if self.paused {
            return self.shown;
        }
        let run = real.saturating_sub(self.changed).as_secs_f64() * self.speed;
        self.shown
            .saturating_add(Duration::try_from_secs_f64(run).unwrap_or(Duration::MAX))
    }
}

impl Default for RunClock {
    fn default() -> Self {
        Self::new()
    }
}

impl RunClock {
    /// A clock that shows nothing yet and runs in real time.
    #[must_use]
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
            state: Mutex::new(State {
                changed: Duration::ZERO,
                shown: Duration::ZERO,
                speed: 1.0,
                paused: false,
            }),
        }
    }

    /// What the clock shows.
    pub fn elapsed(&self) -> Duration {
        let state = self.state();
        state.at(self.origin.elapsed())
    }

    /// How many times real time it runs when it is not paused.
    pub fn speed(&self) -> f64 {
        self.state().speed
    }

    /// Whether it stands.
    pub fn paused(&self) -> bool {
        self.state().paused
    }

    /// Runs at `speed` times real time from now; the caller sees that it is above zero.
    pub fn set_speed(&self, speed: f64) {
        self.change(|state| state.speed = speed);
    }

    /// Stands, or runs on.
    pub fn set_paused(&self, paused: bool) {
        self.change(|state| state.paused = paused);
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut state = self.state();
        let real = self.origin.elapsed();
        state.shown = state.at(real);
        state.changed = real;
        change(&mut state);
    }

    fn state(&self) -> MutexGuard<'_, State> {
        // Nothing panics while it is held.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What times are counted on.
#[derive(Debug, Clone)]
pub enum Time {
    /// Real time since an instant.
    Since(Instant),
    /// A clock of a replay.
    Run(Arc<RunClock>),
}

impl Time {
    /// The time now.
    pub fn elapsed(&self) -> Duration {
        match self {
            Self::Since(origin) => origin.elapsed(),
            Self::Run(clock) => clock.elapsed(),
        }
    }
}

impl From<Instant> for Time {
    fn from(origin: Instant) -> Self {
        Self::Since(origin)
    }
}

#[cfg(test)]
mod tests;
