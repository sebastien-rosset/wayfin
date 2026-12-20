//! SPEC-0004 acceptance tests against GeographicLib reference data (criteria 1, 2, 3, 7, 8).
//!
//! The data in `tests/data/` was produced by GeodSolve and RhumbSolve (GeographicLib 2.3); see
//! `tests/data/README.md` for the cases and the commands. Each test checks every row and reports
//! all failures at once.

mod common;

use common::{
    ANTIPODAL_ZONE_M, AZIMUTH_TOLERANCE_RAD, Failures, GEODESIC_TOLERANCE_M, LEG_TOLERANCE_M,
    RHUMB_LINE_TOLERANCE_M, Row, angle_error, chord_to, distance_from_antipode_deg, pos, rows,
    scaled_azimuth_error,
};
use geodesy::{Angle, DirectError, Distance, Leg, Position, geodesic, rhumb_line};

const GEODESIC_INVERSE: &str = include_str!("data/geodesic_inverse.csv");
const GEODESIC_DIRECT: &str = include_str!("data/geodesic_direct.csv");
const RHUMB_LINE_INVERSE: &str = include_str!("data/rhumb_line_inverse.csv");
const RHUMB_LINE_DIRECT: &str = include_str!("data/rhumb_line_direct.csv");
const LEGS: &str = include_str!("data/legs.csv");

fn start(row: &Row) -> Position {
    pos(row.f("lat1"), row.f("lon1"))
}

fn end(row: &Row) -> Position {
    pos(row.f("lat2"), row.f("lon2"))
}

fn describe(row: &Row) -> String {
    format!(
        "line {} {} ({}, {}) -> ({}, {})",
        row.line,
        row.s("case"),
        row.s("lat1"),
        row.s("lon1"),
        row.s("lat2"),
        row.s("lon2")
    )
}

#[allow(
    clippy::panic,
    reason = "a test helper reports bad reference data by panicking"
)]
fn leg(row: &Row) -> Leg {
    match row.s("kind") {
        "geodesic" => Leg::geodesic(start(row), end(row)),
        "rhumb_line" => Leg::rhumb_line(start(row), end(row)),
        other => panic!("line {}: unknown leg kind {other}", row.line),
    }
}

fn describe_leg(row: &Row) -> String {
    format!(
        "line {} {} {} leg ({}, {}) -> ({}, {}), position ({}, {})",
        row.line,
        row.s("case"),
        row.s("kind"),
        row.s("lat1"),
        row.s("lon1"),
        row.s("lat2"),
        row.s("lon2"),
        row.s("plat"),
        row.s("plon")
    )
}

/// Azimuth error of an inverse solution against a reference row, accepting the alternative
/// solutions GeographicLib documents (GeodSolve(1), "MULTIPLE SOLUTIONS"): when lat1 = −lat2
/// the azimuths may be swapped, and when the longitudes differ by exactly 180° they may be
/// negated (neither point at a pole). Coincident points are excluded by the caller.
fn geodesic_azimuth_error(row: &Row, initial: f64, final_: f64) -> f64 {
    let (lat1, lon1, lat2, lon2) = (row.f("lat1"), row.f("lon1"), row.f("lat2"), row.f("lon2"));
    let (e1, e2) = (row.f("azi1").to_radians(), row.f("azi2").to_radians());
    let pair = |a: f64, b: f64| angle_error(initial, a).max(angle_error(final_, b));
    let mut error = pair(e1, e2);
    if lat1.abs() != 90.0 && lat2.abs() != 90.0 {
        if lat1 == -lat2 {
            error = error.min(pair(e2, e1));
        }
        if (lon2 - lon1).rem_euclid(360.0) == 180.0 {
            error = error.min(pair(-e1, -e2));
        }
    }
    error
}

// --- Criterion 1 -------------------------------------------------------------------------------

#[test]
fn geodesic_inverse_distance_within_0_1_mm_of_reference() {
    let mut failures = Failures::new("geodesic inverse distance", GEODESIC_TOLERANCE_M);
    for row in rows(GEODESIC_INVERSE) {
        let got = geodesic::inverse(start(&row), end(&row));
        let expected = row.f("s12");
        failures.check((got.distance.metres() - expected).abs(), || {
            format!(
                "{}: got {} m, expected {expected} m",
                describe(&row),
                got.distance.metres()
            )
        });
    }
    failures.finish(800);
}

#[test]
fn geodesic_inverse_azimuths_within_1e_9_rad_of_reference_outside_1_km_of_antipode() {
    let mut failures = Failures::new("geodesic inverse azimuths", AZIMUTH_TOLERANCE_RAD);
    for row in rows(GEODESIC_INVERSE) {
        let (lat1, lon1, lat2, lon2) = (row.f("lat1"), row.f("lon1"), row.f("lat2"), row.f("lon2"));
        // Within 1 km of the antipode only the distance criterion applies (criterion 1).
        // Coincident points follow the crate's convention, checked in edge_cases.rs.
        if distance_from_antipode_deg(lat1, lon1, lat2, lon2) <= ANTIPODAL_ZONE_M
            || row.f("s12") == 0.0
        {
            continue;
        }
        let got = geodesic::inverse(start(&row), end(&row));
        let (initial, final_) = (got.initial_azimuth.radians(), got.final_azimuth.radians());
        failures.check(
            scaled_azimuth_error(geodesic_azimuth_error(&row, initial, final_), row.f("s12")),
            || {
                format!(
                    "{}: got ({}°, {}°), expected ({}°, {}°)",
                    describe(&row),
                    initial.to_degrees(),
                    final_.to_degrees(),
                    row.s("azi1"),
                    row.s("azi2")
                )
            },
        );
    }
    failures.finish(750);
}

// --- Criterion 2 -------------------------------------------------------------------------------

#[test]
fn geodesic_direct_end_position_within_0_1_mm_of_reference() {
    let mut failures = Failures::new("geodesic direct end position", GEODESIC_TOLERANCE_M);
    for row in rows(GEODESIC_DIRECT) {
        let azimuth = Angle::from_degrees(row.f("azi1"));
        let distance = Distance::from_metres(row.f("s12"));
        match geodesic::direct(start(&row), azimuth, distance) {
            Ok(got) => {
                let (lat, lon) = (row.f("lat2"), row.f("lon2"));
                failures.check(chord_to(got.end, lat, lon), || {
                    format!(
                        "line {} {}: from ({}, {}) azimuth {}° distance {} m got ({}, {}), \
                         expected ({lat}, {lon})",
                        row.line,
                        row.s("case"),
                        row.s("lat1"),
                        row.s("lon1"),
                        row.s("azi1"),
                        row.s("s12"),
                        got.end.latitude_degrees(),
                        got.end.longitude_degrees()
                    )
                });
            }
            Err(e) => failures.fail(format!("line {}: unexpected error {e:?}", row.line)),
        }
    }
    failures.finish(800);
}

#[test]
fn geodesic_direct_final_azimuth_within_1e_9_rad_of_reference() {
    let mut failures = Failures::new("geodesic direct final azimuth", AZIMUTH_TOLERANCE_RAD);
    for row in rows(GEODESIC_DIRECT) {
        // The azimuth at a pole is not defined, and a zero-length leg follows the convention
        // checked in edge_cases.rs.
        if row.f("lat2").abs() == 90.0 || row.f("s12") == 0.0 {
            continue;
        }
        let azimuth = Angle::from_degrees(row.f("azi1"));
        let distance = Distance::from_metres(row.f("s12"));
        if let Ok(got) = geodesic::direct(start(&row), azimuth, distance) {
            let got_rad = got.final_azimuth.radians();
            let expected = row.f("azi2");
            failures.check(
                scaled_azimuth_error(angle_error(got_rad, expected.to_radians()), row.f("s12")),
                || {
                    format!(
                        "line {} {}: got {}°, expected {expected}°",
                        row.line,
                        row.s("case"),
                        got_rad.to_degrees()
                    )
                },
            );
        } else {
            failures.fail(format!("line {}: unexpected error", row.line));
        }
    }
    failures.finish(700);
}

// --- Criterion 3 -------------------------------------------------------------------------------

#[test]
fn rhumb_line_inverse_distance_within_1_mm_of_reference() {
    let mut failures = Failures::new("rhumb line inverse distance", RHUMB_LINE_TOLERANCE_M);
    for row in rows(RHUMB_LINE_INVERSE) {
        let got = rhumb_line::inverse(start(&row), end(&row));
        let expected = row.f("s12");
        failures.check((got.distance.metres() - expected).abs(), || {
            format!(
                "{}: got {} m, expected {expected} m",
                describe(&row),
                got.distance.metres()
            )
        });
    }
    failures.finish(350);
}

#[test]
fn rhumb_line_inverse_course_within_1e_9_rad_of_reference() {
    let mut failures = Failures::new("rhumb line inverse course", AZIMUTH_TOLERANCE_RAD);
    for row in rows(RHUMB_LINE_INVERSE) {
        let got = rhumb_line::inverse(start(&row), end(&row)).course.radians();
        let expected = row.f("azi12");
        failures.check(
            scaled_azimuth_error(angle_error(got, expected.to_radians()), row.f("s12")),
            || {
                format!(
                    "{}: got {}°, expected {expected}°",
                    describe(&row),
                    got.to_degrees()
                )
            },
        );
    }
    failures.finish(350);
}

#[test]
fn rhumb_line_direct_end_position_within_1_mm_of_reference() {
    let mut failures = Failures::new("rhumb line direct end position", RHUMB_LINE_TOLERANCE_M);
    for row in rows(RHUMB_LINE_DIRECT) {
        let course = Angle::from_degrees(row.f("azi12"));
        let distance = Distance::from_metres(row.f("s12"));
        let result: Result<Position, DirectError> =
            rhumb_line::direct(start(&row), course, distance);
        match result {
            Ok(got) => {
                let (lat, lon) = (row.f("lat2"), row.f("lon2"));
                failures.check(chord_to(got, lat, lon), || {
                    format!(
                        "line {} {}: from ({}, {}) course {}° distance {} m got ({}, {}), \
                         expected ({lat}, {lon})",
                        row.line,
                        row.s("case"),
                        row.s("lat1"),
                        row.s("lon1"),
                        row.s("azi12"),
                        row.s("s12"),
                        got.latitude_degrees(),
                        got.longitude_degrees()
                    )
                });
            }
            Err(e) => failures.fail(format!(
                "line {} {}: unexpected error {e:?}",
                row.line,
                row.s("case")
            )),
        }
    }
    failures.finish(350);
}

// --- Criterion 7 -------------------------------------------------------------------------------

#[test]
fn cross_track_within_1_mm_of_intercept_reference_and_positive_to_starboard() {
    let mut failures = Failures::new("cross-track distance", LEG_TOLERANCE_M);
    for row in rows(LEGS) {
        let p = pos(row.f("plat"), row.f("plon"));
        let got = leg(&row).cross_track(p).metres();
        let expected = row.f("cross_track");
        failures.check((got - expected).abs(), || {
            format!("{}: got {got} m, expected {expected} m", describe_leg(&row))
        });
    }
    failures.finish(440);
}

#[test]
fn along_track_within_1_mm_of_intercept_reference() {
    let mut failures = Failures::new("along-track distance", LEG_TOLERANCE_M);
    for row in rows(LEGS) {
        let p = pos(row.f("plat"), row.f("plon"));
        let got = leg(&row).along_track(p).metres();
        let expected = row.f("along_track");
        failures.check((got - expected).abs(), || {
            format!("{}: got {got} m, expected {expected} m", describe_leg(&row))
        });
    }
    failures.finish(440);
}

#[test]
fn cross_track_sign_matches_reference_side_of_the_leg() {
    // The sign convention on its own, so a sign error is reported as such: positions more than
    // 1 m off a leg of non-zero length must be on the reference side.
    let mut failures = Failures::new("cross-track sign", 0.0);
    for row in rows(LEGS) {
        let expected = row.f("cross_track");
        if row.s("case") == "zero_length" || expected.abs() <= 1.0 {
            continue;
        }
        let p = pos(row.f("plat"), row.f("plon"));
        let got = leg(&row).cross_track(p).metres();
        let wrong_side = if got.signum() == expected.signum() && got != 0.0 {
            0.0
        } else {
            1.0
        };
        failures.check(wrong_side, || {
            format!(
                "{}: got {got} m, expected {expected} m ({})",
                describe_leg(&row),
                if expected > 0.0 { "starboard" } else { "port" }
            )
        });
    }
    failures.finish(400);
}

// --- Criterion 8 -------------------------------------------------------------------------------

#[test]
fn distance_to_segment_within_1_mm_of_reference() {
    let mut failures = Failures::new("distance to segment", LEG_TOLERANCE_M);
    for row in rows(LEGS) {
        let p = pos(row.f("plat"), row.f("plon"));
        let got = leg(&row).distance_to(p).distance.metres();
        let expected = row.f("segment_distance");
        failures.check((got - expected).abs(), || {
            format!("{}: got {got} m, expected {expected} m", describe_leg(&row))
        });
    }
    failures.finish(440);
}

#[test]
fn closest_point_of_segment_within_1_mm_of_reference() {
    let mut failures = Failures::new("closest point of segment", LEG_TOLERANCE_M);
    for row in rows(LEGS) {
        let p = pos(row.f("plat"), row.f("plon"));
        let got = leg(&row).distance_to(p).closest;
        let (lat, lon) = (row.f("closest_lat"), row.f("closest_lon"));
        failures.check(chord_to(got, lat, lon), || {
            format!(
                "{}: got ({}, {}), expected ({lat}, {lon})",
                describe_leg(&row),
                got.latitude_degrees(),
                got.longitude_degrees()
            )
        });
    }
    failures.finish(440);
}

// --- The reference sets themselves ------------------------------------------------------------

/// Guards against truncated or regenerated data silently dropping a case the spec requires.
#[test]
fn reference_sets_cover_every_case_the_spec_lists() {
    let count = |text: &'static str, case: &str, kind: Option<&str>| {
        rows(text)
            .iter()
            .filter(|r| r.s("case") == case && kind.is_none_or(|k| r.s("kind") == k))
            .count()
    };
    for case in [
        "random",
        "short",
        "long",
        "antipodal",
        "equatorial",
        "meridional",
        "polar",
        "antimeridian",
        "coincident",
    ] {
        assert!(
            count(GEODESIC_INVERSE, case, None) >= 4,
            "geodesic inverse: {case}"
        );
        assert!(
            count(GEODESIC_DIRECT, case, None) >= 4,
            "geodesic direct: {case}"
        );
    }
    for case in [
        "random",
        "parallel",
        "meridian",
        "antimeridian",
        "pole_end",
        "coincident",
    ] {
        assert!(
            count(RHUMB_LINE_INVERSE, case, None) >= 3,
            "rhumb line inverse: {case}"
        );
        assert!(
            count(RHUMB_LINE_DIRECT, case, None) >= 3,
            "rhumb line direct: {case}"
        );
    }
    for kind in ["geodesic", "rhumb_line"] {
        for case in [
            "random",
            "short",
            "antimeridian",
            "parallel",
            "meridian",
            "pole_end",
            "zero_length",
        ] {
            assert!(count(LEGS, case, Some(kind)) >= 5, "legs: {kind} {case}");
        }
    }
    // Inside the antipodal zone, and just outside it where azimuths are checked.
    let antipodal: Vec<f64> = rows(GEODESIC_INVERSE)
        .iter()
        .filter(|r| r.s("case") == "antipodal")
        .map(|r| distance_from_antipode_deg(r.f("lat1"), r.f("lon1"), r.f("lat2"), r.f("lon2")))
        .collect();
    assert!(antipodal.iter().filter(|d| **d <= ANTIPODAL_ZONE_M).count() >= 10);
    assert!(antipodal.iter().filter(|d| **d > ANTIPODAL_ZONE_M).count() >= 10);
    // Legs up to 1,000 km, positions up to 100 km away, some feet outside the segment.
    let legs = rows(LEGS);
    assert!(
        legs.iter()
            .all(|r| r.f("cross_track").abs() <= 100_000.0 + 1e-6)
    );
    assert!(
        legs.iter()
            .filter(|r| r.f("segment_distance") > r.f("cross_track").abs() + 1.0)
            .count()
            >= 50
    );
}
