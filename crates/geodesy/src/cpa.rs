//! The closest point of approach of two movers on straight lines at constant speed (SPEC-0108).
//!
//! The two positions are put on a plane that touches the ellipsoid half way between them. Over the
//! tens of kilometres at which an approach matters this is well within 1 %.

use crate::{Angle, Position};

/// The equatorial radius of WGS84, in metres.
const RADIUS: f64 = 6_378_137.0;
/// The square of the eccentricity of WGS84.
const ECCENTRICITY_SQUARED: f64 = 0.006_694_379_990_14;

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
    /// The least distance from now on, in metres: at `time`, or `range` when that has passed.
    pub distance: f64,
    /// Seconds until the least distance, negative if it has passed; `None` when neither moves
    /// relative to the other.
    pub time: Option<f64>,
    /// The speed of one relative to the other, in m/s.
    pub relative_speed: f64,
}

/// How the other passes, whose position was where it is said to be `age` seconds ago and is carried on
/// at its velocity. `None` when a number given is not finite.
pub fn approach(
    own: Position,
    own_velocity: Velocity,
    other: Position,
    other_velocity: Velocity,
    age: f64,
) -> Option<Approach> {
    // The radii of the ellipsoid half way between, north-south and east-west.
    let middle = (own.latitude_radians() + other.latitude_radians()) / 2.0;
    let (sin, cos) = middle.sin_cos();
    let under = 1.0 - ECCENTRICITY_SQUARED * sin * sin;
    let meridian = RADIUS * (1.0 - ECCENTRICITY_SQUARED) / (under * under.sqrt());
    let vertical = RADIUS / under.sqrt();
    let mut across = other.longitude_radians() - own.longitude_radians();
    across -= std::f64::consts::TAU * (across / std::f64::consts::TAU).round();
    // Where the other is by now, if its position is some time old.
    let east = across * cos * vertical + other_velocity.east * age;
    let north =
        (other.latitude_radians() - own.latitude_radians()) * meridian + other_velocity.north * age;
    let (u, v) = (
        other_velocity.east - own_velocity.east,
        other_velocity.north - own_velocity.north,
    );
    let relative_speed = u.hypot(v);
    let range = east.hypot(north);
    let time = (relative_speed > 0.0).then_some(-(east * u + north * v) / (u * u + v * v));
    // From now, when it has passed or nothing changes.
    let ahead = time.unwrap_or(0.0).max(0.0);
    let distance = (east + u * ahead).hypot(north + v * ahead);
    let finite = relative_speed.is_finite()
        && range.is_finite()
        && distance.is_finite()
        && time.is_none_or(f64::is_finite);
    finite.then_some(Approach {
        range,
        distance,
        time,
        relative_speed,
    })
}

#[cfg(test)]
mod tests;
