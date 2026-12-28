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

/// The side of a square of the grid that the rectangles of the property are made on.
const CELL: f64 = 20.0;

/// How far from a square of the grid to the leg, sampled finely.
fn off(from: Xy, to: Xy, i: i32, j: i32) -> f64 {
    let (west, south) = (f64::from(i) * CELL, f64::from(j) * CELL);
    (0..=200)
        .map(|step| {
            let at = between(from, to, f64::from(step) / 200.0);
            let dx = (west - at.x).max(at.x - west - CELL).max(0.0);
            let dy = (south - at.y).max(at.y - south - CELL).max(0.0);
            dx.hypot(dy)
        })
        .fold(f64::INFINITY, f64::min)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(600))]

    /// SPEC-0193, criterion 8: the areas hold all near a leg exactly when every square of the
    /// grid within the radius is in one of them.
    #[test]
    fn rectangles_hold_what_their_squares_do(
        rectangles in prop::collection::vec((0..10_i32, 0..10_i32, 1..9_i32, 1..9_i32), 1..6),
        from in (1..15_i32, 1..15_i32),
        to in (1..15_i32, 1..15_i32),
        radius in prop::sample::select(vec![5.0, 15.0, 27.0, 45.0]),
    ) {
        let plane = plane();
        let areas: Vec<_> = rectangles
            .iter()
            .map(|&(i, j, wide, high)| {
                let (west, south) = (f64::from(i) * CELL, f64::from(j) * CELL);
                let (east, north) = (west + f64::from(wide) * CELL, south + f64::from(high) * CELL);
                square(&plane, west, south, east, north)
            })
            .collect();
        // Middles of squares, so that the leg lies along no edge.
        let middle = |(i, j): (i32, i32)| {
            xy((f64::from(i) + 0.5) * CELL, (f64::from(j) + 0.5) * CELL)
        };
        let (from, to) = (middle(from), middle(to));
        let covered = |i: i32, j: i32| {
            rectangles
                .iter()
                .any(|&(x, y, wide, high)| (x..x + wide).contains(&i) && (y..y + high).contains(&j))
        };
        let mut nearest_gap = f64::INFINITY;
        for i in -5..25 {
            for j in -5..25 {
                if !covered(i, j) {
                    nearest_gap = nearest_gap.min(off(from, to, i, j));
                }
            }
        }
        // Too close to the radius to say from samples.
        prop_assume!((nearest_gap - radius).abs() > 2.5);
        prop_assert_eq!(all(&areas, from, to, radius), nearest_gap > radius);
    }

    /// The part of an edge taken in from its ends is within the part and in order.
    #[test]
    fn taken_in_from_the_ends_is_within_and_in_order(
        low in 0.0..1.0_f64,
        high in 0.0..1.0_f64,
        length in 0.001..10_000.0_f64,
    ) {
        let (low, high) = (low.min(high), low.max(high));
        let (from, to) = inside(low, high, length);
        prop_assert!(from <= to);
        prop_assert!(low <= from && to <= high);
        let inward = (0.5 / length).min((high - low) / 2.0);
        prop_assert!((from - low - inward).abs() < 1e-12);
        prop_assert!((high - inward - to).abs() < 1e-12 || to == from);
    }
}

#[test]
fn a_place_just_inside_any_side_is_held() {
    let areas = [square(&plane(), 0.0, 0.0, 100.0, 60.0)];
    for (x, y) in [(0.5, 30.0), (99.5, 30.0), (50.0, 0.5), (50.0, 59.5)] {
        assert!(all(&areas, xy(x, y), xy(x, y), 0.0), "{x} {y}");
    }
    for (x, y) in [(-0.5, 30.0), (100.5, 30.0), (50.0, -0.5), (50.0, 60.5)] {
        assert!(!all(&areas, xy(x, y), xy(x, y), 0.0), "{x} {y}");
    }
}

#[test]
fn a_box_grows_to_every_side_and_meets_what_it_touches() {
    assert_eq!(
        grown((xy(5.0, 1.0), xy(2.0, 7.0)), 1.0),
        [1.0, 6.0, 0.0, 8.0]
    );
    let of = [0.0, 10.0, 0.0, 10.0];
    for touching in [
        [10.0, 12.0, 0.0, 1.0],
        [-2.0, 0.0, 0.0, 1.0],
        [0.0, 1.0, 10.0, 12.0],
        [0.0, 1.0, -2.0, 0.0],
    ] {
        assert!(overlap(of, touching), "{touching:?}");
        assert!(overlap(touching, of), "{touching:?}");
    }
    for apart in [
        [11.0, 12.0, 0.0, 1.0],
        [-2.0, -1.0, 0.0, 1.0],
        [0.0, 1.0, 11.0, 12.0],
        [0.0, 1.0, -2.0, -1.0],
    ] {
        assert!(!overlap(of, apart), "{apart:?}");
        assert!(!overlap(apart, of), "{apart:?}");
    }
}

proptest! {
    /// The edges that are compared with one are all those whose boxes meet it.
    #[test]
    fn the_edges_that_meet_a_box_are_all_found(
        ends in prop::collection::vec((-50..50_i32, -50..50_i32, -50..50_i32, -50..50_i32), 0..40),
        of in (-60..60_i32, 0..60_i32, -60..60_i32, 0..60_i32),
    ) {
        let mut edges: Vec<(Xy, Xy)> = ends
            .iter()
            .map(|&(a, b, c, d)| {
                (xy(f64::from(a), f64::from(b)), xy(f64::from(c), f64::from(d)))
            })
            .collect();
        edges.sort_by(|one, other| west(one).total_cmp(&west(other)));
        let longest = edges.iter().map(|&(a, b)| (b.x - a.x).abs()).fold(0.0, f64::max);
        let of = [
            f64::from(of.0),
            f64::from(of.0 + of.1),
            f64::from(of.2),
            f64::from(of.2 + of.3),
        ];
        let found: Vec<usize> = meeting(&edges, longest, of).map(|(place, _)| place).collect();
        let all: Vec<usize> = edges
            .iter()
            .enumerate()
            .filter(|&(_, &edge)| overlap(grown(edge, 0.0), of))
            .map(|(place, _)| place)
            .collect();
        prop_assert_eq!(found, all);
    }
}
