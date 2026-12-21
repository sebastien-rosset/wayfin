//! Polar tests for SPEC-0004 criterion 3 and 9, added after review found rhumb lines inaccurate
//! within about 100 m of a pole. Reference values: RhumbSolve 2.3, `-p 12` (inverse) and `-p 15`
//! (direct), run as `echo "lat1 lon1 lat2 lon2" | RhumbSolve -i -p 12` and
//! `echo "0 0 45 s" | RhumbSolve -p 15`.

use super::*;

const WGS84_A: f64 = 6_378_137.0;

fn pos(lat: f64, lon: f64) -> Position {
    Position::from_degrees(lat, lon).expect("valid test position")
}

/// Straight-line distance between a position and a latitude and longitude, on WGS84.
fn chord(a: Position, lat: f64, lon: f64) -> f64 {
    let ecef = |lat: f64, lon: f64| {
        let (lat, lon) = (lat.to_radians(), lon.to_radians());
        let n = WGS84_A / (1.0 - E2 * lat.sin().powi(2)).sqrt();
        [
            n * lat.cos() * lon.cos(),
            n * lat.cos() * lon.sin(),
            n * (1.0 - E2) * lat.sin(),
        ]
    };
    let (p, q) = (
        ecef(a.latitude_degrees(), a.longitude_degrees()),
        ecef(lat, lon),
    );
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
}

#[test]
fn inverse_within_1_mm_and_1e_9_rad_of_reference_near_a_pole() {
    // (lat1, lon1, lat2, lon2, course in degrees, distance in metres)
    let cases: [(f64, f64, f64, f64, f64, f64); 6] = [
        (
            0.0,
            0.0,
            89.999999,
            30.0,
            1.616_806_103_419_105,
            10_005_949.165_969_003,
        ),
        (
            0.0,
            0.0,
            89.999_999_9,
            30.0,
            1.438_356_213_488_576,
            10_005_118.232_433_706,
        ),
        (
            -45.0,
            0.0,
            -89.999999,
            170.0,
            170.469_970_042_856_2,
            5_087_230.303_184_885,
        ),
        (
            -89.972,
            -159.75,
            89.988,
            22.09,
            -10.093_648_348_710_627,
            20_313_869.283_430_845,
        ),
        (
            0.0,
            0.0,
            89.99999,
            -150.0,
            -9.153_461_507_274_221,
            10_130_974.437_572_634,
        ),
        (
            60.0,
            10.0,
            -89.9999,
            -169.9,
            -168.370_422_632_483_18,
            17_005_120.079_403_385,
        ),
    ];
    for (lat1, lon1, lat2, lon2, course, distance) in cases {
        let got = inverse(pos(lat1, lon1), pos(lat2, lon2));
        let label = format!("({lat1}, {lon1}) -> ({lat2}, {lon2})");
        assert!(got.distance.metres().is_finite(), "{label}: {got:?}");
        assert!(
            (got.distance.metres() - distance).abs() <= 1e-3,
            "{label}: distance {} expected {distance}",
            got.distance.metres()
        );
        let error = (got.course.radians() - course.to_radians()).abs();
        assert!(error <= 1e-9, "{label}: course error {error} rad");
    }
}

#[test]
fn direct_within_1_mm_of_reference_and_never_fails_close_to_a_pole() {
    // From (0, 0) on course 45°; the pole is 10,001,965.729312722 / cos 45° along the line.
    // (distance in metres, expected latitude, expected longitude)
    let cases = [
        (
            14_144_914.170_571_392,
            89.999_991_046_965_96,
            -142.745_162_077_806_75,
        ),
        (
            14_144_915.443_363_6,
            89.999_999_104_696_6,
            -10.816_754_369_996_715,
        ),
        (
            14_144_915.570_642_82,
            89.999_999_910_469_65,
            121.111_647_094_217_92,
        ),
        (
            14_144_915.584_770_812,
            89.999_999_999_910_46,
            156.887_306_823_629_16,
        ),
        (
            14_144_915.584_782_125,
            89.999_999_999_982_08,
            -110.916_784_905_389_7,
        ),
    ];
    for (distance, lat, lon) in cases {
        let got = direct(
            pos(0.0, 0.0),
            Angle::from_degrees(45.0),
            Distance::from_metres(distance),
        );
        let Ok(end) = got else {
            panic!("distance {distance}: {got:?}");
        };
        let miss = chord(end, lat, lon);
        assert!(
            miss <= 1e-3,
            "distance {distance}: {end:?} is {miss} m from the reference"
        );
    }
}

#[test]
fn inverse_and_direct_are_finite_for_positions_a_few_millimetres_from_a_pole() {
    for offset_deg in [1e-6, 1e-8, 1e-9, 1e-10, 1e-12, 1e-13] {
        let near = pos(90.0 - offset_deg, 40.0);
        let r = inverse(pos(10.0, -30.0), near);
        assert!(
            r.distance.metres().is_finite(),
            "offset {offset_deg}: {r:?}"
        );
        assert!(r.course.radians().is_finite(), "offset {offset_deg}: {r:?}");
        let back = direct(pos(10.0, -30.0), r.course, r.distance);
        assert!(back.is_ok(), "offset {offset_deg}: {back:?}");
    }
}

#[test]
fn path_limits_are_the_distances_along_the_line_to_each_pole() {
    // echo "60 10 90 50" | RhumbSolve -i -p 12 and echo "60 10 -90 50" | RhumbSolve -i -p 12.
    let (north, south) = (3_347_892.909_822_210_7, 16_656_038.548_803_233);
    let start = pos(60.0, 10.0);
    let near = |got: f64, expected: f64| (got - expected).abs() <= 1e-3;

    let (lo, hi) = path_limits(start, Angle::from_degrees(0.0));
    assert!(near(lo, -south) && near(hi, north), "{lo} {hi}");
    let (lo, hi) = path_limits(start, Angle::from_degrees(180.0));
    assert!(near(lo, -north) && near(hi, south), "{lo} {hi}");
    // On a course of 45° the distances grow by 1 / cos 45°.
    let (lo, hi) = path_limits(start, Angle::from_degrees(45.0));
    let k = core::f64::consts::SQRT_2;
    assert!(near(lo, -south * k) && near(hi, north * k), "{lo} {hi}");
    // Along a parallel the line never reaches a pole.
    let (lo, hi) = path_limits(start, Angle::from_degrees(90.0));
    assert!(lo < -1e15 && hi > 1e15, "{lo} {hi}");
}

/// Found by the fuzz target (ADR-0023): two positions on the equator side of the world whose
/// latitudes differ by a subnormal amount made the inverse return NaN, because both the meridian
/// arc and the isometric-latitude difference vanish and their ratio is 0/0. A line that is
/// parallel to the equator to within 1e-200 rad is a parallel.
#[test]
fn inverse_is_finite_and_accurate_when_latitudes_differ_by_a_subnormal_amount() {
    // The failing fuzz input: latitudes 3.16e-322 and 3.5e-323 degrees, longitudes 0 and -180.
    let r = inverse(pos(3.16e-322, 0.0), pos(3.5e-323, -180.0));
    let half_equator = core::f64::consts::PI * WGS84_A;
    assert!(
        (r.distance.metres() - half_equator).abs() < 1e-3,
        "{}",
        r.distance.metres()
    );
    assert!((r.course.radians().abs() - core::f64::consts::FRAC_PI_2).abs() < 1e-12);

    // Sweep the size of the latitude difference, in both directions, across the equator and away
    // from it: the distance along the equator for a 179.9° longitude difference does not depend
    // on it, to within the 1 mm the rest of the crate keeps.
    let expected = 179.9_f64.to_radians() * WGS84_A;
    for exp in (-324..=-100).step_by(4) {
        let tiny = 10f64.powi(exp);
        for (la, lb) in [(tiny, 0.0), (0.0, tiny), (tiny, 2.0 * tiny), (-tiny, tiny)] {
            let r = inverse(pos(la, 0.0), pos(lb, 179.9));
            assert!(
                (r.distance.metres() - expected).abs() < 1e-3,
                "{la:e} {lb:e}: {}",
                r.distance.metres()
            );
            assert!(
                (r.course.radians().abs() - core::f64::consts::FRAC_PI_2).abs() < 1e-12,
                "{la:e} {lb:e}: {}",
                r.course.radians()
            );
        }
    }
}
