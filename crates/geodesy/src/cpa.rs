//! The closest point of approach of two movers on straight lines at constant speed (SPEC-0108).
//!
//! The two positions are put on a plane that touches the ellipsoid half way between them. Over the
//! tens of kilometres at which an approach matters this is well within 1 %.

use crate::{Angle, Position};

/// A speed over ground with its course, as its parts to the east and to the north, in m/s.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Velocity {
    /// Towards the east.
    pub east: f64,
    /// Towards the north.
    pub north: f64,
}

impl Velocity {
    /// Of a speed in m/s on a course from true north.
    pub fn new(speed: f64, course: Angle) -> Self {
        let (sin, cos) = course.radians().sin_cos();
        Self {
            east: speed * sin,
            north: speed * cos,
        }
    }
}

/// How two movers pass each other.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Approach {
    /// The distance between them now, in metres.
    pub range: f64,
    /// The least distance, in metres, reached after `time`.
    pub distance: f64,
    /// Seconds until the least distance, negative if it has passed; `None` when neither moves
    /// relative to the other.
    pub time: Option<f64>,
    /// The speed of one relative to the other, in m/s.
    pub relative_speed: f64,
}

/// How the other passes. `None` when a number given is not finite.
pub fn approach(
    own: Position,
    own_velocity: Velocity,
    other: Position,
    other_velocity: Velocity,
) -> Option<Approach> {
    None
}

#[cfg(test)]
mod tests;
