//! SPEC-0273, criteria 4 and 5.

#![allow(clippy::unwrap_used)]

use super::{Anchor, along, inside, placed, visible};
use crate::portray::canvas::At;
use crate::portray::instructions::Symbol;

fn close(a: At, b: At) -> bool {
    (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
}

/// SPEC-0273, criterion 4.
#[test]
fn a_symbol_is_scaled_turned_and_moved() {
    let symbol = Symbol {
        name: "X".into(),
        at: None,
        offset: (3.0, 1.0),
        rotation: 90.0,
        along: false,
        scale: 2.0,
        place: 0.5,
    };
    let anchor = Anchor {
        at: (100.0, 100.0),
        heading: 90.0,
    };
    // A point above the pivot goes to its right when turned a quarter clockwise.
    let to = placed(&symbol, anchor, 4.0);
    assert!(close(to((0.0, -1.0)), (120.0, 96.0)));
    let turned = Symbol {
        along: true,
        ..symbol
    };
    // With the heading of the line as well, it points down.
    assert!(close(
        placed(&turned, anchor, 4.0)((0.0, -1.0)),
        (112.0, 104.0)
    ));
}

/// SPEC-0273, criterion 5.
#[test]
fn a_line_is_measured_to_the_part_asked_for() {
    let line = [(0.0, 0.0), (10.0, 0.0), (10.0, 0.0), (10.0, 30.0)];
    let half = along(&line, 0.5).unwrap();
    assert!(close(half.at, (10.0, 10.0)), "{half:?}");
    assert!((half.heading - 180.0).abs() < 1e-9);
    let start = along(&line, 0.0).unwrap();
    assert!(close(start.at, (0.0, 0.0)));
    assert!((start.heading - 90.0).abs() < 1e-9);
    assert!(close(along(&line, 1.0).unwrap().at, (10.0, 30.0)));
    assert_eq!(along(&[(1.0, 1.0)], 0.5), None);
}

/// SPEC-0273, criterion 5: also where the middle of the box is outside the area.
#[test]
fn the_place_in_an_area_is_inside_it() {
    // A U with a wide left arm.
    let u = vec![
        (0.0, 0.0),
        (4.0, 0.0),
        (4.0, 8.0),
        (8.0, 8.0),
        (8.0, 0.0),
        (10.0, 0.0),
        (10.0, 10.0),
        (0.0, 10.0),
    ];
    assert!(close(inside(&[u]).unwrap(), (2.0, 5.0)));
    assert_eq!(inside(&[]), None);
}

/// SPEC-0273, criterion 5: along slanted segments, and in a slanted area.
#[test]
fn slanted_lines_and_areas_are_measured() {
    let line = [(1.0, 2.0), (4.0, 6.0), (10.0, 14.0)];
    let found = along(&line, 0.25).unwrap();
    assert!(close(found.at, (3.25, 5.0)), "{found:?}");
    assert!((found.heading - 3.0_f64.atan2(-4.0).to_degrees()).abs() < 1e-9);
    assert!(close(along(&line, 0.75).unwrap().at, (7.75, 11.0)));
    let triangle = vec![(1.0, 2.0), (9.0, 4.0), (3.0, 12.0)];
    // Half way down, at 7, between the edge to the left and the one to the right.
    let (left, right) = (2.0, 6.75);
    assert!(close(
        inside(&[triangle]).unwrap(),
        (f64::midpoint(left, right), 7.0)
    ));
}

fn corners(ring: &[(f64, f64)], size: (f64, f64)) -> Vec<(f64, f64)> {
    let mut all: Vec<_> = visible(ring, size)
        .into_iter()
        .map(|(x, y)| (x.round(), y.round()))
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    all.dedup();
    all
}

/// SPEC-0306, criterion 1.
#[test]
fn a_ring_is_cut_at_each_side_of_the_picture() {
    // A diamond that reaches over all four sides.
    let ring = [(50.0, -20.0), (120.0, 50.0), (50.0, 120.0), (-20.0, 50.0)];
    assert_eq!(
        corners(&ring, (100.0, 100.0)),
        [
            (0.0, 30.0),
            (0.0, 70.0),
            (30.0, 0.0),
            (30.0, 100.0),
            (70.0, 0.0),
            (70.0, 100.0),
            (100.0, 30.0),
            (100.0, 70.0),
        ]
    );
    // The width bounds across, the height down.
    let square = [
        (-10.0, -10.0),
        (200.0, -10.0),
        (200.0, 200.0),
        (-10.0, 200.0),
    ];
    assert_eq!(
        corners(&square, (100.0, 60.0)),
        [(0.0, 0.0), (0.0, 60.0), (100.0, 0.0), (100.0, 60.0)]
    );
    let outside = [(110.0, 10.0), (120.0, 10.0), (120.0, 20.0)];
    assert_eq!(corners(&outside, (100.0, 100.0)), []);
}
