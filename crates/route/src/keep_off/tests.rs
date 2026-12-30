//! SPEC-0205, criteria 4 and 9: what is kept out of or clear of, and the way round it.

use super::*;

fn plane() -> Plane {
    Plane::at(Position::from_degrees(50.0, 10.0).unwrap())
}

fn xy(x: f64, y: f64) -> Xy {
    Xy { x, y }
}

fn kept(points: &[(f64, f64)], closed: bool, distance: f64) -> KeepOff {
    let points: Vec<Point> = points
        .iter()
        .map(|&(x, y)| plane().point(xy(x, y)))
        .collect();
    KeepOff {
        bounds: [
            points.iter().map(|p| p.longitude).min().unwrap(),
            points.iter().map(|p| p.longitude).max().unwrap(),
            points.iter().map(|p| p.latitude).min().unwrap(),
            points.iter().map(|p| p.latitude).max().unwrap(),
        ],
        shape: if closed {
            Shape::Area(vec![points])
        } else {
            Shape::Line(points)
        },
        distance,
    }
}

fn area(west: f64, south: f64, east: f64, north: f64, distance: f64) -> KeepOff {
    let corners = [(west, south), (east, south), (east, north), (west, north)];
    kept(&corners, true, distance)
}

fn about(one: f64, other: f64) -> bool {
    (one - other).abs() < 0.1
}

#[test]
fn a_leg_may_meet_what_its_box_comes_within_the_distance_of() {
    let one = area(100.0, 100.0, 200.0, 200.0, 50.0);
    let meets = |from: Xy, to: Xy| one.may_meet(&plane(), from, to, 10.0);
    // Within 60 m of the box, on each side of it, and just beyond.
    for (near, far) in [
        ((45.0, 150.0), (35.0, 150.0)),
        ((255.0, 150.0), (265.0, 150.0)),
        ((150.0, 45.0), (150.0, 35.0)),
        ((150.0, 255.0), (150.0, 265.0)),
    ] {
        assert!(meets(xy(near.0, near.1), xy(near.0, near.1)), "{near:?}");
        assert!(!meets(xy(far.0, far.1), xy(far.0, far.1)), "{far:?}");
    }
}

#[test]
fn the_metres_of_a_leg_within_are_counted() {
    let middle = [area(300.0, -10.0, 700.0, 10.0, 0.0)];
    let found = within(&middle, &plane(), xy(1000.0, 0.0), 0.0);
    // Eight of twenty places of 50 m, the first at 325 m.
    assert!(about(found.metres, 400.0), "{found:?}");
    assert!((found.at.unwrap() - 0.325).abs() < 1e-9, "{found:?}");
    let slant = [area(-100.0, 370.0, 900.0, 430.0, 0.0)];
    let found = within(&slant, &plane(), xy(600.0, 800.0), 0.0);
    assert!(about(found.metres, 100.0), "{found:?}");
    assert_eq!(within(&middle, &plane(), xy(0.0, 0.0), 0.0).at, None);
    // A share of the distance more.
    let beside = [area(-100.0, 105.0, 1100.0, 200.0, 100.0)];
    let leg = xy(1000.0, 0.0);
    assert!(about(within(&beside, &plane(), leg, 0.0).metres, 0.0));
    assert!(about(within(&beside, &plane(), leg, 0.1).metres, 1000.0));
}

fn rounded(places: &[Position]) -> Vec<(i64, i64)> {
    let mut places: Vec<(i64, i64)> = places
        .iter()
        .map(|&at| {
            let at = plane().xy(Point::new(at));
            (at.x.round() as i64, at.y.round() as i64)
        })
        .collect();
    places.sort_unstable();
    places
}

/// Whether the two hold the same places, to a metre and a half.
fn same(found: &[(i64, i64)], wanted: &[(i64, i64)]) -> bool {
    let near = |a: &(i64, i64), b: &(i64, i64)| (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1;
    found.len() == wanted.len() && wanted.iter().all(|w| found.iter().any(|f| near(f, w)))
}

#[test]
fn places_run_beside_a_line_and_past_its_ends() {
    // 390 m of line kept 100 m off: places 120 m off, every 157.5 m from 120 m before it.
    let along = [-120, 38, 195, 353, 510];
    let east = rounded(&places(&[kept(&[(0.0, 0.0), (390.0, 0.0)], false, 100.0)]));
    let wanted: Vec<(i64, i64)> = along.iter().flat_map(|&x| [(x, -120), (x, 120)]).collect();
    assert!(same(&east, &wanted), "{east:?}");
    let north = rounded(&places(&[kept(&[(0.0, 0.0), (0.0, 390.0)], false, 100.0)]));
    let wanted: Vec<(i64, i64)> = along.iter().flat_map(|&y| [(-120, y), (120, y)]).collect();
    assert!(same(&north, &wanted), "{north:?}");
    let slant = rounded(&places(&[kept(
        &[(0.0, 0.0), (234.0, 312.0)],
        false,
        100.0,
    )]));
    for wanted in [(24, -168), (-168, -24)] {
        assert!(
            slant
                .iter()
                .any(|f| (f.0 - wanted.0).abs() <= 1 && (f.1 - wanted.1).abs() <= 1),
            "{wanted:?} {slant:?}"
        );
    }
}

#[test]
fn places_round_an_area_are_all_outside_what_is_kept() {
    let one = area(0.0, 0.0, 390.0, 390.0, 100.0);
    let found = places(std::slice::from_ref(&one));
    assert!(!found.is_empty());
    for &at in &found {
        let at = plane().xy(Point::new(at));
        assert!(!one.holds(&plane(), at, 0.0), "{} {}", at.x, at.y);
    }
    // Outside each of the four sides.
    let found = rounded(&found);
    assert!(found.iter().any(|p| p.1 < -100));
    assert!(found.iter().any(|p| p.1 > 490));
    assert!(found.iter().any(|p| p.0 < -100));
    assert!(found.iter().any(|p| p.0 > 490));
}
