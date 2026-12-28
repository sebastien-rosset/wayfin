//! The boxes that spare looking at charted things far from a leg.

use super::*;

/// A box from 10° to 10.02° east and 50° to 50.01° north, and the plane at its south-west corner.
fn boxed() -> (Bounds, Plane) {
    let corner = |longitude: f64, latitude: f64| Point {
        longitude: (longitude * 1e7).round() as i32,
        latitude: (latitude * 1e7).round() as i32,
    };
    let ring = vec![
        corner(10.0, 50.0),
        corner(10.02, 50.01),
        corner(10.01, 50.005),
    ];
    let origin = Position::from_degrees(50.0, 10.0).unwrap();
    (Bounds::of(&Shape::Area(vec![ring])), Plane::at(origin))
}

/// The width and height of that box in metres.
fn size(plane: &Plane) -> (f64, f64) {
    let far = plane.xy(Point {
        longitude: 100_200_000,
        latitude: 500_100_000,
    });
    (far.x, far.y)
}

fn span(west: f64, south: f64, east: f64, north: f64) -> Span {
    Span(Xy { x: west, y: south }, Xy { x: east, y: north })
}

/// SPEC-0199, criteria 2 and 10: a leg is inside a box only with the spare on all four sides.
#[test]
fn a_box_holds_a_leg_with_room_on_every_side() {
    let (bounds, plane) = boxed();
    let (w, h) = size(&plane);
    let spare = 100.0;
    let holds = |leg| bounds.holds(&plane, leg, spare);
    assert!(holds(span(101.0, 101.0, w - 101.0, h - 101.0)));
    assert!(!holds(span(99.0, 101.0, w - 101.0, h - 101.0)));
    assert!(!holds(span(101.0, 99.0, w - 101.0, h - 101.0)));
    assert!(!holds(span(101.0, 101.0, w - 99.0, h - 101.0)));
    assert!(!holds(span(101.0, 101.0, w - 101.0, h - 99.0)));
}

/// SPEC-0199, criteria 8 and 10: a box is near a leg within the distance on any side of it.
#[test]
fn a_box_is_near_a_leg_within_the_distance_on_every_side() {
    let (bounds, plane) = boxed();
    let (w, h) = size(&plane);
    let near = |leg| bounds.near(&plane, leg, 100.0);
    let inside = (10.0, 20.0);
    assert!(near(span(inside.0, inside.0, inside.1, inside.1)));
    for (by, expected) in [(99.0, true), (101.0, false)] {
        assert_eq!(near(span(-by - 10.0, 10.0, -by, 20.0)), expected, "west");
        assert_eq!(
            near(span(w + by, 10.0, w + by + 10.0, 20.0)),
            expected,
            "east"
        );
        assert_eq!(near(span(10.0, -by - 10.0, 20.0, -by)), expected, "south");
        assert_eq!(
            near(span(10.0, h + by, 20.0, h + by + 10.0)),
            expected,
            "north"
        );
    }
}
