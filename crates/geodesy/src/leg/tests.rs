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
