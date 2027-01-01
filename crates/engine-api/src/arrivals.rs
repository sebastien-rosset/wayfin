//! When the boat is expected at each point ahead (SPEC-0173).

use geodesy::Position;

use crate::{Id, LocalTime, TimeRefused, When};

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

/// Why there is no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArrivalsRefused {
    /// A time of the request names no instant (SPEC-0293).
    Time(TimeRefused),
    /// There is no active course.
    NoCourse,
    /// The route is not saved.
    UnknownRoute,
    /// The given speed is not one an estimate is made with.
    Speed,
    /// The library cannot be read, and why.
    Library(String),
    /// The engine no longer runs.
    EngineStopped,
}

/// Arrival estimates, worked out when asked (SPEC-0173). Both are read operations.
pub trait ArrivalTimes {
    /// The points still ahead on the active course. With no `speed`, from what the boat is doing.
    ///
    /// # Errors
    ///
    /// With no active course, or a speed that is not usable.
    fn course_arrivals(&self, speed: Option<f64>) -> Result<Arrivals, ArrivalsRefused>;

    /// All the points of a saved route, leaving at `departure` (the engine's date without one) at
    /// `speed` metres a second.
    ///
    /// # Errors
    ///
    /// For a route that is not saved or cannot be read, or a speed that is not usable.
    fn route_arrivals(
        &self,
        route: &Id,
        reversed: bool,
        departure: Option<&When>,
        speed: f64,
    ) -> Result<Arrivals, ArrivalsRefused>;
}
