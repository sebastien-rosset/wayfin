//! Shared helpers for the SPEC-0004 acceptance tests.
//!
//! The helpers are independent of the crate under test: separations between positions are
//! straight-line (chord) distances between Earth-centred, Earth-fixed coordinates on WGS84, which
//! equal the geodesic distance to far better than 1 nm at the 0.1 mm and 1 mm scales the spec
//! uses, and need no special case at the poles or the antimeridian.

#![allow(dead_code)]
#![allow(clippy::panic, reason = "test helpers report a failure by panicking")]

use std::collections::HashMap;
use std::f64::consts::TAU;

use geodesy::{Angle, Distance, Position, PositionError, geodesic};

/// WGS84 equatorial radius, metres.
pub const WGS84_A: f64 = 6_378_137.0;
/// WGS84 flattening.
pub const WGS84_F: f64 = 1.0 / 298.257_223_563;

/// Criterion 1, 2 and 4: geodesic distance and end positions.
pub const GEODESIC_TOLERANCE_M: f64 = 1e-4;
/// Criterion 1 and 3: azimuths and courses.
pub const AZIMUTH_TOLERANCE_RAD: f64 = 1e-9;
/// Criteria 1 to 3: below this separation an azimuth is judged to 2e-9 m across the leg, not 1e-9 rad.
pub const AZIMUTH_POSITION_RESOLUTION_M: f64 = 2e-9;
/// Criterion 1: azimuths are not checked within this distance of the antipodal point.
pub const ANTIPODAL_ZONE_M: f64 = 1_000.0;
/// Criterion 3: rhumb line distances and end positions.
pub const RHUMB_LINE_TOLERANCE_M: f64 = 1e-3;
/// Criteria 7 and 8: cross-track, along-track and distance to a segment.
pub const LEG_TOLERANCE_M: f64 = 1e-3;

/// Earth-centred, Earth-fixed coordinates (metres) of a point on the WGS84 ellipsoid.
pub fn ecef(lat_deg: f64, lon_deg: f64) -> [f64; 3] {
    let e2 = WGS84_F * (2.0 - WGS84_F);
    let (lat, lon) = (lat_deg.to_radians(), lon_deg.to_radians());
    let n = WGS84_A / (1.0 - e2 * lat.sin() * lat.sin()).sqrt();
    [
        n * lat.cos() * lon.cos(),
        n * lat.cos() * lon.sin(),
        n * (1.0 - e2) * lat.sin(),
    ]
}

/// Chord between two points given in degrees, metres.
pub fn chord_deg(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p, q) = (ecef(lat1, lon1), ecef(lat2, lon2));
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
}

/// Chord between two positions, metres.
pub fn chord(a: Position, b: Position) -> f64 {
    chord_deg(
        a.latitude_degrees(),
        a.longitude_degrees(),
        b.latitude_degrees(),
        b.longitude_degrees(),
    )
}

/// Chord between a position and a point given in degrees, metres.
pub fn chord_to(a: Position, lat: f64, lon: f64) -> f64 {
    chord_deg(a.latitude_degrees(), a.longitude_degrees(), lat, lon)
}

/// Distance (chord, metres) from the second point to the antipode of the first. The antipode of
/// (lat, lon) is (−lat, lon + 180°), whose ECEF coordinates are the negated ones.
pub fn distance_from_antipode_deg(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let (p, q) = (ecef(lat1, lon1), ecef(lat2, lon2));
    ((p[0] + q[0]).powi(2) + (p[1] + q[1]).powi(2) + (p[2] + q[2]).powi(2)).sqrt()
}

/// Smallest absolute difference between two angles in radians, modulo a full turn.
pub fn angle_error(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(TAU);
    d.min(TAU - d)
}

/// Scales an azimuth error so it can be compared with `AZIMUTH_TOLERANCE_RAD`.
///
/// The allowance is the larger of 1e-9 rad and 2e-9 m divided by the leg length (spec decision:
/// a coordinate in degrees is resolved to 0.8 to 1.6 nm, and the solver's last-bit rounding adds
/// a similar amount that differs between platform maths libraries, so a centimetre leg cannot be
/// held to 1e-9 rad).
pub fn scaled_azimuth_error(error_rad: f64, length_m: f64) -> f64 {
    let allowance = AZIMUTH_TOLERANCE_RAD.max(AZIMUTH_POSITION_RESOLUTION_M / length_m.max(1e-300));
    error_rad * (AZIMUTH_TOLERANCE_RAD / allowance)
}

/// A position from degrees that the test expects to be valid.
pub fn pos(lat: f64, lon: f64) -> Position {
    match Position::from_degrees(lat, lon) {
        Ok(p) => p,
        Err(e) => panic!("Position::from_degrees({lat}, {lon}) rejected a valid position: {e:?}"),
    }
}

/// The point `metres` from `from` along the geodesic leaving at `azimuth`, degrees from north.
pub fn away(from: Position, azimuth: f64, metres: f64) -> Position {
    let azimuth = Angle::from_degrees(azimuth);
    match geodesic::direct(from, azimuth, Distance::from_metres(metres)) {
        Ok(found) => found.end,
        Err(e) => panic!("geodesic::direct from {from:?} failed: {e:?}"),
    }
}

/// A position from degrees, or the error.
pub fn try_pos(lat: f64, lon: f64) -> Result<Position, PositionError> {
    Position::from_degrees(lat, lon)
}

/// One data row of a reference CSV file.
pub struct Row {
    /// Line number in the file (1-based), for messages.
    pub line: usize,
    fields: HashMap<&'static str, &'static str>,
}

impl Row {
    /// Text of a column.
    pub fn s(&self, column: &str) -> &'static str {
        match self.fields.get(column) {
            Some(v) => v,
            None => panic!("line {}: no column {column}", self.line),
        }
    }

    /// Number in a column.
    pub fn f(&self, column: &str) -> f64 {
        let text = self.s(column);
        match text.parse::<f64>() {
            Ok(v) if v.is_finite() => v,
            _ => panic!(
                "line {}: column {column} is not a finite number: {text}",
                self.line
            ),
        }
    }
}

/// Rows of a reference CSV file: `#` lines are comments, the first other line is the header.
pub fn rows(text: &'static str) -> Vec<Row> {
    let mut lines = text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.starts_with('#') && !l.trim().is_empty());
    let header: Vec<&'static str> = match lines.next() {
        Some((_, h)) => h.split(',').collect(),
        None => panic!("reference file has no header"),
    };
    let rows: Vec<Row> = lines
        .map(|(i, l)| {
            let values: Vec<&'static str> = l.split(',').collect();
            assert_eq!(
                values.len(),
                header.len(),
                "line {}: expected {} fields",
                i + 1,
                header.len()
            );
            Row {
                line: i + 1,
                fields: header.iter().copied().zip(values).collect(),
            }
        })
        .collect();
    assert!(!rows.is_empty(), "reference file has no rows");
    rows
}

/// Collects tolerance failures over a reference set and reports them all at once.
pub struct Failures {
    what: &'static str,
    tolerance: f64,
    checked: usize,
    worst: f64,
    messages: Vec<String>,
}

impl Failures {
    /// A collector for `what`, with the tolerance each error is compared with.
    pub fn new(what: &'static str, tolerance: f64) -> Self {
        Failures {
            what,
            tolerance,
            checked: 0,
            worst: 0.0,
            messages: Vec::new(),
        }
    }

    /// Records one error; NaN counts as a failure.
    pub fn check(&mut self, error: f64, context: impl FnOnce() -> String) {
        self.checked += 1;
        if error.is_nan() || error > self.worst {
            self.worst = error;
        }
        if error.is_nan() || error > self.tolerance {
            self.messages
                .push(format!("{} (error {error:e})", context()));
        }
    }

    /// Records a failure that has no numeric error (for example an unexpected `Err`).
    pub fn fail(&mut self, message: String) {
        self.checked += 1;
        self.messages.push(message);
    }

    /// Number of rows checked so far.
    pub fn checked(&self) -> usize {
        self.checked
    }

    /// Panics with a summary if any row failed, or if fewer than `min_checked` rows were checked.
    pub fn finish(self, min_checked: usize) {
        assert!(
            self.checked >= min_checked,
            "{}: only {} rows checked, expected at least {min_checked}",
            self.what,
            self.checked
        );
        if !self.messages.is_empty() {
            let shown: Vec<&String> = self.messages.iter().take(10).collect();
            panic!(
                "{}: {} of {} rows exceed {:e} (worst {:e}); first failures:\n  {}",
                self.what,
                self.messages.len(),
                self.checked,
                self.tolerance,
                self.worst,
                shown
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join("\n  ")
            );
        }
    }
}
