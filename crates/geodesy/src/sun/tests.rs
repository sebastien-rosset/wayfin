//! SPEC-0197, criterion 1.

#![allow(clippy::unwrap_used)]

use super::*;

/// The height of the sun at the place and time by the NOAA algorithm as the `astral` library
/// computes it, without refraction.
const ALMANAC: [(f64, f64, i64, f64); 6] = [
    (48.5, -122.6, 1_782_015_000_000, -0.064),
    (48.5, -122.6, 1_797_876_000_000, 12.523),
    (-33.85, 151.2, 1_805_095_800_000, 8.318),
    (69.6, 18.9, 1_782_082_800_000, 3.07),
    (0.0, 0.0, 1_916_373_600_000, 1.883),
    (51.5, 0.0, 946_728_000_000, 15.464),
];

#[test]
fn the_sun_is_where_an_almanac_has_it() {
    for (latitude, longitude, millis, expected) in ALMANAC {
        let at = Position::from_degrees(latitude, longitude).unwrap();
        let found = elevation(at, millis).degrees();
        assert!(
            (found - expected).abs() < 0.1,
            "{latitude} {longitude} {millis}: {found} for {expected}"
        );
    }
}
