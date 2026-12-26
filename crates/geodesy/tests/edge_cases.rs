//! SPEC-0004 edge cases: coincident points and zero-length legs (criterion 6), the cross-track
//! sign convention (criterion 7) and invalid input (criterion 9).
//!
//! Reference values are from GeodSolve and RhumbSolve (GeographicLib 2.3, `-p 10`); the command
//! is given next to each.

mod common;

use std::f64::consts::{FRAC_PI_2, PI};

use common::{LEG_TOLERANCE_M, RHUMB_LINE_TOLERANCE_M, chord, chord_to, pos, try_pos};
use geodesy::{
    Angle, DirectError, Distance, Leg, LegKind, Position, PositionError, geodesic, rhumb_line,
};

/// Positions used for coincident-point checks: ordinary, on the antimeridian, at the poles.
fn sample_positions() -> Vec<Position> {
    vec![
        pos(0.0, 0.0),
        pos(45.5, -120.25),
        pos(-33.9, 151.2),
        pos(12.5, 180.0),
        pos(-12.5, -180.0),
        pos(89.999_999, 10.0),
        pos(90.0, 0.0),
        pos(-90.0, 30.0),
    ]
}

// --- Criterion 6: coincident positions --------------------------------------------------------

#[test]
fn coincident_positions_have_exactly_zero_geodesic_and_rhumb_line_distance() {
    for p in sample_positions() {
        assert_eq!(geodesic::inverse(p, p).distance.metres(), 0.0, "{p:?}");
        assert_eq!(rhumb_line::inverse(p, p).distance.metres(), 0.0, "{p:?}");
    }
}

#[test]
fn same_pole_given_with_different_longitudes_is_one_position_with_zero_distance() {
    for (a, b) in [
        (pos(90.0, 0.0), pos(90.0, 50.0)),
        (pos(-90.0, -120.0), pos(-90.0, 30.0)),
        (pos(90.0, 180.0), pos(90.0, -179.0)),
    ] {
        assert_eq!(
            geodesic::inverse(a, b).distance.metres(),
            0.0,
            "{a:?} {b:?}"
        );
        assert_eq!(
            rhumb_line::inverse(a, b).distance.metres(),
            0.0,
            "{a:?} {b:?}"
        );
    }
}

#[test]
fn coincident_positions_have_azimuths_and_course_of_zero_by_convention() {
    // Documented on geodesic::inverse and rhumb_line::inverse: 0 rad (true north). GeographicLib
    // itself returns 180° or 0° depending on the hemisphere, and no course at a pole.
    let mut cases: Vec<(Position, Position)> =
        sample_positions().into_iter().map(|p| (p, p)).collect();
    cases.push((pos(90.0, 0.0), pos(90.0, 50.0)));
    for (a, b) in cases {
        let inv = geodesic::inverse(a, b);
        assert_eq!(inv.initial_azimuth.radians(), 0.0, "{a:?} {b:?}: {inv:?}");
        assert_eq!(inv.final_azimuth.radians(), 0.0, "{a:?} {b:?}: {inv:?}");
        let course = rhumb_line::inverse(a, b).course.radians();
        assert_eq!(course, 0.0, "{a:?} {b:?}: course {course}");
    }
}

// --- Criterion 6: zero-length legs ------------------------------------------------------------

/// (leg point, position, geodesic distance between them in metres from
/// `GeodSolve -i -p 10`).
fn zero_leg_cases() -> Vec<(Position, Position, f64)> {
    vec![
        // echo 45 -120 45.3 -119.6 | GeodSolve -i -p 10
        (pos(45.0, -120.0), pos(45.3, -119.6), 45_837.462_196_284_8),
        // echo 0 180 0.2 -179.7 | GeodSolve -i -p 10
        (pos(0.0, 180.0), pos(0.2, -179.7), 40_054.275_328_516_2),
        // echo 90 0 89.5 33 | GeodSolve -i -p 10
        (pos(90.0, 0.0), pos(89.5, 33.0), 55_846.975_448_276_4),
        // echo -33.9 151.2 -34.4 150.1 | GeodSolve -i -p 10
        (pos(-33.9, 151.2), pos(-34.4, 150.1), 115_614.806_670_274_2),
        // echo 12.5 180 12.5 179.9 | GeodSolve -i -p 10
        (pos(12.5, 180.0), pos(12.5, 179.9), 10_869.781_919_084_0),
        // The position on the leg's point.
        (pos(10.0, 20.0), pos(10.0, 20.0), 0.0),
    ]
}

#[test]
fn zero_length_leg_cross_track_equals_distance_to_its_start() {
    for kind in [LegKind::Geodesic, LegKind::RhumbLine] {
        for (point, p, expected) in zero_leg_cases() {
            let got = Leg::new(kind, point, point).cross_track(p).metres();
            assert!(
                (got - expected).abs() <= LEG_TOLERANCE_M,
                "{kind:?} leg at {point:?}, position {p:?}: got {got} m, expected {expected} m"
            );
        }
    }
}

#[test]
fn zero_length_leg_along_track_is_zero() {
    for kind in [LegKind::Geodesic, LegKind::RhumbLine] {
        for (point, p, _) in zero_leg_cases() {
            let leg = Leg::new(kind, point, point);
            assert_eq!(
                leg.along_track(p).metres(),
                0.0,
                "{kind:?} at {point:?}, {p:?}"
            );
            assert_eq!(leg.length().metres(), 0.0, "{kind:?} at {point:?}");
        }
    }
}

#[test]
fn zero_length_leg_distance_is_distance_to_start_and_closest_point_is_start() {
    for kind in [LegKind::Geodesic, LegKind::RhumbLine] {
        for (point, p, expected) in zero_leg_cases() {
            let got = Leg::new(kind, point, point).distance_to(p);
            assert!(
                (got.distance.metres() - expected).abs() <= LEG_TOLERANCE_M,
                "{kind:?} leg at {point:?}, position {p:?}: got {:?}, expected {expected} m",
                got.distance
            );
            assert!(
                chord(got.closest, point) <= LEG_TOLERANCE_M,
                "{kind:?} leg at {point:?}: closest point {:?}",
                got.closest
            );
        }
    }
}

// --- Criterion 7: sign convention -------------------------------------------------------------

#[test]
fn cross_track_is_positive_to_starboard_and_negative_to_port() {
    // echo 0 0.5 -0.1 0.5 | GeodSolve -i -p 10  ->  s12 = 11057.4276949023 (the perpendicular
    // from the equator at 0.5° E is the meridian, by symmetry).
    const EQUATOR_OFFSET: f64 = 11_057.427_694_902_3;
    // (start, end, position, expected sign, expected magnitude if known)
    let cases = [
        // Eastbound along the equator: south is starboard, north is port.
        (
            (0.0, 0.0),
            (0.0, 1.0),
            (-0.1, 0.5),
            1.0,
            Some(EQUATOR_OFFSET),
        ),
        (
            (0.0, 0.0),
            (0.0, 1.0),
            (0.1, 0.5),
            -1.0,
            Some(EQUATOR_OFFSET),
        ),
        // Westbound along the equator: north is starboard.
        (
            (0.0, 1.0),
            (0.0, 0.0),
            (0.1, 0.5),
            1.0,
            Some(EQUATOR_OFFSET),
        ),
        // Eastbound across the antimeridian: south is starboard.
        (
            (0.0, 179.5),
            (0.0, -179.5),
            (-0.1, 180.0),
            1.0,
            Some(EQUATOR_OFFSET),
        ),
        (
            (0.0, 179.5),
            (0.0, -179.5),
            (0.1, -180.0),
            -1.0,
            Some(EQUATOR_OFFSET),
        ),
        // Northbound along a meridian: east is starboard.
        ((0.0, 10.0), (1.0, 10.0), (0.5, 10.1), 1.0, None),
        ((0.0, 10.0), (1.0, 10.0), (0.5, 9.9), -1.0, None),
        // Southbound: west is starboard.
        ((1.0, 10.0), (0.0, 10.0), (0.5, 9.9), 1.0, None),
        // Westbound along the parallel at 45° N: north is starboard.
        ((45.0, 10.0), (45.0, 9.0), (45.1, 9.5), 1.0, None),
        ((45.0, 10.0), (45.0, 9.0), (44.9, 9.5), -1.0, None),
    ];
    for kind in [LegKind::Geodesic, LegKind::RhumbLine] {
        for (a, b, p, sign, magnitude) in cases {
            let leg = Leg::new(kind, pos(a.0, a.1), pos(b.0, b.1));
            let got = leg.cross_track(pos(p.0, p.1)).metres();
            assert!(
                got * sign > 0.0,
                "{kind:?} {a:?} -> {b:?}, position {p:?}: got {got} m, expected sign {sign}"
            );
            // On the equator the geodesic and the rhumb line are the same path.
            if let Some(m) = magnitude {
                assert!(
                    (got.abs() - m).abs() <= LEG_TOLERANCE_M,
                    "{kind:?} {a:?} -> {b:?}, position {p:?}: got {got} m, expected {m} m"
                );
            }
        }
    }
}

// --- Criterion 9: invalid input ---------------------------------------------------------------

#[test]
fn position_from_degrees_rejects_nan() {
    for (lat, lon) in [(f64::NAN, 0.0), (0.0, f64::NAN), (f64::NAN, f64::NAN)] {
        assert_eq!(
            try_pos(lat, lon),
            Err(PositionError::NotFinite),
            "({lat}, {lon})"
        );
    }
}

#[test]
fn position_from_degrees_rejects_infinities() {
    for (lat, lon) in [
        (f64::INFINITY, 0.0),
        (f64::NEG_INFINITY, 0.0),
        (0.0, f64::INFINITY),
        (0.0, f64::NEG_INFINITY),
    ] {
        assert_eq!(
            try_pos(lat, lon),
            Err(PositionError::NotFinite),
            "({lat}, {lon})"
        );
    }
}

#[test]
fn position_from_degrees_rejects_latitude_beyond_90_degrees() {
    for lat in [
        90.0f64.next_up(),
        (-90.0f64).next_down(),
        90.000_000_001,
        -90.5,
        180.0,
        1e300,
        f64::MAX,
    ] {
        assert_eq!(
            try_pos(lat, 0.0),
            Err(PositionError::LatitudeOutOfRange),
            "latitude {lat}"
        );
    }
}

#[test]
fn position_from_radians_rejects_invalid_input() {
    for (lat, lon, expected) in [
        (f64::NAN, 0.0, PositionError::NotFinite),
        (0.0, f64::NAN, PositionError::NotFinite),
        (f64::INFINITY, 0.0, PositionError::NotFinite),
        (0.0, f64::NEG_INFINITY, PositionError::NotFinite),
        // The next double above FRAC_PI_2 is above π/2.
        (FRAC_PI_2.next_up(), 0.0, PositionError::LatitudeOutOfRange),
        (-FRAC_PI_2.next_up(), 0.0, PositionError::LatitudeOutOfRange),
        (PI, 0.0, PositionError::LatitudeOutOfRange),
    ] {
        assert_eq!(
            Position::from_radians(lat, lon),
            Err(expected),
            "({lat}, {lon})"
        );
    }
}

#[test]
fn position_accepts_the_poles_and_keeps_their_longitude() {
    // The longitude at a pole fixes the meridian azimuths there are measured from, as in
    // GeographicLib and the reference data.
    for (lat, lon) in [(90.0, 45.0), (-90.0, -120.0), (90.0, 0.0)] {
        let p = pos(lat, lon);
        assert_eq!(p.latitude_degrees(), lat);
        assert!((p.longitude_degrees() - lon).abs() <= 1e-12, "{p:?}");
    }
    let p = Position::from_radians(FRAC_PI_2, 1.0);
    assert!(p.is_ok(), "{p:?}");
}

#[test]
fn longitude_is_normalised_into_minus_180_exclusive_to_180_inclusive() {
    for (lon, expected) in [
        (180.0, 180.0),
        (-180.0, 180.0),
        (540.0, 180.0),
        (-540.0, 180.0),
        (360.0, 0.0),
        (-360.0, 0.0),
        (190.0, -170.0),
        (-190.0, 170.0),
        (720.5, 0.5),
        (-0.0, 0.0),
        (179.999_999_999, 179.999_999_999),
        (-179.999_999_999, -179.999_999_999),
    ] {
        let got = pos(10.0, lon).longitude_degrees();
        assert!(
            got > -180.0 && got <= 180.0 && (got - expected).abs() <= 1e-9,
            "longitude {lon}: got {got}, expected {expected}"
        );
    }
}

#[test]
fn longitude_in_radians_is_normalised_into_minus_pi_exclusive_to_pi_inclusive() {
    for (lon, expected) in [
        (PI, PI),
        (-PI, PI),
        (3.0 * PI, PI),
        (2.0 * PI, 0.0),
        (-0.5 * PI, -0.5 * PI),
        (1.5 * PI, -0.5 * PI),
    ] {
        let p = Position::from_radians(0.1, lon);
        assert!(p.is_ok(), "longitude {lon}: {p:?}");
        if let Ok(p) = p {
            let got = p.longitude_radians();
            assert!(
                got > -PI && got <= PI && (got - expected).abs() <= 1e-12,
                "longitude {lon}: got {got}, expected {expected}"
            );
        }
    }
}

#[test]
fn degree_and_radian_accessors_agree() {
    let p = pos(-33.9, 151.2);
    assert!((p.latitude_radians() - (-33.9f64).to_radians()).abs() <= 1e-15);
    assert!((p.longitude_radians() - 151.2f64.to_radians()).abs() <= 1e-15);
    assert!((p.latitude_degrees() - -33.9).abs() <= 1e-12);
    assert!((p.longitude_degrees() - 151.2).abs() <= 1e-12);
}

#[test]
fn direct_problems_reject_non_finite_azimuth_course_or_distance() {
    let start = pos(10.0, 20.0);
    let ok_angle = Angle::from_degrees(30.0);
    let ok_distance = Distance::from_metres(1_000.0);
    for (azimuth, distance) in [
        (Angle::from_radians(f64::NAN), ok_distance),
        (Angle::from_radians(f64::INFINITY), ok_distance),
        (ok_angle, Distance::from_metres(f64::NAN)),
        (ok_angle, Distance::from_metres(f64::NEG_INFINITY)),
    ] {
        assert_eq!(
            geodesic::direct(start, azimuth, distance).map(|d| d.end),
            Err(DirectError::NotFinite),
            "geodesic {azimuth:?} {distance:?}"
        );
        assert_eq!(
            rhumb_line::direct(start, azimuth, distance),
            Err(DirectError::NotFinite),
            "rhumb line {azimuth:?} {distance:?}"
        );
    }
}

#[test]
fn rhumb_line_direct_past_a_pole_is_an_error() {
    // From 60° the pole is 3,348 km along the meridian (echo 60 10 90 50 | RhumbSolve -i -p 10);
    // from the equator on course 30° it is 11,549 km (10,001,966 m / cos 30°).
    for (lat, lon, course, distance) in [
        (60.0, 10.0, 0.0, 4.0e6),
        (0.0, 0.0, 30.0, 1.2e7),
        (-60.0, 10.0, 180.0, 4.0e6),
    ] {
        assert_eq!(
            rhumb_line::direct(
                pos(lat, lon),
                Angle::from_degrees(course),
                Distance::from_metres(distance)
            ),
            Err(DirectError::BeyondPole),
            "({lat}, {lon}) course {course}° distance {distance} m"
        );
    }
}

#[test]
fn rhumb_line_direct_from_a_pole_due_south_reaches_the_reference_latitude() {
    // echo 90 0 180 1000000 | RhumbSolve -p 10  ->  81.046232815950617 nan. RhumbSolve gives no
    // longitude; only the latitude is checked (the chord is taken at the end's own longitude).
    let got = rhumb_line::direct(
        pos(90.0, 0.0),
        Angle::from_degrees(180.0),
        Distance::from_metres(1.0e6),
    );
    assert!(got.is_ok(), "{got:?}");
    if let Ok(end) = got {
        let miss = chord_to(end, 81.046_232_815_950_62, end.longitude_degrees());
        assert!(
            miss <= RHUMB_LINE_TOLERANCE_M,
            "got {end:?}, {miss} m from the reference"
        );
    }
}

// --- Criterion 7: very short legs -------------------------------------------------------------

/// A point `metres` from `from` at `azimuth`, clockwise from north in degrees.
fn away(from: Position, azimuth: f64, metres: f64) -> Position {
    geodesic::direct(
        from,
        Angle::from_degrees(azimuth),
        Distance::from_metres(metres),
    )
    .expect("finite input")
    .end
}

/// Latitudes and azimuths spread over the globe, up to and including a pole.
fn short_leg_starts() -> impl Iterator<Item = (Position, f64)> {
    [0.0, 45.0, -60.0, 89.0, 89.999_99, 90.0]
        .into_iter()
        .flat_map(|latitude| {
            (0..360).map(move |i| {
                let azimuth = f64::from(i) + 0.137;
                (pos(latitude, 3.0 * f64::from(i) - 540.0), azimuth)
            })
        })
}

#[test]
fn a_one_metre_leg_holds_the_cross_track_accuracy_up_to_a_pole() {
    const OFF: f64 = 100_000.0;
    for (start, azimuth) in short_leg_starts() {
        let leg = Leg::geodesic(start, away(start, azimuth, 1.0));
        let abeam = away(start, azimuth + 90.0, OFF);
        let cross = leg.cross_track(abeam).metres();
        let along = leg.along_track(abeam).metres();
        assert!(
            (cross - OFF).abs() <= LEG_TOLERANCE_M && along.abs() <= LEG_TOLERANCE_M,
            "{start:?} azimuth {azimuth}: cross {cross}, along {along}"
        );
    }
}

#[test]
fn a_leg_under_a_centimetre_still_gives_the_distance_to_its_segment() {
    for (start, azimuth) in short_leg_starts() {
        for length in [1e-6, 1e-3, 1e-2] {
            let end = away(start, azimuth, length);
            let p = away(start, azimuth + 40.0, 100_000.0);
            let from_start = geodesic::inverse(start, p).distance.metres();
            for leg in [Leg::geodesic(start, end), Leg::rhumb_line(start, end)] {
                let got = leg.distance_to(p).distance.metres();
                assert!(
                    (got - from_start).abs() <= length + LEG_TOLERANCE_M,
                    "{leg:?}: {got} m, start is {from_start} m away"
                );
            }
        }
    }
}

// --- Criterion 11: both offsets from one call ---------------------------------------------------

#[test]
fn offsets_of_a_zero_length_leg_are_the_distance_to_its_start_and_zero_along() {
    for kind in [LegKind::Geodesic, LegKind::RhumbLine] {
        for (point, p, _) in zero_leg_cases() {
            let got = Leg::new(kind, point, point).offsets(p);
            assert_eq!(got.cross_track, geodesic::inverse(point, p).distance);
            assert_eq!(got.along_track, Distance::ZERO);
        }
    }
}
