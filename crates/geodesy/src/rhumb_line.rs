//! Rhumb lines (loxodromes) on WGS84: legs of constant course.
//!
//! Accuracy (SPEC-0004): distance within 1 mm and course within 1e-9 rad of GeographicLib.

use crate::{Angle, DirectError, Distance, Position};

/// Solution of the rhumb line inverse problem.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RhumbLineInverse {
    /// Length of the rhumb line, in metres.
    pub distance: Distance,
    /// Constant course, clockwise from true north.
    pub course: Angle,
}

/// Shortest rhumb line from `a` to `b` (longitude difference at most 180°).
///
/// Coincident positions have a distance of exactly 0 and, by convention, course 0 (true north).
/// A rhumb line to or from a pole runs along a meridian.
pub fn inverse(a: Position, b: Position) -> RhumbLineInverse {
    // Placeholder until SPEC-0004 is implemented.
    let _ = (a, b);
    RhumbLineInverse {
        distance: Distance::ZERO,
        course: Angle::ZERO,
    }
}

/// End of the rhumb line leaving `start` on `course` after `distance`.
///
/// Returns [`DirectError::NotFinite`] for a NaN or infinite course or distance and
/// [`DirectError::BeyondPole`] when the line would pass beyond a pole. A line ending exactly
/// at a pole returns the pole.
pub fn direct(start: Position, course: Angle, distance: Distance) -> Result<Position, DirectError> {
    // Placeholder until SPEC-0004 is implemented.
    let _ = (course, distance);
    Ok(start)
}
