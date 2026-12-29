//! The course the engine is navigating, as a client reads it and changes it (SPEC-0143).

use crate::{LegMargins, LegSet};
use geodesy::{Angle, Position};

use crate::{Id, LegMethod, RoutePoint, SteerTo};

/// A point to go to.
#[derive(Debug, Clone, PartialEq)]
pub struct CoursePoint {
    /// Where it is.
    pub position: Position,
    /// Its name; may be empty.
    pub name: String,
}

/// The route that is being followed.
#[derive(Debug, Clone, PartialEq)]
pub struct FollowedRoute {
    /// The saved route it was copied from.
    pub id: Id,
    /// Its name.
    pub name: String,
    /// The revision that was copied.
    pub revision: u64,
    /// Whether it is followed from its last point to its first.
    pub reversed: bool,
    /// The point the boat is going to, counted from 0 in the order followed.
    pub index: usize,
    /// How many points it has.
    pub points: usize,
    /// The saved route has changed, or is gone.
    pub differs: bool,
    /// When it was activated, in milliseconds since 1970-01-01 UTC (SPEC-0158); `None` when the
    /// date was not known.
    pub activated: Option<i64>,
}

/// The bearings of a leg as a magnetic compass reads them (SPEC-0170).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagneticLeg {
    /// The variation at the boat that they were made with, east positive, within half a turn.
    pub variation: Angle,
    /// From the boat to the point.
    pub bearing: Angle,
    /// The direction of the leg at the boat.
    pub track: Angle,
}

/// What is computed for the leg from a fresh position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LegValues {
    /// From the boat to the point, in metres.
    pub distance: f64,
    /// From the boat to the point, true.
    pub bearing: Angle,
    /// The direction of the leg at the boat, true.
    pub track: Angle,
    /// How far off the leg, in metres, never negative.
    pub cross_track: f64,
    /// The way to steer back; `None` on the leg.
    pub steer: Option<SteerTo>,
    /// Speed toward the point, in metres a second; negative going away.
    pub closing_speed: Option<f64>,
    /// Seconds to the point at that speed; absent unless closing.
    pub time_to_go: Option<f64>,
    /// Absent with no fresh variation.
    pub magnetic: Option<MagneticLeg>,
}

/// The active course.
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveCourse {
    /// Where the leg ends.
    pub destination: CoursePoint,
    /// Where the leg starts.
    pub leg_start: Position,
    /// The path of the leg.
    pub method: LegMethod,
    /// The set and warnings of the leg, as the route keeps them.
    pub margins: Option<LegMargins>,
    /// The route, unless it is a go to.
    pub route: Option<FollowedRoute>,
    /// Whether the boat has arrived at the destination.
    pub arrived: bool,
    /// Saved by an earlier run, or moved by a replayed log, and not changed by the skipper since.
    pub restored: bool,
    /// Absent with no fresh position.
    pub values: Option<LegValues>,
}

impl ActiveCourse {
    /// Whether the course may be given to what steers the boat: not along a leg in close
    /// quarters or below a passage minimum (ADR-0020, SPEC-0203 criterion 10).
    #[must_use]
    pub fn may_steer(&self) -> bool {
        self.margins
            .as_ref()
            .is_none_or(|margins| margins.set == LegSet::Passage)
    }
}

/// The route that a saved course follows.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedRoute {
    /// The saved route it was copied from.
    pub id: Id,
    /// Its name.
    pub name: String,
    /// The revision that was copied.
    pub revision: u64,
    /// Whether it is followed from its last point to its first.
    pub reversed: bool,
    /// When it was activated, in milliseconds since 1970-01-01 UTC (SPEC-0158).
    pub activated: Option<i64>,
}

/// The active course as it is saved (SPEC-0143).
#[derive(Debug, Clone, PartialEq)]
pub struct SavedCourse {
    /// The points in the order followed, each with the leg that ends there; a go to has one.
    pub points: Vec<RoutePoint>,
    /// The route, unless it is a go to.
    pub route: Option<SavedRoute>,
    /// The point the boat is going to, counted from 0.
    pub index: usize,
    /// Where the leg starts.
    pub leg_start: Position,
    /// Whether the boat has arrived.
    pub arrived: bool,
    /// Whether an earlier fix of this leg was short of the line through its end.
    pub short: bool,
    /// Whether the radius waits for the boat to have been outside it, after a manual step.
    pub held: bool,
}

/// Why nothing was done to the course.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CourseRefused {
    /// There is no fresh position.
    NoPosition,
    /// The route is not saved.
    UnknownRoute,
    /// The route has no such point.
    NoSuchPoint,
    /// No route is being followed.
    NotFollowing,
    /// The course cannot be saved, and why.
    NotSaved(String),
    /// The engine no longer runs.
    EngineStopped,
}
