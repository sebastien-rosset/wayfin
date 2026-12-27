//! SPEC-0170, criteria 1 and 2.

use proptest::prelude::*;

use super::*;

/// The values of the route's first leg, going north, with this variation in degrees.
fn with_variation(variation: Option<f64>) -> engine_api::LegValues {
    let (mut course, mut alerts) = following();
    let fix = Some(Fix {
        position: here(48.02, -4.0),
        speed: None,
        course: None,
        variation: variation.map(f64::to_radians),
    });
    tick(&mut course, &mut alerts, 1, fix)
        .values
        .expect("values")
}

/// The difference of two directions, in degrees, within half a turn.
fn apart(a: f64, b: f64) -> f64 {
    (a - b + 180.0).rem_euclid(360.0) - 180.0
}

#[test]
fn an_east_variation_is_taken_off_across_north() {
    let values = with_variation(Some(10.0));
    let magnetic = values.magnetic.expect("magnetic");
    assert!(close(magnetic.variation.degrees(), 10.0, 1e-9));
    // The leg and the point are due north.
    assert!(close(magnetic.track.degrees(), 350.0, 0.01), "{magnetic:?}");
    assert!(
        close(magnetic.bearing.degrees(), 350.0, 0.01),
        "{magnetic:?}"
    );
    assert!(close(apart(values.bearing.degrees(), 0.0), 0.0, 0.01));
}

#[test]
fn a_west_variation_is_added() {
    let magnetic = with_variation(Some(-7.5)).magnetic.expect("magnetic");
    assert!(close(magnetic.variation.degrees(), -7.5, 1e-9));
    assert!(close(magnetic.track.degrees(), 7.5, 0.01), "{magnetic:?}");
    assert!(close(magnetic.bearing.degrees(), 7.5, 0.01), "{magnetic:?}");
}

#[test]
fn with_no_variation_there_are_no_magnetic_values_and_the_true_ones_stay() {
    let values = with_variation(None);
    assert_eq!(values.magnetic, None);
    assert!(close(apart(values.track.degrees(), 0.0), 0.0, 0.01));
    assert!(values.distance > 0.0);
}

proptest! {
    #[test]
    fn each_magnetic_direction_is_the_true_one_less_the_variation(variation in -180.0..180.0_f64) {
        let values = with_variation(Some(variation));
        let magnetic = values.magnetic.expect("magnetic");
        for (made, true_one) in [(magnetic.bearing, values.bearing), (magnetic.track, values.track)] {
            prop_assert!((0.0..360.0).contains(&made.degrees()));
            prop_assert!(apart(made.degrees(), true_one.degrees() - variation).abs() < 1e-6);
        }
    }
}
