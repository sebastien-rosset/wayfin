use geodesy::{Position, geodesic};

use super::*;

#[test]
fn distances_on_the_plane_agree_with_the_geodesic() {
    for latitude in [0.0, 47.5, 70.0] {
        let origin = Position::from_degrees(latitude, -122.5).unwrap();
        let plane = Plane::at(origin);
        let there = Position::from_degrees(latitude + 0.02, -122.47).unwrap();
        let at = plane.xy(Point::new(there));
        let exact = geodesic::inverse(origin, there).distance.metres();
        assert!(
            (at.x.hypot(at.y) - exact).abs() < exact * 0.001,
            "{latitude}"
        );
    }
}

#[test]
fn a_place_goes_to_a_stored_position_and_back_across_180() {
    let plane = Plane::at(Position::from_degrees(10.0, 179.999).unwrap());
    let at = Xy {
        x: 500.0,
        y: -200.0,
    };
    let back = plane.xy(plane.point(at));
    assert!((back.x - at.x).abs() < 0.02 && (back.y - at.y).abs() < 0.02);
}

#[test]
fn edges_that_cross_are_no_distance_apart() {
    let p = |x, y| Xy { x, y };
    assert_eq!(
        edge_to_edge(p(0.0, 0.0), p(2.0, 2.0), p(0.0, 2.0), p(2.0, 0.0)),
        0.0
    );
    assert_eq!(
        edge_to_edge(p(0.0, 0.0), p(2.0, 0.0), p(0.0, 3.0), p(2.0, 3.0)),
        3.0
    );
    assert_eq!(
        crossing(p(0.0, 0.0), p(4.0, 0.0), p(1.0, -1.0), p(1.0, 1.0)),
        Some(0.25)
    );
    assert_eq!(
        crossing(p(0.0, 0.0), p(4.0, 0.0), p(0.0, 1.0), p(4.0, 1.0)),
        None
    );
}
