//! When a running engine adds where the boat is to the current track (SPEC-0166) and keeps the
//! values of the instant (SPEC-0167).

use std::time::Duration;

use engine_api::Monotonic;
use geodesy::Position;

/// Decides when a point is due.
#[derive(Debug)]
pub struct Pace {
    interval: Duration,
    /// When the last point was added.
    last: Option<Monotonic>,
    /// There has been a time without a position since.
    broken: bool,
    /// When the last values were kept.
    moment: Option<Monotonic>,
}

impl Pace {
    /// One point every `interval`; the first starts a segment.
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            last: None,
            broken: true,
            moment: None,
        }
    }

    /// The point to add now, with whether it starts a segment. `position` is the fresh one, if
    /// any; a replayed log is not where the boat is.
    pub fn due(
        &mut self,
        position: Option<Position>,
        replaying: bool,
        now: Monotonic,
    ) -> Option<(Position, bool)> {
        let Some(position) = position.filter(|_| !replaying) else {
            self.broken = true;
            return None;
        };
        if self
            .last
            .is_some_and(|last| now.since(last) < self.interval)
        {
            return None;
        }
        self.last = Some(now);
        Some((position, std::mem::take(&mut self.broken)))
    }

    /// Whether the values are to be kept now: with each point, and at each interval while there is
    /// no position.
    pub fn moment_due(&self, position: bool, point: bool, now: Monotonic) -> bool {
        point
            || (!position
                && self
                    .moment
                    .is_none_or(|last| now.since(last) >= self.interval))
    }

    /// Takes that the values were kept now.
    pub fn moment_taken(&mut self, now: Monotonic) {
        self.moment = Some(now);
    }
}

#[cfg(test)]
mod tests;
