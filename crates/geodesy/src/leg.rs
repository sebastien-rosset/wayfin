//! Legs between two positions: cross-track, along-track and distance to the segment.
//!
//! Accuracy (SPEC-0004): within 1 mm of the intercept method on GeographicLib for legs up to
//! 1,000 km and positions up to 100 km from them.

use crate::{Distance, Position};

/// The path a leg follows between its end points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LegKind {
    /// The shortest geodesic.
    Geodesic,
    /// The rhumb line (constant course).
    RhumbLine,
}

/// A directed leg from `start` to `end`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leg {
    start: Position,
    end: Position,
    kind: LegKind,
}

/// Distance from a position to a leg segment, and the closest point of the segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SegmentDistance {
    /// Geodesic distance to the closest point, in metres (never negative).
    pub distance: Distance,
    /// Closest point of the segment, end points included.
    pub closest: Position,
}

impl Leg {
    /// A leg of the given kind.
    pub fn new(kind: LegKind, start: Position, end: Position) -> Self {
        Leg { start, end, kind }
    }

    /// A geodesic leg.
    pub fn geodesic(start: Position, end: Position) -> Self {
        Self::new(LegKind::Geodesic, start, end)
    }

    /// A rhumb line leg.
    pub fn rhumb_line(start: Position, end: Position) -> Self {
        Self::new(LegKind::RhumbLine, start, end)
    }

    /// Start of the leg.
    pub fn start(&self) -> Position {
        self.start
    }

    /// End of the leg.
    pub fn end(&self) -> Position {
        self.end
    }

    /// Kind of path the leg follows.
    pub fn kind(&self) -> LegKind {
        self.kind
    }

    /// Length of the leg along its path.
    pub fn length(&self) -> Distance {
        // Placeholder until SPEC-0004 is implemented.
        Distance::ZERO
    }

    /// Signed cross-track distance of `p`: the length of the geodesic from `p` that meets the
    /// (extended) leg at a right angle; positive when `p` is to starboard of the direction of
    /// travel. For a zero-length leg, the distance from the start to `p` (never negative).
    pub fn cross_track(&self, p: Position) -> Distance {
        // Placeholder until SPEC-0004 is implemented.
        let _ = p;
        Distance::ZERO
    }

    /// Signed along-track distance of `p`: from the start to the foot of the perpendicular,
    /// along the leg; negative before the start. Zero for a zero-length leg.
    pub fn along_track(&self, p: Position) -> Distance {
        // Placeholder until SPEC-0004 is implemented.
        let _ = p;
        Distance::ZERO
    }

    /// Distance from `p` to the segment and its closest point: the foot of the perpendicular when
    /// it falls on the segment, otherwise the nearer end point.
    pub fn distance_to(&self, p: Position) -> SegmentDistance {
        // Placeholder until SPEC-0004 is implemented.
        let _ = p;
        SegmentDistance {
            distance: Distance::ZERO,
            closest: self.start,
        }
    }
}
