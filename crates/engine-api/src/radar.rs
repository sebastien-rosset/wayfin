//! What a radar says of the targets it tracks (SPEC-0182). Every value is as the radar sent it: no
//! position is derived from a distance and a bearing, and no relative bearing is turned into a true one.

use std::sync::Arc;
use std::time::Duration;

use crate::{Angle, Monotonic, Position, SourceId};

/// A target not heard for longer than this is stale.
pub const RADAR_STALE_AFTER: Duration = Duration::from_secs(30);

/// How the radar is tracking a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadarStatus {
    /// Being acquired.
    Acquiring,
    /// Tracked.
    Tracking,
    /// No longer tracked.
    Lost,
}

/// What a target's bearing or course is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AngleReference {
    /// True north.
    True,
    /// Magnetic north.
    Magnetic,
    /// The bow of own vessel.
    Relative,
}

/// An angle and what it is measured from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Referenced {
    /// The angle.
    pub angle: Angle,
    /// What it is measured from.
    pub reference: AngleReference,
}

/// Where the target is from the radar, how it moves and how close it will come.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RadarTrack {
    /// Distance from own vessel in metres.
    pub distance: Option<f64>,
    /// Bearing from own vessel.
    pub bearing: Option<Referenced>,
    /// Target speed in metres per second.
    pub speed: Option<f64>,
    /// Target course.
    pub course: Option<Referenced>,
    /// The radar's own distance at the closest point of approach, in metres.
    pub cpa: Option<f64>,
    /// The radar's own seconds to the closest point of approach; negative once it has passed.
    pub tcpa: Option<f64>,
}

/// A report of a radar.
#[derive(Debug, Clone, PartialEq)]
pub enum RadarReport {
    /// The track of one target (TTM, PGN 128520).
    Track {
        /// The radar's number for it.
        number: u16,
        /// Its name, if sent.
        name: Option<String>,
        /// How it is tracked, if sent.
        status: Option<RadarStatus>,
        /// What was measured.
        track: RadarTrack,
    },
    /// The position of one target (TLL).
    Position {
        /// The radar's number for it.
        number: u16,
        /// Its name, if sent.
        name: Option<String>,
        /// How it is tracked, if sent.
        status: Option<RadarStatus>,
        /// Where it is, if sent.
        position: Option<Position>,
    },
    /// Names for numbers (TLB).
    Names(Vec<(u16, String)>),
}

/// Something a radar said, with when it was heard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard<T> {
    /// What was said.
    pub value: T,
    /// When.
    pub at: Monotonic,
}

/// A target of a radar.
#[derive(Debug, Clone, PartialEq)]
pub struct RadarTarget {
    /// The connection and sender whose radar this is.
    pub source: SourceId,
    /// The radar's number for it, which it reuses.
    pub number: u16,
    /// Its name.
    pub name: Option<Arc<str>>,
    /// How it is tracked, as last said.
    pub status: Option<RadarStatus>,
    /// Its track.
    pub track: Option<Heard<RadarTrack>>,
    /// Its position.
    pub position: Option<Heard<Position>>,
    /// When anything was last heard of it.
    pub last_heard: Monotonic,
}

impl RadarTarget {
    /// Whether it has not been heard for too long to be current.
    #[must_use]
    pub fn is_stale(&self, now: Monotonic) -> bool {
        now.since(self.last_heard) > RADAR_STALE_AFTER
    }
}
