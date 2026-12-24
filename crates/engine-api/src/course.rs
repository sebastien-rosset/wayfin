//! The course that another device says it is steering (SPEC-0069).

use std::sync::Arc;

use geodesy::{Angle, Position};

use crate::{Monotonic, SourceId};

/// Where the leg goes.
#[derive(Debug, Clone, PartialEq)]
pub struct Destination {
    /// Its name.
    pub name: Option<Arc<str>>,
    /// `navigation.courseRhumbline.nextPoint.position`.
    pub position: Option<Position>,
}

/// How a distance and a bearing were measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// Along a great circle.
    GreatCircle,
    /// Along a rhumb line.
    RhumbLine,
    /// The sender does not say.
    NotStated,
}

/// How far the destination is and where.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    /// `nextPoint.distance`, in metres.
    pub distance: Option<f64>,
    /// `nextPoint.bearingTrue`.
    pub bearing_true: Option<Angle>,
    /// `nextPoint.bearingMagnetic`.
    pub bearing_magnetic: Option<Angle>,
    /// How they were measured.
    pub method: Method,
}

/// The way to steer to get back to the track.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteerTo {
    /// To port.
    Port,
    /// To starboard.
    Starboard,
}

/// How far the boat is off the track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CrossTrackError {
    /// The distance in metres, never negative.
    pub distance: f64,
    /// The way to steer, if the sender says it.
    pub steer: Option<SteerTo>,
}

impl CrossTrackError {
    /// `navigation.courseRhumbline.crossTrackError`: negative when the boat is to port of the track and
    /// must steer to starboard. `None` when the sender does not give the side.
    pub fn signed(self) -> Option<f64> {
        self.steer.map(|steer| match steer {
            SteerTo::Port => self.distance,
            SteerTo::Starboard => -self.distance,
        })
    }
}

/// An angle to a place or to steer, against true or magnetic north, or both.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Direction {
    /// From true north.
    pub from_true: Option<Angle>,
    /// From magnetic north.
    pub from_magnetic: Option<Angle>,
}

/// Whether the boat has arrived, as the sender says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrived {
    /// It is in the arrival circle.
    pub circle: Option<bool>,
    /// It has passed the perpendicular of the track at the destination.
    pub perpendicular: Option<bool>,
    /// One of the two, and the sender does not say which.
    pub either: Option<bool>,
}

/// A part of a course, with the message it comes from.
#[derive(Debug, Clone, PartialEq)]
pub struct Part<T> {
    /// What it says.
    pub value: T,
    /// Which message said it.
    pub source: SourceId,
    /// When that arrived.
    pub received: Monotonic,
}

/// The course that a sender says it is steering, at one moment. Everything in it is fresh and about one
/// leg.
#[derive(Debug, Clone, PartialEq)]
pub struct ReceivedCourse {
    /// The connection and the device.
    pub sender: SourceId,
    /// Whether this is the sender that [`crate::store::Snapshot::received_course`] shows.
    pub selected: bool,
    /// Where it goes. `None` if the sender says only how far off the track the boat is.
    pub destination: Option<Part<Destination>>,
    /// Where the leg starts.
    pub origin: Option<Part<Arc<str>>>,
    /// Distance and bearing to the destination.
    pub range: Option<Part<Range>>,
    /// Distance to the track.
    pub cross_track_error: Option<Part<CrossTrackError>>,
    /// The direction of the track.
    pub track: Option<Part<Direction>>,
    /// Speed towards the destination in metres per second.
    pub closing_speed: Option<Part<f64>>,
    /// Seconds to the destination.
    pub time_to_go: Option<Part<f64>>,
    /// The heading to steer.
    pub heading_to_steer: Option<Part<Direction>>,
    /// Whether the boat has arrived.
    pub arrived: Option<Part<Arrived>>,
    /// The radius of the arrival circle in metres.
    pub arrival_radius: Option<Part<f64>>,
    /// Whether the sender follows a route.
    pub follows_route: Option<Part<bool>>,
}
