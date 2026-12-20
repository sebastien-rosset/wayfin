//! Tests for rhumb-line legs that reach high latitudes, added after review. References are
//! brute-force minima over 4,001 points of the segment (RhumbSolve) and then a refinement, with
//! distances from GeodSolve; see the pull request for the script.

use super::*;

fn pos(lat: f64, lon: f64) -> Position {
    Position::from_degrees(lat, lon).expect("valid test position")
}

#[test]
fn rhumb_leg_ending_at_a_pole_has_the_pole_as_closest_point() {
    // GeodSolve: (90, 0) to (89.5, 90) is 55,846.9754482764 m.
    let leg = Leg::rhumb_line(pos(85.0, 0.0), pos(90.0, 0.0));
    let p = pos(89.5, 90.0);
    let near = leg.distance_to(p);
    assert!(
        (near.distance.metres() - 55_846.975_448_276_4).abs() <= 1e-3,
        "{near:?}"
    );
    assert!(
        (near.closest.latitude_degrees() - 90.0).abs() < 1e-9,
        "{near:?}"
    );
    let along = leg.along_track(p).metres();
    assert!(
        (along - leg.length().metres()).abs() <= 1e-3,
        "along-track {along}"
    );
    let cross = leg.cross_track(p).metres();
    assert!(
        (cross.abs() - 55_846.975_448_276_4).abs() <= 1e-3,
        "cross-track {cross}"
    );
}

#[test]
fn rhumb_leg_spiralling_into_a_pole_gives_the_minimum_distance() {
    // Brute force over the segment: 327,473.5906 m at 239,073.362 m along the leg.
    let leg = Leg::rhumb_line(
        pos(84.812_538_239_163_87, -85.764_810_442_211_68),
        pos(89.883_033_838_445_91, 116.769_186_860_909_83),
    );
    let p = pos(87.061_345_085_505_95, -48.772_687_474_578_77);
    let near = leg.distance_to(p);
    assert!(
        (near.distance.metres() - 327_473.590_594_879_2).abs() <= 1e-2,
        "{near:?}"
    );
    let along = leg.along_track(p).metres();
    assert!(
        (along - 239_073.362_076_840_4).abs() <= 1e-2,
        "along-track {along}"
    );
}

/// A leg, a position, and the brute-force length, along-track distance and distance.
type Case = (f64, f64, f64, f64, f64, f64, f64, f64, f64);

#[test]
fn high_latitude_rhumb_legs_match_brute_force_over_the_segment() {
    // (lat1, lon1, lat2, lon2, p lat, p lon, leg length, along-track of the closest point,
    // distance), each from a scan of 2,001 points of the segment (RhumbSolve for the points,
    // GeodSolve for the distances), refined on a finer grid inside the best cell.
    let cases: [Case; 8] = [
        (
            -87.687521, -17.340365, -85.546343, 11.063286, -85.963125, 10.836, 299794.558,
            260296.055, 25714.9233,
        ),
        (
            77.270667, 13.929663, 77.034748, 45.160102, 76.844753, 22.29823, 775920.721,
            207884.112, 40514.2856,
        ),
        (
            -84.827954, 44.326243, -84.689279, 70.862373, -84.507618, 53.499949, 271179.407,
            94594.555, 30421.1063,
        ),
        (
            84.094844, -21.408798, 85.763495, 5.985372, 84.935557, -7.532601, 326412.888,
            174177.375, 6746.1605,
        ),
        (
            82.173953, 74.811464, 81.907749, 60.033641, 81.790496, 64.303683, 230442.315,
            165812.824, 21607.4921,
        ),
        (
            81.405397,
            -155.942457,
            83.484899,
            -194.59122,
            82.167247,
            -161.023166,
            609875.751,
            110354.148,
            46758.5408,
        ),
        (
            82.344828, -28.875096, 85.226982, -23.575756, 84.413924, -28.963867, 327969.432,
            229033.415, 38880.5154,
        ),
        (
            80.20133, 92.894586, 77.292227, 62.33392, 78.114059, 69.838433, 737682.381, 536838.009,
            3698.0024,
        ),
    ];
    for (lat1, lon1, lat2, lon2, plat, plon, length, along, distance) in cases {
        let leg = Leg::rhumb_line(pos(lat1, lon1), pos(lat2, lon2));
        let p = pos(plat, plon);
        let label = format!("({lat1}, {lon1}) -> ({lat2}, {lon2}) from ({plat}, {plon})");
        assert!(
            (leg.length().metres() - length).abs() <= 1e-3,
            "{label}: length"
        );
        let got = leg.distance_to(p);
        assert!(
            (got.distance.metres() - distance).abs() <= 1e-3,
            "{label}: {got:?}"
        );
        let got_along = leg.along_track(p).metres();
        assert!(
            (got_along - along).abs() <= 0.05,
            "{label}: along-track {got_along}"
        );
        let cross = leg.cross_track(p).metres();
        assert!(
            (cross.abs() - distance).abs() <= 1e-3,
            "{label}: cross-track {cross}"
        );
    }
}
