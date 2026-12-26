//! The last hour of positions and own values, and the positions expected from the latest motion
//! (SPEC-0161). Kept in memory, on the monotonic clock. Only what the store took gets here, and a
//! prediction is worked out when asked and never kept.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use engine_api::{Known, Monotonic, Path, Sample, TrackPoint, Tracked};

/// How long a point or sample is kept.
pub const KEPT_FOR: Duration = Duration::from_secs(3600);
/// The least time between two kept points of a target.
pub const TARGET_STEP: Duration = Duration::from_secs(10);
/// The least time between two kept samples of the own vessel.
pub const OWN_STEP: Duration = Duration::from_secs(1);
/// The most points in the track of one target: an hour at [`TARGET_STEP`].
pub const MAX_TARGET_POINTS: usize = 360;
/// The most points of all targets together.
pub const MAX_ALL_TARGET_POINTS: usize = 100_000;
/// The most points of the own track, and samples of one path: an hour at [`OWN_STEP`].
pub const MAX_OWN_POINTS: usize = 3600;
/// The most samples of all paths together.
pub const MAX_ALL_SAMPLES: usize = 200_000;
/// How far after its report a position is predicted.
pub const HORIZON: Duration = Duration::from_secs(3600);
/// Under this speed, in metres per second, a vessel with no course is taken to stay where it is.
pub const STILL: f64 = 0.1;

/// A report, and until when it was fresh.
#[derive(Debug, Clone)]
pub(crate) struct Point {
    pub(crate) point: TrackPoint,
    pub(crate) until: Monotonic,
}

/// What was, for one store.
#[derive(Debug, Default)]
pub struct History {}

impl History {
    /// Takes a report of a target; `None` when it says the position is no longer known.
    pub(crate) fn target(&mut self, at: Monotonic, mmsi: u32, report: Option<Point>) {
        let _ = (at, mmsi, report);
    }

    /// Takes the own position as it is now; `None` when there is no fresh one.
    pub(crate) fn own(&mut self, report: Option<Point>) {
        let _ = report;
    }

    /// Takes the selected value of an own path.
    pub(crate) fn value(&mut self, path: &Path, sample: Sample) {
        let _ = (path, sample);
    }

    /// Drops what is older than [`KEPT_FOR`].
    pub(crate) fn expire(&mut self, now: Monotonic) {
        let _ = now;
    }

    /// The recorded positions from `from` to `to`, oldest first.
    pub fn track(&self, of: Tracked, from: Monotonic, to: Monotonic) -> Vec<TrackPoint> {
        let _ = (of, from, to);
        Vec::new()
    }

    /// The recorded samples of an own path from `from` to `to`, oldest first.
    pub fn values(&self, path: &Path, from: Monotonic, to: Monotonic) -> Vec<Sample> {
        let _ = (path, from, to);
        Vec::new()
    }

    /// What is known at `now` about where a subject is at `at`.
    pub fn known(&self, of: Tracked, at: Monotonic, now: Monotonic) -> Known {
        let _ = (of, at, now);
        Known::Nothing
    }
}

#[cfg(test)]
mod tests;
