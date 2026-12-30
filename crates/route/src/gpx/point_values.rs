//! The boat's values at a track point that GPX has no element for (SPEC-0179, criteria 12 to 14):
//! Garmin's `TrackPointExtension` where it has one, else an element of our own namespace.

use std::fmt::Write as _;

use engine_api::{Measured, Value};

/// Garmin's namespace for what tools commonly read from a track point.
pub(super) const GARMIN: &str = "http://www.garmin.com/xmlschemas/TrackPointExtension/v2";

/// The paths that [`PointValues::of`] reads.
pub const PATHS: [&str; 13] = [
    AIR_TEMPERATURE,
    WATER_TEMPERATURE,
    DEPTH,
    SPEED,
    COURSE,
    WATER_SPEED,
    HEADING_TRUE,
    HEADING_MAGNETIC,
    APPARENT_SPEED,
    APPARENT_ANGLE,
    TRUE_SPEED,
    TRUE_ANGLE,
    CROSS_TRACK,
];

const AIR_TEMPERATURE: &str = "environment.outside.temperature";
const WATER_TEMPERATURE: &str = "environment.water.temperature";
const DEPTH: &str = "environment.depth.belowTransducer";
const SPEED: &str = "navigation.speedOverGround";
const COURSE: &str = "navigation.courseOverGroundTrue";
const WATER_SPEED: &str = "navigation.speedThroughWater";
const HEADING_TRUE: &str = "navigation.headingTrue";
const HEADING_MAGNETIC: &str = "navigation.headingMagnetic";
const APPARENT_SPEED: &str = "environment.wind.speedApparent";
const APPARENT_ANGLE: &str = "environment.wind.angleApparent";
const TRUE_SPEED: &str = "environment.wind.speedTrue";
const TRUE_ANGLE: &str = "environment.wind.angleTrueWater";
const CROSS_TRACK: &str = "navigation.courseRhumbline.crossTrackError";

/// Which way a value is written.
#[derive(Clone, Copy)]
enum Unit {
    /// From kelvin to degrees Celsius.
    Celsius,
    /// Metres or metres a second, not below zero.
    Positive,
    /// Metres of either sign.
    Signed,
    /// From radians to degrees from 0 up to 360.
    Direction,
    /// From radians to degrees from -180 to 180, positive to starboard.
    Side,
}

fn convert(value: f64, unit: Unit) -> Option<f64> {
    let round = |value: f64, places: f64| (value * places).round() / places;
    let found = match unit {
        Unit::Celsius => round(value - 273.15, 10.0),
        Unit::Positive => round((value >= 0.0).then_some(value)?, 100.0),
        Unit::Signed => round(value, 100.0),
        Unit::Direction => {
            // A hair west of north rounds to 360, which is north.
            let degrees = round(value.to_degrees().rem_euclid(360.0), 10.0);
            if degrees < 360.0 { degrees } else { 0.0 }
        }
        Unit::Side => {
            let degrees = (value.to_degrees() + 180.0).rem_euclid(360.0) - 180.0;
            round(degrees, 10.0)
        }
    };
    found.is_finite().then_some(found)
}

/// The extension elements of one track point, each only if it is known.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct PointValues {
    /// In the order of [`PATHS`].
    values: [Option<f64>; 13],
}

/// The element of each of [`PATHS`], and its unit. The first five are Garmin's, in its order.
const ELEMENTS: [(&str, Unit); 13] = [
    ("gpxtpx:atemp", Unit::Celsius),
    ("gpxtpx:wtemp", Unit::Celsius),
    ("gpxtpx:depth", Unit::Positive),
    ("gpxtpx:speed", Unit::Positive),
    ("gpxtpx:course", Unit::Direction),
    ("x:speedThroughWater", Unit::Positive),
    ("x:headingTrue", Unit::Direction),
    ("x:headingMagnetic", Unit::Direction),
    ("x:apparentWindSpeed", Unit::Positive),
    ("x:apparentWindAngle", Unit::Side),
    ("x:trueWindSpeed", Unit::Positive),
    ("x:trueWindAngle", Unit::Side),
    ("x:crossTrackError", Unit::Signed),
];

/// How many of [`ELEMENTS`] are Garmin's.
const GARMINS: usize = 5;

impl PointValues {
    /// What the values of one moment say; only those that the boat's values came from.
    pub(super) fn of(measured: &[Measured]) -> Self {
        let mut values = [None; 13];
        for ((found, path), (_, unit)) in values.iter_mut().zip(PATHS).zip(ELEMENTS) {
            let selected = measured
                .iter()
                .find(|v| v.selected && v.path.as_str() == path);
            if let Some(Value::Number(number)) = selected.map(|v| &v.value)
                && number.is_finite()
            {
                *found = convert(*number, unit);
            }
        }
        Self { values }
    }

    /// The `extensions` element of the point, or nothing.
    pub(super) fn write(&self, out: &mut String) {
        if self.values.iter().all(Option::is_none) {
            return;
        }
        let element = |out: &mut String, (value, (name, _)): (&Option<f64>, &(&str, Unit))| {
            if let Some(value) = value {
                let _ = write!(out, "<{name}>{value}</{name}>");
            }
        };
        let mut all = self.values.iter().zip(&ELEMENTS);
        out.push_str("<extensions>");
        if self.values.iter().take(GARMINS).any(Option::is_some) {
            out.push_str("<gpxtpx:TrackPointExtension>");
            all.by_ref().take(GARMINS).for_each(|one| element(out, one));
            out.push_str("</gpxtpx:TrackPointExtension>");
        } else {
            all.by_ref().take(GARMINS).for_each(drop);
        }
        all.for_each(|one| element(out, one));
        out.push_str("</extensions>");
    }
}
