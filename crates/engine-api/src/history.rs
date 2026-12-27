//! What was, and what is expected (SPEC-0161).

use geodesy::{Angle, Position};

use crate::{Basis, Fix, Monotonic, Path, Quality, SourceId, Value};

/// Whose positions are asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tracked {
    /// This vessel.
    OwnVessel,
    /// The station with this MMSI.
    Target(u32),
}

/// A position that was reported.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackPoint {
    /// When its report arrived.
    pub at: Monotonic,
    /// Where it was.
    pub position: Position,
    /// Its speed over ground, in metres per second.
    pub speed: Option<f64>,
    /// Its course over ground, from true north.
    pub course: Option<Angle>,
    /// How fast it was turning, in radians per second, positive to starboard. `None` when not
    /// reported, or only said to be faster than the sensor can say.
    pub turn: Option<f64>,
    /// Who reported the position.
    pub source: SourceId,
    /// How far it can be trusted.
    pub quality: Quality,
    /// How it was come by.
    pub basis: Basis,
    /// Where a station says its position comes from: by hand or dead reckoning, say.
    pub fix: Option<Fix>,
}

/// A value that was selected.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    /// When it arrived.
    pub at: Monotonic,
    /// The value.
    pub value: Value,
    /// Who reported it.
    pub source: SourceId,
    /// How far it can be trusted.
    pub quality: Quality,
    /// How it was come by.
    pub basis: Basis,
    /// For an older sample that stands for a minute of numbers (SPEC-0166): the value is the last
    /// one, and this is what the minute held.
    pub spread: Option<Spread>,
}

/// The least, the greatest and the mean of the numbers of a minute.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spread {
    /// The least.
    pub min: f64,
    /// The greatest.
    pub max: f64,
    /// The mean.
    pub mean: f64,
}

/// Where a subject is expected to be. It is worked out when asked and never kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Predicted {
    /// The time it is for.
    pub at: Monotonic,
    /// Where it is expected.
    pub position: Position,
    /// The report it was worked out from.
    pub from: TrackPoint,
}

/// What is known about where a subject is at a time.
#[derive(Debug, Clone, PartialEq)]
pub enum Known {
    /// It was reported, and the report was still fresh at the time asked.
    Recorded(TrackPoint),
    /// It is extrapolated: never a measurement.
    Predicted(Predicted),
    /// Nothing.
    Nothing,
}

/// The past and the near future of positions and values, on the engine's monotonic clock. An engine
/// that has stopped answers nothing.
pub trait History {
    /// The recorded positions from `from` to `to`, both included, oldest first.
    fn track(&self, of: Tracked, from: Monotonic, to: Monotonic) -> Vec<TrackPoint>;

    /// The recorded samples of an own path from `from` to `to`, oldest first.
    fn values(&self, path: &Path, from: Monotonic, to: Monotonic) -> Vec<Sample>;

    /// What is known about where a subject is at `at`, past, present or future.
    fn known(&self, of: Tracked, at: Monotonic) -> Known;
}
