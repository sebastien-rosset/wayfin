//! SPEC-0278, criteria 3 and 4: which depth figures lie on one another.

#![allow(clippy::unwrap_used)]

use engine_api::Area;

use super::{crowded, on_one_another};
use crate::pieces::Point;
use crate::portray::instructions::{self, Draw};
use crate::portray::picture::Frame;

#[test]
fn figures_are_on_one_another_when_closer_than_their_room_both_ways() {
    for (other, on) in [
        ((0.0, 0.0), true),
        ((27.0, 15.0), true),
        ((-27.0, -15.0), true),
        ((28.0, 0.0), false),
        ((0.0, 16.0), false),
        ((-28.0, 0.0), false),
        ((0.0, -16.0), false),
        ((40.0, 5.0), false),
        ((5.0, 40.0), false),
    ] {
        assert_eq!(on_one_another((0.0, 0.0), other), on, "{other:?}");
        let moved = (other.0 + 100.0, other.1 + 100.0);
        assert_eq!(on_one_another((100.0, 100.0), moved), on, "{other:?}");
    }
}

/// How many of the figures at these pixels, nearly, have no room.
fn left_out(at: &[(u32, u32)]) -> usize {
    // A hundred pixels a degree, at the equator.
    let area = Area {
        south: -5.0,
        north: 5.0,
        west: 0.0,
        east: 10.0,
    };
    let frame = Frame::new(&[], Some(&area), 1000).unwrap();
    let draws: Vec<(usize, Draw)> = at
        .iter()
        .flat_map(|&(x, y)| {
            let text = format!(
                "ViewingGroup:33010;AugmentedPoint:GeographicCRS,{},{};PointInstruction:A",
                f64::from(x) / 100.0,
                5.0 - f64::from(y) / 100.0
            );
            instructions::read(&text).draws
        })
        .map(|draw| (0, draw))
        .collect();
    let crowded: std::collections::HashSet<Point> = crowded(&frame, &[], &draws);
    crowded.len()
}

#[test]
fn figures_are_compared_across_the_squares_of_the_grid() {
    for y in [200, 500] {
        for x in [200, 500] {
            assert_eq!(left_out(&[(x, y), (x + 10, y)]), 1, "{x} {y}");
            assert_eq!(left_out(&[(x, y), (x, y + 10)]), 1, "{x} {y}");
            assert_eq!(left_out(&[(x, y), (x + 26, y + 13)]), 1, "{x} {y}");
            assert_eq!(left_out(&[(x, y), (x + 60, y)]), 0, "{x} {y}");
            assert_eq!(left_out(&[(x, y), (x, y + 40)]), 0, "{x} {y}");
        }
    }
}
