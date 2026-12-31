//! SPEC-0231, criterion 5: what is closed to a leg.

use super::*;

fn at(x: f64, y: f64) -> Position {
    let origin = Position::from_degrees(50.0, 10.0).unwrap();
    let (longitude, latitude) = Plane::at(origin).point(Xy { x, y }).degrees();
    Position::from_degrees(latitude, longitude).unwrap()
}

#[test]
fn a_leg_across_a_line_is_barred_and_one_beside_it_is_not() {
    let walls = Walls {
        lines: vec![[at(0.0, 100.0), at(0.0, -100.0)]],
        ..Walls::default()
    };
    assert!(walls.bars(at(-50.0, 0.0), at(50.0, 0.0)));
    assert!(!walls.bars(at(-50.0, 150.0), at(50.0, 150.0)));
    assert!(!walls.bars(at(10.0, -200.0), at(10.0, 200.0)));
}

#[test]
fn a_leg_into_across_or_inside_an_area_is_barred() {
    let square = vec![
        at(0.0, 0.0),
        at(100.0, 0.0),
        at(100.0, 100.0),
        at(0.0, 100.0),
    ];
    let walls = Walls {
        areas: vec![square],
        ..Walls::default()
    };
    assert!(walls.bars(at(-50.0, 50.0), at(150.0, 50.0)), "across");
    assert!(walls.bars(at(-50.0, 50.0), at(50.0, 50.0)), "into");
    assert!(walls.bars(at(40.0, 40.0), at(60.0, 60.0)), "inside");
    assert!(walls.bars(at(50.0, 50.0), at(200.0, 50.0)), "out of");
    assert!(!walls.bars(at(-50.0, 150.0), at(150.0, 150.0)));
}

fn xy(x: f64, y: f64) -> Xy {
    Xy { x, y }
}

#[test]
fn a_point_is_inside_a_slanted_or_hollow_polygon_or_it_is_not() {
    let triangle = [xy(0.0, 0.0), xy(10.0, 0.0), xy(0.0, 10.0)];
    assert!(inside(&triangle, xy(2.0, 2.0)));
    assert!(inside(&triangle, xy(1.0, 8.0)));
    assert!(!inside(&triangle, xy(8.0, 8.0)));
    assert!(!inside(&triangle, xy(-1.0, 5.0)));
    assert!(!inside(&triangle, xy(2.0, -1.0)));
    assert!(!inside(&triangle, xy(2.0, 11.0)));
    let slanted = [xy(0.0, 0.0), xy(10.0, 10.0), xy(20.0, 10.0), xy(10.0, 0.0)];
    assert!(inside(&slanted, xy(7.0, 5.0)));
    assert!(!inside(&slanted, xy(3.0, 5.0)));
    assert!(!inside(&slanted, xy(17.0, 5.0)));
}

#[test]
fn segments_touch_where_they_cross_or_meet_and_not_otherwise() {
    let (a, b) = (xy(0.0, 0.0), xy(10.0, 10.0));
    assert!(touch(a, b, xy(0.0, 10.0), xy(10.0, 0.0)));
    assert!(touch(a, b, xy(5.0, 5.0), xy(9.0, 0.0)));
    // Their boxes overlap and they do not meet.
    assert!(!touch(a, b, xy(6.0, 4.0), xy(9.0, 1.0)));
    assert!(!touch(a, b, xy(6.0, 0.0), xy(10.0, 9.0)));
    // Along one line: touching only where they overlap.
    assert!(touch(a, b, xy(8.0, 8.0), xy(20.0, 20.0)));
    assert!(!touch(a, b, xy(11.0, 11.0), xy(20.0, 20.0)));
    assert!(!touch(a, b, xy(-20.0, -20.0), xy(-1.0, -1.0)));
    let level = (xy(0.0, 0.0), xy(10.0, 0.0));
    assert!(!touch(level.0, level.1, xy(11.0, 0.0), xy(20.0, 0.0)));
    assert!(!touch(level.0, level.1, xy(-9.0, 0.0), xy(-1.0, 0.0)));
    let upright = (xy(0.0, 0.0), xy(0.0, 10.0));
    assert!(!touch(upright.0, upright.1, xy(0.0, 11.0), xy(0.0, 20.0)));
    assert!(!touch(upright.0, upright.1, xy(0.0, -9.0), xy(0.0, -1.0)));
}
