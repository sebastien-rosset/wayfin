//! When the boat is expected at each point ahead (SPEC-0173).

use geodesy::Position;

use crate::LocalTime;

/// The speeds an estimate is made with, in metres a second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pace {
    /// The speed the caller gave, for every leg.
    Given(f64),
    /// What the boat is doing.
    UnderWay {
        /// Speed toward the point it is going to; the first point's.
        closing: Option<f64>,
        /// Average speed over ground of the last 10 minutes; every later leg's.
        average: Option<f64>,
    },
}

/// One point ahead.
#[derive(Debug, Clone, PartialEq)]
pub struct PointArrival {
    /// Where it is.
    pub position: Position,
    /// Its name; may be empty.
    pub name: String,
    /// The distance to it along the legs, in metres; `None` with no position to measure from.
    pub distance: Option<f64>,
    /// Seconds to it; `None` when there is no estimate.
    pub seconds: Option<f64>,
    /// The arrival, in milliseconds since 1970-01-01 UTC; `None` without an estimate or a start.
    pub at: Option<i64>,
    /// The time there at the arrival.
    pub local: Option<LocalTime>,
}

/// The points ahead, in order, and the speeds their times were made with.
#[derive(Debug, Clone, PartialEq)]
pub struct Arrivals {
    /// The speeds used.
    pub pace: Pace,
    /// The points.
    pub points: Vec<PointArrival>,
}
