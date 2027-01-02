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

/// Where the boat will be at one time (SPEC-0349).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Whereabouts {
    /// The time is before the start.
    BeforeDeparture,
    /// On the way.
    At {
        /// Where.
        position: Position,
        /// The point it is going to, from 0 among those ahead.
        ahead: usize,
        /// The distance along the legs from the start, in metres.
        distance: f64,
    },
    /// The time is after the arrival at the last point.
    AfterArrival,
    /// There is no estimate that far, no date or no position.
    Unknown,
}

/// The answer for one of the times asked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlaceAtTime {
    /// The time, in milliseconds since 1970-01-01 UTC.
    pub time: i64,
    /// Where the boat will be then.
    pub whereabouts: Whereabouts,
}

/// Where the boat will be at each time asked, and the speeds that rests on.
#[derive(Debug, Clone, PartialEq)]
pub struct Positions {
    /// The speeds used.
    pub pace: Pace,
    /// In the order asked.
    pub places: Vec<PlaceAtTime>,
}

/// The most times that one question may name.
pub const MOST_TIMES: usize = 10_000;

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
    /// More times are asked than [`MOST_TIMES`].
    TooMany,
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

    /// Where the boat will be on the active course at each time (SPEC-0349).
    ///
    /// # Errors
    ///
    /// As [`ArrivalTimes::course_arrivals`], and for too many times or one that names no instant.
    fn course_positions(
        &self,
        times: &[When],
        speed: Option<f64>,
    ) -> Result<Positions, ArrivalsRefused>;

    /// Where the boat will be on a saved route at each time (SPEC-0349).
    ///
    /// # Errors
    ///
    /// As [`ArrivalTimes::route_arrivals`], and for too many times or one that names no instant.
    fn route_positions(
        &self,
        route: &Id,
        reversed: bool,
        departure: Option<&When>,
        speed: f64,
        times: &[When],
    ) -> Result<Positions, ArrivalsRefused>;
}
