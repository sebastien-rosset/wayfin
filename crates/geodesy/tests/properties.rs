//! SPEC-0004 property tests (criteria 4, 5, 8, 9 and 10).
//!
//! Where a property could hold trivially for a function that returns zeros (two zero results
//! are equal, a zero is finite), the test adds a guard that any correct result satisfies, such
//! as "a geodesic is never shorter than the chord between its ends".

mod common;

use std::f64::consts::{FRAC_PI_2, PI};

use common::{
    AZIMUTH_TOLERANCE_RAD, GEODESIC_TOLERANCE_M, LEG_TOLERANCE_M, RHUMB_LINE_TOLERANCE_M,
    angle_error, chord, pos,
};
use geodesy::{
    Angle, DirectError, Distance, Leg, LegKind, Position, PositionError, geodesic, rhumb_line,
};
use proptest::prelude::*;

// --- Strategies -------------------------------------------------------------------------------

/// Any valid latitude in degrees, with the poles and the equator often.
fn latitude() -> impl Strategy<Value = f64> {
    prop_oneof![
        8 => -90.0..=90.0f64,
        1 => Just(90.0),
        1 => Just(-90.0),
        1 => Just(0.0),
    ]
}

/// Any longitude in degrees, with both spellings of the antimeridian and 0 often.
fn longitude() -> impl Strategy<Value = f64> {
    prop_oneof![
        8 => -180.0..=180.0f64,
        1 => Just(180.0),
        1 => Just(-180.0),
        1 => Just(0.0),
    ]
}

/// Any valid position.
fn position() -> impl Strategy<Value = Position> {
    (latitude(), longitude()).prop_map(|(lat, lon)| pos(lat, lon))
}

/// A pair of positions that are nearly antipodal or very close together.
fn awkward_pair() -> impl Strategy<Value = (Position, Position)> {
    (
        -90.0..=90.0f64,
        -180.0..=180.0f64,
        -0.05..=0.05f64,
        -0.05..=0.05f64,
        any::<bool>(),
    )
        .prop_map(|(lat, lon, dlat, dlon, antipodal)| {
            let (lat2, lon2) = if antipodal {
                (-lat + dlat, lon + 180.0 + dlon)
            } else {
                (lat + dlat * 1e-3, lon + dlon * 1e-3)
            };
            (pos(lat, lon), pos(lat2.clamp(-90.0, 90.0), lon2))
        })
}

/// Any finite azimuth in radians, including values beyond a full turn.
fn azimuth() -> impl Strategy<Value = f64> {
    prop_oneof![
        4 => -PI..=PI,
        1 => -20.0..=20.0f64,
        1 => Just(0.0),
        1 => Just(PI),
        1 => Just(FRAC_PI_2),
    ]
}

/// Any distance up to once round the Earth, either sign.
fn distance() -> impl Strategy<Value = f64> {
    prop_oneof![
        4 => -4.0e7..=4.0e7f64,
        2 => 0.0..=1.0e3f64,
        1 => Just(0.0),
        1 => Just(2.0e7),
    ]
}

fn kind() -> impl Strategy<Value = LegKind> {
    prop_oneof![Just(LegKind::Geodesic), Just(LegKind::RhumbLine)]
}

/// A leg and a position near the antimeridian, and a longitude shift that moves both away
/// from it. Legs are up to about 900 km long.
#[derive(Debug, Clone, Copy)]
struct Crossing {
    lat1: f64,
    lon1: f64,
    lat2: f64,
    lon2: f64,
    plat: f64,
    plon: f64,
    eastbound: bool,
    shift: f64,
}

fn crossing() -> impl Strategy<Value = Crossing> {
    (
        (-80.0..=80.0f64, -4.0..=4.0f64),
        (0.0..=4.0f64, 0.01..=4.0f64),
        any::<bool>(),
        (-1.0..=1.0f64, -1.0..=1.0f64),
        150.0..=210.0f64,
    )
        .prop_map(
            |((lat, dlat), (u1, u2), eastbound, (pdlat, pdlon), shift)| {
                // West of the antimeridian is 180 - u1 (u1 = 0 is on it), east is -180 + u2.
                let (lat_w, lat_e) = (lat, (lat + dlat).clamp(-85.0, 85.0));
                let (lon_w, lon_e) = (180.0 - u1, -180.0 + u2);
                let ((lat1, lon1), (lat2, lon2)) = if eastbound {
                    ((lat_w, lon_w), (lat_e, lon_e))
                } else {
                    ((lat_e, lon_e), (lat_w, lon_w))
                };
                Crossing {
                    lat1,
                    lon1,
                    lat2,
                    lon2,
                    plat: (0.5 * (lat1 + lat2) + pdlat).clamp(-89.0, 89.0),
                    plon: 180.0 + pdlon,
                    eastbound,
                    shift,
                }
            },
        )
}

/// A leg up to about 630 km long (sometimes along a parallel or a meridian, sometimes of zero
/// length) and a position up to about 700 km from it.
fn leg_and_position() -> impl Strategy<Value = (Leg, Position)> {
    let offset = || prop_oneof![6 => -4.0..=4.0f64, 1 => Just(0.0)];
    (
        kind(),
        -75.0..=75.0f64,
        longitude(),
        offset(),
        offset(),
        -6.0..=6.0f64,
        -6.0..=6.0f64,
    )
        .prop_map(|(kind, lat, lon, dlat, dlon, plat, plon)| {
            let leg = Leg::new(kind, pos(lat, lon), pos(lat + dlat, lon + dlon));
            (leg, pos(lat + plat, lon + plon))
        })
}

fn shifted(p: Position, shift: f64) -> Position {
    pos(p.latitude_degrees(), p.longitude_degrees() + shift)
}

fn is_valid(p: Position) -> bool {
    let (lat, lon) = (p.latitude_degrees(), p.longitude_degrees());
    let (lat_r, lon_r) = (p.latitude_radians(), p.longitude_radians());
    lat.abs() <= 90.0
        && lon > -180.0
        && lon <= 180.0
        && lat_r.abs() <= FRAC_PI_2
        && lon_r > -PI
        && lon_r <= PI
}

/// Positions along a leg, `n` + 1 of them evenly spaced, found with the crate's direct solvers.
#[allow(clippy::panic, reason = "a test helper reports a failure by panicking")]
fn samples(leg: &Leg, n: usize) -> Vec<Position> {
    let (start, end) = (leg.start(), leg.end());
    let (azimuth, length) = match leg.kind() {
        LegKind::Geodesic => {
            let inv = geodesic::inverse(start, end);
            (inv.initial_azimuth, inv.distance.metres())
        }
        LegKind::RhumbLine => {
            let inv = rhumb_line::inverse(start, end);
            (inv.course, inv.distance.metres())
        }
    };
    (0..=n)
        .map(|i| {
            let s = Distance::from_metres(length * i as f64 / n as f64);
            let p = match leg.kind() {
                LegKind::Geodesic => geodesic::direct(start, azimuth, s).map(|d| d.end),
                LegKind::RhumbLine => rhumb_line::direct(start, azimuth, s),
            };
            match p {
                Ok(p) => p,
                Err(e) => panic!("sampling {leg:?} at {} m: {e:?}", s.metres()),
            }
        })
        .collect()
}

// --- Criterion 4 -------------------------------------------------------------------------------

proptest! {
    #[test]
    fn inverse_then_direct_lands_within_0_1_mm_of_second_position(
        a in position(),
        b in position(),
    ) {
        let inv = geodesic::inverse(a, b);
        let out = geodesic::direct(a, inv.initial_azimuth, inv.distance);
        prop_assert!(out.is_ok(), "direct failed: {:?}", out);
        if let Ok(out) = out {
            let miss = chord(out.end, b);
            prop_assert!(miss <= GEODESIC_TOLERANCE_M, "missed {:?} by {} m, got {:?}", b, miss, out.end);
        }
    }

    #[test]
    fn inverse_then_direct_round_trip_holds_for_nearly_antipodal_and_very_close_pairs(
        (a, b) in awkward_pair(),
    ) {
        let inv = geodesic::inverse(a, b);
        let out = geodesic::direct(a, inv.initial_azimuth, inv.distance);
        prop_assert!(out.is_ok(), "direct failed: {:?}", out);
        if let Ok(out) = out {
            let miss = chord(out.end, b);
            prop_assert!(miss <= GEODESIC_TOLERANCE_M, "missed {:?} by {} m, got {:?}", b, miss, out.end);
        }
    }
}

// --- Criterion 5 -------------------------------------------------------------------------------

proptest! {
    #[test]
    fn antimeridian_geodesic_inverse_equals_result_for_leg_rotated_off_it(c in crossing()) {
        let (a, b) = (pos(c.lat1, c.lon1), pos(c.lat2, c.lon2));
        let (ra, rb) = (shifted(a, c.shift), shifted(b, c.shift));
        let (x, y) = (geodesic::inverse(a, b), geodesic::inverse(ra, rb));
        prop_assert!(x.distance.metres() >= chord(a, b) - 1e-6, "shorter than the chord: {:?}", x);
        prop_assert!((x.distance.metres() - y.distance.metres()).abs() <= GEODESIC_TOLERANCE_M,
            "distance {:?} vs rotated {:?}", x, y);
        prop_assert!(angle_error(x.initial_azimuth.radians(), y.initial_azimuth.radians())
            <= AZIMUTH_TOLERANCE_RAD, "initial azimuth {:?} vs rotated {:?}", x, y);
        prop_assert!(angle_error(x.final_azimuth.radians(), y.final_azimuth.radians())
            <= AZIMUTH_TOLERANCE_RAD, "final azimuth {:?} vs rotated {:?}", x, y);
    }

    #[test]
    fn antimeridian_geodesic_direct_equals_result_for_start_rotated_off_it(
        c in crossing(),
        turn in (std::f64::consts::FRAC_PI_6)..=(5.0 * std::f64::consts::FRAC_PI_6),
        s in 1.0e3..=1.0e6f64,
    ) {
        let a = pos(c.lat1, c.lon1);
        let azimuth = Angle::from_radians(if c.eastbound { turn } else { -turn });
        let distance = Distance::from_metres(s);
        let x = geodesic::direct(a, azimuth, distance);
        let y = geodesic::direct(shifted(a, c.shift), azimuth, distance);
        prop_assert!(x.is_ok() && y.is_ok(), "{:?} {:?}", x, y);
        if let (Ok(x), Ok(y)) = (x, y) {
            prop_assert!(chord(a, x.end) >= 0.5 * s, "end {:?} too close to start", x.end);
            let miss = chord(shifted(x.end, c.shift), y.end);
            prop_assert!(miss <= GEODESIC_TOLERANCE_M, "ends differ by {} m: {:?} {:?}", miss, x, y);
            prop_assert!(angle_error(x.final_azimuth.radians(), y.final_azimuth.radians())
                <= AZIMUTH_TOLERANCE_RAD, "final azimuth {:?} vs rotated {:?}", x, y);
        }
    }

    #[test]
    fn antimeridian_rhumb_line_inverse_and_direct_equal_results_for_rotated_leg(
        c in crossing(),
        turn in (std::f64::consts::FRAC_PI_3)..=(2.0 * std::f64::consts::FRAC_PI_3),
        s in 1.0e3..=1.0e6f64,
    ) {
        let (a, b) = (pos(c.lat1, c.lon1), pos(c.lat2, c.lon2));
        let (ra, rb) = (shifted(a, c.shift), shifted(b, c.shift));
        let (x, y) = (rhumb_line::inverse(a, b), rhumb_line::inverse(ra, rb));
        prop_assert!(x.distance.metres() >= chord(a, b) - 1e-6, "shorter than the chord: {:?}", x);
        prop_assert!((x.distance.metres() - y.distance.metres()).abs() <= RHUMB_LINE_TOLERANCE_M,
            "distance {:?} vs rotated {:?}", x, y);
        prop_assert!(angle_error(x.course.radians(), y.course.radians()) <= AZIMUTH_TOLERANCE_RAD,
            "course {:?} vs rotated {:?}", x, y);

        let course = Angle::from_radians(if c.eastbound { turn } else { -turn });
        let distance = Distance::from_metres(s);
        let (x, y) = (rhumb_line::direct(a, course, distance), rhumb_line::direct(ra, course, distance));
        prop_assert!(x.is_ok() && y.is_ok(), "{:?} {:?}", x, y);
        if let (Ok(x), Ok(y)) = (x, y) {
            prop_assert!(chord(a, x) >= 0.5 * s, "end {:?} too close to start", x);
            let miss = chord(shifted(x, c.shift), y);
            prop_assert!(miss <= RHUMB_LINE_TOLERANCE_M, "ends differ by {} m: {:?} {:?}", miss, x, y);
        }
    }

    #[test]
    fn antimeridian_leg_distances_equal_results_for_leg_rotated_off_it(c in crossing(), kind in kind()) {
        let (a, b, p) = (pos(c.lat1, c.lon1), pos(c.lat2, c.lon2), pos(c.plat, c.plon));
        let leg = Leg::new(kind, a, b);
        let rotated = Leg::new(kind, shifted(a, c.shift), shifted(b, c.shift));
        let rp = shifted(p, c.shift);

        let (x, y) = (leg.cross_track(p).metres(), rotated.cross_track(rp).metres());
        prop_assert!((x - y).abs() <= LEG_TOLERANCE_M, "cross-track {} vs rotated {}", x, y);
        let (x, y) = (leg.along_track(p).metres(), rotated.along_track(rp).metres());
        prop_assert!((x - y).abs() <= LEG_TOLERANCE_M, "along-track {} vs rotated {}", x, y);

        let (x, y) = (leg.distance_to(p), rotated.distance_to(rp));
        prop_assert!(chord(p, x.closest) <= x.distance.metres() + LEG_TOLERANCE_M,
            "closest point {:?} is farther than the distance {:?}", x.closest, x.distance);
        prop_assert!((x.distance.metres() - y.distance.metres()).abs() <= LEG_TOLERANCE_M,
            "distance to segment {:?} vs rotated {:?}", x, y);
        let miss = chord(shifted(x.closest, c.shift), y.closest);
        prop_assert!(miss <= LEG_TOLERANCE_M, "closest points differ by {} m: {:?} {:?}", miss, x, y);
    }
}

// --- Criterion 8 -------------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn distance_to_segment_matches_brute_force_sampling((leg, p) in leg_and_position()) {
        const N: usize = 400;
        let got = leg.distance_to(p);
        let d = got.distance.metres();
        prop_assert!(chord(p, got.closest) <= d + LEG_TOLERANCE_M,
            "closest point {:?} is farther than the distance {} m", got.closest, d);
        let to_closest = geodesic::inverse(p, got.closest).distance.metres();
        prop_assert!((to_closest - d).abs() <= LEG_TOLERANCE_M,
            "distance {} m but the closest point is {} m away", d, to_closest);

        let points = samples(&leg, N);
        let nearest = points
            .iter()
            .map(|q| geodesic::inverse(p, *q).distance.metres())
            .fold(f64::INFINITY, f64::min);
        let spacing = match points.as_slice() {
            [first, second, ..] => geodesic::inverse(*first, *second).distance.metres(),
            _ => 0.0,
        };
        prop_assert!(d <= nearest + LEG_TOLERANCE_M,
            "a sampled point is closer: {} m vs {} m", nearest, d);
        prop_assert!(d >= nearest - 0.5 * spacing - LEG_TOLERANCE_M,
            "distance {} m is below what sampling allows ({} m, spacing {} m)", d, nearest, spacing);
    }

    #[test]
    fn closest_point_lies_on_the_segment((leg, p) in leg_and_position()) {
        let got = leg.distance_to(p);
        let c = got.closest;
        prop_assert!(chord(p, c) <= got.distance.metres() + LEG_TOLERANCE_M,
            "closest point {:?} is farther than the distance {:?}", c, got.distance);
        let length = leg.length().metres();
        let cross = leg.cross_track(c).metres();
        let along = leg.along_track(c).metres();
        prop_assert!(cross.abs() <= LEG_TOLERANCE_M, "closest point is {} m off the leg", cross);
        prop_assert!((-LEG_TOLERANCE_M..=length + LEG_TOLERANCE_M).contains(&along),
            "closest point is {} m along a leg of {} m", along, length);
        if leg.kind() == LegKind::Geodesic {
            let via = geodesic::inverse(leg.start(), c).distance.metres()
                + geodesic::inverse(c, leg.end()).distance.metres();
            prop_assert!(via <= length + LEG_TOLERANCE_M,
                "start -> closest -> end is {} m, the leg {} m", via, length);
        }
    }

    #[test]
    fn foot_outside_segment_gives_distance_to_nearer_end_point(
        kind in kind(),
        (lat0, lon0) in (-70.0..=65.0f64, -180.0..=180.0f64),
        span in 0.1..=4.0f64,
        northbound in any::<bool>(),
        beyond_north in any::<bool>(),
        (past, off) in (0.05..=3.0f64, -0.5..=0.5f64),
    ) {
        // A leg along a meridian, and a position past one of its ends: the foot of the
        // perpendicular lies outside the segment whatever the crate computes.
        let (south, north) = (pos(lat0, lon0), pos(lat0 + span, lon0));
        let leg = if northbound { Leg::new(kind, south, north) } else { Leg::new(kind, north, south) };
        let (p, near, far) = if beyond_north {
            (pos(lat0 + span + past, lon0 + off), north, south)
        } else {
            (pos(lat0 - past, lon0 + off), south, north)
        };
        let got = leg.distance_to(p);
        prop_assert!(chord(p, got.closest) <= got.distance.metres() + LEG_TOLERANCE_M,
            "closest point {:?} is farther than the distance {:?}", got.closest, got.distance);
        prop_assert!(chord(got.closest, near) <= LEG_TOLERANCE_M,
            "closest point {:?} is not the nearer end point {:?}", got.closest, near);
        let to_near = geodesic::inverse(p, near).distance.metres();
        let to_far = geodesic::inverse(p, far).distance.metres();
        prop_assert!((got.distance.metres() - to_near).abs() <= LEG_TOLERANCE_M,
            "distance {:?}, nearer end point {} m", got.distance, to_near);
        prop_assert!(to_near <= to_far, "nearer end point {} m, other {} m", to_near, to_far);
    }
}

// --- Criterion 9 -------------------------------------------------------------------------------

proptest! {
    #[test]
    fn no_function_panics_or_returns_nan_for_valid_positions(
        a in position(),
        b in position(),
        p in position(),
        az in azimuth(),
        s in distance(),
    ) {
        let azimuth = Angle::from_radians(az);
        let distance = Distance::from_metres(s);

        let inv = geodesic::inverse(a, b);
        prop_assert!(inv.distance.metres().is_finite() && inv.distance.metres() >= 0.0, "{:?}", inv);
        prop_assert!(inv.initial_azimuth.radians().is_finite(), "{:?}", inv);
        prop_assert!(inv.final_azimuth.radians().is_finite(), "{:?}", inv);

        match geodesic::direct(a, azimuth, distance) {
            Ok(d) => {
                prop_assert!(is_valid(d.end), "invalid end {:?}", d.end);
                prop_assert!(d.final_azimuth.radians().is_finite(), "{:?}", d);
            }
            Err(e) => prop_assert!(false, "valid input rejected: {:?}", e),
        }

        let inv = rhumb_line::inverse(a, b);
        prop_assert!(inv.distance.metres().is_finite() && inv.distance.metres() >= 0.0, "{:?}", inv);
        prop_assert!(inv.course.radians().is_finite(), "{:?}", inv);

        match rhumb_line::direct(a, azimuth, distance) {
            Ok(end) => prop_assert!(is_valid(end), "invalid end {:?}", end),
            // The only acceptable failure for finite input: the line would pass a pole.
            Err(e) => prop_assert_eq!(e, DirectError::BeyondPole),
        }

        for leg in [Leg::geodesic(a, b), Leg::rhumb_line(a, b)] {
            let length = leg.length().metres();
            prop_assert!(length.is_finite() && length >= 0.0, "{:?}: length {}", leg, length);
            prop_assert!(leg.cross_track(p).metres().is_finite(), "{:?}: cross-track", leg);
            prop_assert!(leg.along_track(p).metres().is_finite(), "{:?}: along-track", leg);
            let d = leg.distance_to(p);
            prop_assert!(d.distance.metres().is_finite() && d.distance.metres() >= 0.0, "{:?}: {:?}", leg, d);
            prop_assert!(is_valid(d.closest), "{:?}: invalid closest point {:?}", leg, d.closest);
        }
    }

    #[test]
    fn position_from_degrees_accepts_exactly_the_valid_inputs(
        lat in prop_oneof![any::<f64>(), -90.5..=90.5f64, Just(90.0), Just(-90.0), Just(f64::NAN)],
        lon in prop_oneof![any::<f64>(), -1.0e6..=1.0e6f64, Just(180.0), Just(-180.0), Just(f64::INFINITY)],
    ) {
        let finite = lat.is_finite() && lon.is_finite();
        match Position::from_degrees(lat, lon) {
            Ok(p) => {
                prop_assert!(finite && lat.abs() <= 90.0, "accepted ({}, {})", lat, lon);
                prop_assert!(is_valid(p), "invalid {:?} from ({}, {})", p, lat, lon);
                prop_assert!((p.latitude_degrees() - lat).abs() <= 1e-12 * lat.abs().max(1.0),
                    "latitude {} from {}", p.latitude_degrees(), lat);
                let turn = (p.longitude_degrees() - lon.rem_euclid(360.0)).rem_euclid(360.0);
                prop_assert!(turn.min(360.0 - turn) <= 1e-9,
                    "longitude {} from {}", p.longitude_degrees(), lon);
            }
            Err(e) => {
                prop_assert!(!(finite && lat.abs() <= 90.0), "rejected ({}, {}): {:?}", lat, lon, e);
                let expected = if finite { PositionError::LatitudeOutOfRange } else { PositionError::NotFinite };
                prop_assert_eq!(e, expected);
            }
        }
    }

    #[test]
    fn position_from_radians_accepts_exactly_the_valid_inputs(
        lat in prop_oneof![any::<f64>(), -1.6..=1.6f64, Just(FRAC_PI_2), Just(-FRAC_PI_2), Just(f64::NAN)],
        lon in prop_oneof![any::<f64>(), -100.0..=100.0f64, Just(PI), Just(-PI), Just(f64::NEG_INFINITY)],
    ) {
        let finite = lat.is_finite() && lon.is_finite();
        match Position::from_radians(lat, lon) {
            Ok(p) => {
                prop_assert!(finite && lat.abs() <= FRAC_PI_2, "accepted ({}, {})", lat, lon);
                prop_assert!(is_valid(p), "invalid {:?} from ({}, {})", p, lat, lon);
                prop_assert!((p.latitude_radians() - lat).abs() <= 1e-15 * lat.abs().max(1.0),
                    "latitude {} from {}", p.latitude_radians(), lat);
                prop_assert!(angle_error(p.longitude_radians(), lon) <= 1e-12 * lon.abs().max(1.0),
                    "longitude {} from {}", p.longitude_radians(), lon);
            }
            Err(e) => {
                prop_assert!(!(finite && lat.abs() <= FRAC_PI_2), "rejected ({}, {}): {:?}", lat, lon, e);
                let expected = if finite { PositionError::LatitudeOutOfRange } else { PositionError::NotFinite };
                prop_assert_eq!(e, expected);
            }
        }
    }
}

// --- Criterion 10 ------------------------------------------------------------------------------

/// Every output of every function in scope, as bits.
fn all_results(a: Position, b: Position, p: Position, az: f64, s: f64) -> Vec<u64> {
    let mut out = Vec::new();
    let azimuth = Angle::from_radians(az);
    let distance = Distance::from_metres(s);
    let inv = geodesic::inverse(a, b);
    out.extend([
        inv.distance.metres(),
        inv.initial_azimuth.radians(),
        inv.final_azimuth.radians(),
    ]);
    match geodesic::direct(a, azimuth, distance) {
        Ok(d) => out.extend([
            d.end.latitude_radians(),
            d.end.longitude_radians(),
            d.final_azimuth.radians(),
        ]),
        Err(_) => out.push(f64::NAN),
    }
    let inv = rhumb_line::inverse(a, b);
    out.extend([inv.distance.metres(), inv.course.radians()]);
    match rhumb_line::direct(a, azimuth, distance) {
        Ok(e) => out.extend([e.latitude_radians(), e.longitude_radians()]),
        Err(_) => out.push(f64::NAN),
    }
    for leg in [Leg::geodesic(a, b), Leg::rhumb_line(a, b)] {
        let d = leg.distance_to(p);
        out.extend([
            leg.length().metres(),
            leg.cross_track(p).metres(),
            leg.along_track(p).metres(),
            d.distance.metres(),
            d.closest.latitude_radians(),
            d.closest.longitude_radians(),
        ]);
    }
    out.into_iter().map(f64::to_bits).collect()
}

proptest! {
    #[test]
    fn repeated_calls_give_bit_identical_results(
        a in position(),
        b in position(),
        p in position(),
        az in azimuth(),
        s in distance(),
    ) {
        // Guard against a trivially deterministic placeholder: a real result is never shorter
        // than the chord.
        let inv = geodesic::inverse(a, b);
        prop_assert!(inv.distance.metres() >= chord(a, b) - 1e-6, "shorter than the chord: {:?}", inv);
        let first = all_results(a, b, p, az, s);
        let second = all_results(a, b, p, az, s);
        prop_assert_eq!(first, second);
    }
}

// --- Criterion 11 ------------------------------------------------------------------------------

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn offsets_are_bit_identical_to_cross_track_and_along_track(
        a in position(), b in position(), p in position(), kind in kind()
    ) {
        let leg = Leg::new(kind, a, b);
        let got = leg.offsets(p);
        prop_assert_eq!(
            got.cross_track.metres().to_bits(),
            leg.cross_track(p).metres().to_bits()
        );
        prop_assert_eq!(
            got.along_track.metres().to_bits(),
            leg.along_track(p).metres().to_bits()
        );
    }
}
