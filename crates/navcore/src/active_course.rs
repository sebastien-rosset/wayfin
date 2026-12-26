//! The active course (SPEC-0143): from the course, the position and the time to what is shown for the
//! leg, when the boat arrives and what comes next. Pure.

use std::borrow::Cow;

use engine_api::{ActiveCourse, CoursePoint, CourseRefused, Id, Monotonic, Origin, Route, Saved};
use geodesy::{Angle, Position};

use crate::alerts::Alerts;

/// The kind of the caution for an arrival.
pub const ARRIVAL: &str = "navigation.arrival";

/// The producer of it.
pub const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("course"));

/// The radius that counts as arrived where a leg says none, in metres: 0.1 nmi.
pub const DEFAULT_ARRIVAL_RADIUS: f64 = 185.2;

/// Where the boat is now, from values that are fresh.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fix {
    /// The position.
    pub position: Position,
    /// Speed over ground, in metres a second.
    pub speed: Option<f64>,
    /// Course over ground, true.
    pub course: Option<Angle>,
}

/// The course and what is remembered of it between ticks.
#[derive(Debug, Default)]
pub struct Navigator {}

impl Navigator {
    /// Goes to a point, from where the boat is.
    pub fn go_to(
        &mut self,
        _to: CoursePoint,
        _from: Option<Position>,
        _alerts: &mut Alerts,
        _at: Monotonic,
    ) -> Result<(), CourseRefused> {
        Err(CourseRefused::EngineStopped)
    }

    /// Follows a copy of this revision of the route, to `first` in the order followed.
    pub fn follow(
        &mut self,
        _route: &Saved<Route>,
        _reversed: bool,
        _first: usize,
        _from: Option<Position>,
        _alerts: &mut Alerts,
        _at: Monotonic,
    ) -> Result<(), CourseRefused> {
        Err(CourseRefused::EngineStopped)
    }

    /// Moves to the next point of the route, or to the one before.
    pub fn step_point(
        &mut self,
        _forward: bool,
        _from: Option<Position>,
        _alerts: &mut Alerts,
        _at: Monotonic,
    ) -> Result<(), CourseRefused> {
        Err(CourseRefused::EngineStopped)
    }

    /// Copies the saved route again, keeping the point the boat is going to.
    pub fn apply_changes(
        &mut self,
        _route: &Saved<Route>,
        _from: Option<Position>,
        _alerts: &mut Alerts,
        _at: Monotonic,
    ) -> Result<(), CourseRefused> {
        Err(CourseRefused::EngineStopped)
    }

    /// Ends the course.
    pub fn stop(&mut self, _alerts: &mut Alerts, _at: Monotonic) {}

    /// Says which revision of the followed route is saved now; `None` when it is gone.
    pub fn saved_revision(&mut self, _id: &Id, _revision: Option<u64>) {}

    /// Does what is due now and gives the course as a client reads it.
    pub fn tick(
        &mut self,
        _fix: Option<Fix>,
        _radius: f64,
        _alerts: &mut Alerts,
        _now: Monotonic,
    ) -> Option<ActiveCourse> {
        None
    }
}

#[cfg(test)]
mod tests;
