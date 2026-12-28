//! Where the sun is (SPEC-0197): the approximate solar coordinates of the Astronomical Almanac, as
//! the US Naval Observatory publishes them, good to about 0.01° from 1950 to 2050 and to a few
//! times that beyond. No refraction.

#[cfg(test)]
mod tests;

use crate::{Angle, Position};

/// The height of the sun's centre above the horizon at a place, at a time in milliseconds since
/// 1970-01-01 UTC. UT1 and terrestrial time are taken as UTC.
#[must_use]
pub fn elevation(at: Position, millis: i64) -> Angle {
    // Days since noon of 2000-01-01.
    let days = millis as f64 / 86_400_000.0 - 10_957.5;
    let anomaly = (357.529 + 0.985_600_28 * days)
        .rem_euclid(360.0)
        .to_radians();
    let mean = (280.459 + 0.985_647_36 * days).rem_euclid(360.0);
    let longitude = (mean + 1.915 * anomaly.sin() + 0.020 * (2.0 * anomaly).sin()).to_radians();
    let obliquity = (23.439 - 0.000_000_36 * days).to_radians();
    let ascension = (obliquity.cos() * longitude.sin()).atan2(longitude.cos());
    let declination = (obliquity.sin() * longitude.sin()).asin();
    // Greenwich mean sidereal time, in degrees.
    let sidereal = (280.460_618_37 + 360.985_647_366_29 * days).rem_euclid(360.0);
    let hour = (sidereal + at.longitude_degrees()).to_radians() - ascension;
    let latitude = at.latitude_degrees().to_radians();
    let height =
        latitude.sin() * declination.sin() + latitude.cos() * declination.cos() * hour.cos();
    Angle::from_radians(height.clamp(-1.0, 1.0).asin())
}
