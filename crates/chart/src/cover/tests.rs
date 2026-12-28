use geodesy::Position;
use proptest::prelude::*;

use super::*;

/// A square of metres around 50° N 10° E.
fn square(plane: &Plane, west: f64, south: f64, east: f64, north: f64) -> Vec<Vec<Point>> {
    let at = |x, y| plane.point(Xy { x, y });
    vec![vec![
        at(west, south),
        at(east, south),
        at(east, north),
        at(west, north),
    ]]
}

fn plane() -> Plane {
    Plane::at(Position::from_degrees(50.0, 10.0).unwrap())
}

fn xy(x: f64, y: f64) -> Xy {
    Xy { x, y }
}

fn all(areas: &[Vec<Vec<Point>>], from: Xy, to: Xy, radius: f64) -> bool {
    let areas: Vec<Rings<'_>> = areas.iter().map(Vec::as_slice).collect();
    holds_all(&plane(), &areas, from, to, radius)
}

#[test]
fn one_area_holds_a_leg_inside_it_with_its_margin() {
    let areas = [square(&plane(), -100.0, -100.0, 1100.0, 100.0)];
    let (from, to) = (xy(0.0, 0.0), xy(1000.0, 0.0));
    assert!(all(&areas, from, to, 50.0));
    assert!(!all(&areas, from, to, 150.0));
    assert!(!all(&areas, from, xy(1200.0, 0.0), 10.0));
    assert!(!all(&areas, xy(0.0, 200.0), xy(1000.0, 200.0), 10.0));
}

#[test]
fn abutting_and_overlapping_areas_hold_a_leg_across_them() {
    let plane = plane();
    let (from, to) = (xy(0.0, 0.0), xy(1000.0, 0.0));
    let abutting = [
        square(&plane, -100.0, -100.0, 500.0, 100.0),
        square(&plane, 500.0, -100.0, 1100.0, 100.0),
    ];
    assert!(all(&abutting, from, to, 50.0));
    let overlapping = [
        square(&plane, -100.0, -100.0, 600.0, 100.0),
        square(&plane, 400.0, -200.0, 1100.0, 200.0),
    ];
    assert!(all(&overlapping, from, to, 50.0));
}

#[test]
fn a_gap_is_found_beside_the_leg_and_on_it() {
    let plane = plane();
    let (from, to) = (xy(0.0, 0.0), xy(1000.0, 0.0));
    let apart = [
        square(&plane, -100.0, -100.0, 495.0, 100.0),
        square(&plane, 505.0, -100.0, 1100.0, 100.0),
    ];
    assert!(!all(&apart, from, to, 50.0));
    // A notch that reaches within the margin but not the leg itself.
    let notch = [
        square(&plane, -100.0, -100.0, 495.0, 100.0),
        square(&plane, 505.0, -100.0, 1100.0, 100.0),
        square(&plane, 490.0, -100.0, 510.0, 30.0),
    ];
    assert!(!all(&notch, from, to, 50.0));
    assert!(all(&notch, from, to, 20.0));
}

#[test]
fn a_hole_inside_the_margin_is_found() {
    let plane = plane();
    let mut rings = square(&plane, -100.0, -100.0, 1100.0, 100.0);
    rings.extend(square(&plane, 500.0, 20.0, 520.0, 40.0));
    let (from, to) = (xy(0.0, 0.0), xy(1000.0, 0.0));
    assert!(!all(&[rings.clone()], from, to, 50.0));
    assert!(all(&[rings], from, to, 10.0));
}

#[test]
fn no_areas_hold_nothing() {
    assert!(!all(&[], xy(0.0, 0.0), xy(0.0, 0.0), 0.0));
    assert!(!all(&[], xy(0.0, 0.0), xy(10.0, 0.0), 5.0));
}

proptest! {
    /// Against places sampled in the margin: where one is outside both areas, the answer is no.
    #[test]
    fn a_sampled_place_outside_is_never_called_held(
        west in -300.0..100.0_f64,
        split in 100.0..900.0_f64,
        gap in -40.0..40.0_f64,
        south in -120.0..-5.0_f64,
        north in 5.0..120.0_f64,
        radius in 1.0..100.0_f64,
    ) {
        let plane = plane();
        let areas = [
            square(&plane, west, south, split, north),
            square(&plane, split + gap, -110.0, 1300.0, 110.0),
        ];
        let (from, to) = (xy(0.0, 0.0), xy(1000.0, 0.0));
        let answer = all(&areas, from, to, radius);
        for i in 0..=200 {
            for j in -10..=10 {
                let at = xy(f64::from(i) * 5.0, f64::from(j) / 10.0 * (radius - 2.0).max(0.0));
                let held = areas.iter().any(|rings| plane.holds(rings, at));
                // A gap narrower than two metres is not promised to be seen.
                let near = |dx: f64| areas.iter().any(|r| plane.holds(r, xy(at.x + dx, at.y)));
                if !held && !near(-2.0) && !near(2.0) {
                    prop_assert!(!answer, "{at:?}");
                }
            }
        }
    }
}

proptest! {
    /// Regression: on the NOAA cells a part halved by rounding made `clamp` panic.
    #[test]
    fn the_inside_of_a_part_is_never_the_wrong_way_round(
        low in 0.0..1.0_f64,
        width in 0.0..0.01_f64,
        length in 0.001..100_000.0_f64,
    ) {
        let high = low + width;
        let (from, to) = inside(low, high, length);
        prop_assert!(from <= to);
        prop_assert!(from >= low && to <= high.max(from));
    }
}
