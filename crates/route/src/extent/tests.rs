//! SPEC-0163, criteria 1 to 5: the boxes that hold what is drawn.

use engine_api::{Area, Invalid, LegMethod};
use geodesy::{Distance, Position, geodesic, rhumb_line};
use proptest::prelude::*;

use super::*;

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("position")
}

fn area(south: f64, north: f64, west: f64, east: f64) -> Area {
    Area {
        south,
        north,
        west,
        east,
    }
}

fn leg(from: (f64, f64), to: (f64, f64), method: LegMethod) -> Vec<Extent> {
    extents(&[at(from.0, from.1), at(to.0, to.1)], Some(&[method]))
}

fn met(boxes: &[Extent], area: &Area) -> bool {
    let spans = spans(area);
    boxes.iter().any(|b| spans.iter().any(|s| b.meets(s)))
}

fn holds(boxes: &[Extent], p: Position) -> bool {
    let (lat, lon) = (p.latitude_degrees(), p.longitude_degrees());
    met(boxes, &area(lat, lat, lon, lon))
        || boxes.iter().any(|b| {
            let by = 1e-7;
            lat >= b.south - by && lat <= b.north + by && lon >= b.west - by && lon <= b.east + by
        })
}

#[test]
fn one_point_has_one_box_of_no_size() {
    assert_eq!(
        extents(&[at(10.0, 20.0)], None),
        vec![Extent {
            south: 10.0,
            north: 10.0,
            west: 20.0,
            east: 20.0,
        }]
    );
    assert!(extents(&[], None).is_empty());
}

#[test]
fn a_straight_or_rhumb_leg_has_the_box_of_its_ends() {
    let want = vec![Extent {
        south: 35.0,
        north: 51.0,
        west: 0.0,
        east: 139.0,
    }];
    assert_eq!(leg((51.0, 0.0), (35.0, 139.0), LegMethod::Rhumb), want);
    assert_eq!(extents(&[at(51.0, 0.0), at(35.0, 139.0)], None), want);
}

#[test]
fn a_great_circle_leg_takes_its_highest_part() {
    // London to Tokyo ends at 51° N and 36° N and goes above 70° N.
    let boxes = leg((51.5, -0.1), (35.7, 139.7), LegMethod::GreatCircle);
    assert!(boxes[0].north > 70.0 && boxes[0].north < 75.0);
    assert!((boxes[0].south - 35.7).abs() < 1e-9);
    assert!(met(&boxes, &area(69.0, 80.0, 50.0, 70.0)));
    assert!(!met(&boxes, &area(75.0, 80.0, 50.0, 70.0)));
    // The same in the south, either way round.
    for (from, to) in [
        ((-34.0, 151.0), (-33.0, -70.0)),
        ((-33.0, -70.0), (-34.0, 151.0)),
    ] {
        let boxes = leg(from, to, LegMethod::GreatCircle);
        assert!(boxes.iter().all(|b| b.south < -55.0), "{boxes:?}");
    }
}

#[test]
fn a_leg_over_180_is_kept_as_two_boxes() {
    let boxes = leg((10.0, 170.0), (12.0, -170.0), LegMethod::Rhumb);
    assert_eq!(boxes.len(), 2);
    assert!(met(&boxes, &area(9.0, 13.0, 175.0, 176.0)));
    assert!(met(&boxes, &area(9.0, 13.0, -176.0, -175.0)));
    assert!(met(&boxes, &area(9.0, 13.0, 179.0, -179.0)));
    assert!(!met(&boxes, &area(9.0, 13.0, -10.0, 10.0)));
    // An area that ends at the meridian from either side has what is on it.
    let on = extents(&[at(0.0, 180.0)], None);
    assert!(met(&on, &area(-1.0, 1.0, -180.0, -179.0)));
    assert!(met(&on, &area(-1.0, 1.0, 179.0, 180.0)));
    assert!(met(&on, &area(-1.0, 1.0, -180.0, 180.0)));
}

#[test]
fn a_leg_between_opposite_meridians_takes_every_longitude() {
    for method in [LegMethod::Rhumb, LegMethod::GreatCircle] {
        let boxes = leg((10.0, -20.0), (30.0, 160.0), method);
        assert_eq!(
            (boxes.len(), boxes[0].west, boxes[0].east),
            (1, -180.0, 180.0)
        );
    }
}

#[test]
fn legs_that_go_once_round_take_every_longitude() {
    let points = [at(0.0, 0.0), at(0.0, 120.0), at(0.0, -120.0), at(0.0, 0.0)];
    let boxes = extents(&points, None);
    assert_eq!(
        (boxes.len(), boxes[0].west, boxes[0].east),
        (1, -180.0, 180.0)
    );
}

#[test]
fn chunks_share_their_ends_and_hold_at_most_64_points() {
    let listed = |n| chunks(n).collect::<Vec<_>>();
    assert!(listed(0).is_empty());
    assert_eq!(listed(1), [(0, 0)]);
    assert_eq!(listed(64), [(0, 63)]);
    assert_eq!(listed(65), [(0, 63), (63, 64)]);
    assert_eq!(listed(127), [(0, 63), (63, 126)]);
    assert_eq!(listed(128), [(0, 63), (63, 126), (126, 127)]);
}

// Criterion 7.
#[test]
fn an_area_or_a_tolerance_that_is_no_such_thing_is_refused() {
    assert_eq!(check_area(&area(-90.0, 90.0, -180.0, 180.0)), Ok(()));
    assert_eq!(check_area(&area(1.0, 1.0, 170.0, -170.0)), Ok(()));
    for bad in [
        area(2.0, 1.0, 0.0, 1.0),
        area(-91.0, 1.0, 0.0, 1.0),
        area(0.0, 91.0, 0.0, 1.0),
        area(0.0, 1.0, -181.0, 1.0),
        area(0.0, 1.0, 0.0, 181.0),
        area(f64::NAN, 1.0, 0.0, 1.0),
        area(0.0, f64::NAN, 0.0, 1.0),
        area(0.0, 1.0, f64::NAN, 1.0),
        area(0.0, 1.0, 0.0, f64::INFINITY),
    ] {
        assert_eq!(check_area(&bad), Err(Invalid("area")), "{bad:?}");
    }
    assert_eq!(check_tolerance(0.0), Ok(()));
    assert_eq!(check_tolerance(f64::INFINITY), Ok(()));
    for bad in [-1.0, f64::NAN] {
        assert_eq!(check_tolerance(bad), Err(Invalid("tolerance")));
    }
}

#[test]
fn a_leg_over_180_has_the_same_boxes_either_way() {
    let want = |west, east| Extent {
        south: 10.0,
        north: 12.0,
        west,
        east,
    };
    let two = [want(170.0, 180.0), want(-180.0, -170.0)];
    assert_eq!(leg((10.0, 170.0), (12.0, -170.0), LegMethod::Rhumb), two);
    assert_eq!(leg((12.0, -170.0), (10.0, 170.0), LegMethod::Rhumb), two);
}

#[test]
fn the_other_side_of_180_is_searched_only_where_an_area_just_touches_it() {
    let sides = |west, east| {
        spans(&area(0.0, 1.0, west, east))
            .iter()
            .map(|s| (s.west, s.east))
            .collect::<Vec<_>>()
    };
    assert_eq!(sides(10.0, 20.0), [(10.0, 20.0)]);
    assert_eq!(sides(170.0, 180.0), [(170.0, 180.0), (-180.0, -180.0)]);
    assert_eq!(sides(-180.0, -170.0), [(-180.0, -170.0), (180.0, 180.0)]);
    assert_eq!(sides(170.0, -170.0), [(170.0, 180.0), (-180.0, -170.0)]);
    assert_eq!(sides(-180.0, 180.0), [(-180.0, 180.0)]);
}

// Criterion 3: the edge is where the leg turns back, no further, and only a leg that turns back
// has more than its ends.
#[test]
fn a_great_circle_leg_reaches_as_far_as_it_goes() {
    for (from, to) in [
        ((51.5, -0.1), (35.7, 139.7)),
        ((-34.0, 151.0), (-33.0, -70.0)),
    ] {
        let (from, to) = (at(from.0, from.1), at(to.0, to.1));
        let found = extents(&[from, to], Some(&[LegMethod::GreatCircle]))[0];
        let line = geodesic::inverse(from, to);
        let places = (0..=20_000).map(|k| {
            let along = Distance::from_metres(line.distance.metres() * f64::from(k) / 20_000.0);
            geodesic::direct(from, line.initial_azimuth, along)
                .expect("on the leg")
                .end
                .latitude_degrees()
        });
        let (low, high) = places.fold((90.0f64, -90.0f64), |(low, high), latitude| {
            (low.min(latitude), high.max(latitude))
        });
        assert!((found.south - low).abs() < 1e-5, "{found:?} and {low}");
        assert!((found.north - high).abs() < 1e-5, "{found:?} and {high}");
    }
    for (from, to) in [((0.0, 0.0), (40.0, 60.0)), ((40.0, 60.0), (0.0, 0.0))] {
        let found = leg(from, to, LegMethod::GreatCircle)[0];
        assert_eq!((found.south, found.north), (0.0, 40.0));
    }
}

/// Places along a leg, its ends among them.
fn along(from: Position, to: Position, method: LegMethod) -> Vec<Position> {
    (0..=100)
        .map(|k| {
            let part = f64::from(k) / 100.0;
            if method == LegMethod::GreatCircle {
                let line = geodesic::inverse(from, to);
                let along = Distance::from_metres(line.distance.metres() * part);
                geodesic::direct(from, line.initial_azimuth, along)
                    .expect("on the leg")
                    .end
            } else {
                let line = rhumb_line::inverse(from, to);
                let along = Distance::from_metres(line.distance.metres() * part);
                rhumb_line::direct(from, line.course, along).expect("on the leg")
            }
        })
        .collect()
}

// Criteria 1, 3 and 4, where the geodesic is at its strangest.
#[test]
fn nearly_opposite_places_and_the_poles_are_held_too() {
    for (from, to) in [
        ((0.0, 0.0), (0.5, 179.5)),
        ((0.0, 0.0), (-0.5, -179.5)),
        ((-30.0, 0.0), (30.1, 179.9)),
        ((89.9, 10.0), (89.9, -100.0)),
        ((90.0, 0.0), (10.0, 50.0)),
        ((-10.0, 50.0), (-90.0, 0.0)),
    ] {
        let (from, to) = (at(from.0, from.1), at(to.0, to.1));
        for method in [LegMethod::Rhumb, LegMethod::GreatCircle] {
            // A rhumb line to a pole has no course that ends there.
            let polar = from
                .latitude_degrees()
                .abs()
                .max(to.latitude_degrees().abs())
                >= 90.0;
            if polar && method == LegMethod::Rhumb {
                continue;
            }
            let boxes = extents(&[from, to], Some(&[method]));
            // At a pole itself a longitude says nothing.
            for p in along(from, to, method)
                .into_iter()
                .filter(|p| p.latitude_degrees().abs() < 89.999_999)
            {
                assert!(
                    holds(&boxes, p),
                    "{p:?} of {boxes:?} from {from:?} to {to:?}"
                );
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    // Criteria 1, 3 and 4: points sampled along random legs are never missed.
    #[test]
    fn no_point_of_a_leg_is_outside_its_boxes(
        a in (-85.0..85.0f64, -180.0..180.0f64),
        b in (-85.0..85.0f64, -180.0..180.0f64),
        great_circle: bool,
    ) {
        let (from, to) = (at(a.0, a.1), at(b.0, b.1));
        let method = if great_circle { LegMethod::GreatCircle } else { LegMethod::Rhumb };
        let boxes = extents(&[from, to], Some(&[method]));
        for p in along(from, to, method) {
            prop_assert!(holds(&boxes, p), "{p:?} of {boxes:?}");
        }
    }
}
