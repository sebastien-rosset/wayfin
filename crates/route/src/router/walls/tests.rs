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
