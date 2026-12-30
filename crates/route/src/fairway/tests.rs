//! SPEC-0205, criterion 8: the geometry of a fairway's sides.

use super::*;

fn plane() -> Plane {
    Plane::at(Position::from_degrees(50.0, 10.0).unwrap())
}

fn xy(x: f64, y: f64) -> Xy {
    Xy { x, y }
}

/// A fairway from `west` to `east` and `south` to `north` metres, with the way it is charted to
/// run.
fn fairway(west: f64, south: f64, east: f64, north: f64, orientation: Option<f64>) -> Fairway {
    let ring: Vec<Point> = [(west, south), (east, south), (east, north), (west, north)]
        .into_iter()
        .map(|(x, y)| plane().point(xy(x, y)))
        .collect();
    Fairway {
        bounds: [
            ring.iter().map(|p| p.longitude).min().unwrap(),
            ring.iter().map(|p| p.longitude).max().unwrap(),
            ring.iter().map(|p| p.latitude).min().unwrap(),
            ring.iter().map(|p| p.latitude).max().unwrap(),
        ],
        rings: vec![ring],
        orientation,
    }
}

/// How a boat of 4 m beam with a margin of 40 m runs to `to` in the fairway.
fn run(fairway: Fairway, to: Xy) -> PortSide {
    port_side(&[fairway], &plane(), to, 4.0, 40.0)
}

fn about(one: f64, other: f64) -> bool {
    (one - other).abs() < 0.1
}

#[test]
fn the_edges_are_found_on_each_side_of_a_place() {
    let area = fairway(0.0, -100.0, 1000.0, 300.0, None);
    let across = |at, way| area.across(&plane(), at, way);
    let (low, high) = across(xy(200.0, 0.0), xy(0.0, 1.0)).unwrap();
    assert!(about(low, -100.0) && about(high, 300.0), "{low} {high}");
    let (low, high) = across(xy(200.0, 0.0), xy(1.0, 0.0)).unwrap();
    assert!(about(low, -200.0) && about(high, 800.0), "{low} {high}");
    assert_eq!(across(xy(200.0, 400.0), xy(0.0, 1.0)), None);
    assert_eq!(across(xy(-200.0, 0.0), xy(1.0, 0.0)), None);
}

#[test]
fn places_are_a_quarter_of_the_way_in_from_each_edge() {
    let found = fairway(0.0, 0.0, 990.0, 390.0, None).places();
    let mut found: Vec<(i64, i64)> = found
        .into_iter()
        .map(|at| {
            let at = plane().xy(Point::new(at));
            (at.x.round() as i64, at.y.round() as i64)
        })
        .collect();
    // Each is given by the two edges that face each other.
    assert_eq!(found.len(), 28, "{found:?}");
    found.sort_unstable();
    found.dedup_by(|a, b| (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1);
    // Every 198 m along the long edges and every 195 m along the short ones.
    let wanted: Vec<(i64, i64)> = [
        (99, 97),
        (99, 293),
        (247, 97),
        (247, 293),
        (297, 97),
        (297, 293),
        (495, 97),
        (495, 293),
        (693, 97),
        (693, 293),
        (743, 97),
        (743, 293),
        (891, 97),
        (891, 293),
    ]
    .into();
    assert_eq!(found.len(), wanted.len(), "{found:?}");
    for (one, other) in found.iter().zip(&wanted) {
        assert!(
            (one.0 - other.0).abs() <= 1 && (one.1 - other.1).abs() <= 1,
            "{found:?}"
        );
    }
}

#[test]
fn a_leg_to_port_of_the_middle_counts_all_that_it_runs_there() {
    let found = run(
        fairway(-100.0, -310.0, 2000.0, 110.0, None),
        xy(1800.0, 0.0),
    );
    assert!(about(found.metres, 1800.0), "{found:?}");
    // It has run there for longer than the 420 m of width at the ninth place of 50 m.
    assert!(found.along, "{found:?}");
    assert!((found.at - 200.0 / 1800.0).abs() < 1e-6, "{found:?}");
    // Going north, the middle to the east is to starboard, and to the west it is not.
    let north = |west, east| run(fairway(west, -100.0, east, 2000.0, None), xy(0.0, 1800.0));
    assert!(about(north(-100.0, 300.0).metres, 1800.0));
    assert!(about(north(-300.0, 100.0).metres, 0.0));
    // A short run is counted, and is not running along.
    let short = run(fairway(-100.0, -300.0, 2000.0, 100.0, None), xy(300.0, 0.0));
    assert!(about(short.metres, 300.0) && !short.along, "{short:?}");
}

#[test]
fn a_side_needs_the_whole_beam_and_water_enough_on_each_side() {
    let east = xy(1800.0, 0.0);
    let middle = |at: f64, width: f64| {
        let south = at - width / 2.0;
        run(fairway(-500.0, south, 2500.0, south + width, None), east).metres
    };
    // The middle 1 m and 3 m to port: the boat of 4 m is all to starboard only at the second.
    assert!(about(middle(1.0, 200.0), 1800.0));
    assert!(about(middle(3.0, 200.0), 0.0));
    // 40 m of margin and 2 m of half beam on each side.
    assert!(about(middle(-10.0, 86.0), 1800.0));
    assert!(about(middle(-10.0, 82.0), 0.0));
}

#[test]
fn a_leg_across_a_fairway_runs_along_nothing() {
    let east = xy(1800.0, 0.0);
    let north_south = |orientation| fairway(800.0, -900.0, 1000.0, 300.0, orientation);
    assert!(about(run(north_south(None), east).metres, 0.0));
    assert!(about(run(north_south(Some(0.0)), east).metres, 0.0));
    // The charted way rules: a square that runs east has sides for a leg going east.
    let square = |orientation| fairway(0.0, -600.0, 800.0, 200.0, orientation);
    let runs_east = Some(std::f64::consts::FRAC_PI_2);
    assert!(about(run(square(None), east).metres, 0.0));
    assert!(about(run(square(runs_east), east).metres, 800.0));
}
