//! SPEC-0232: a passage of a few kilometres, cut into pieces of one.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use super::*;

fn origin() -> Position {
    Position::from_degrees(50.0, 10.0).unwrap()
}

fn east(metres: f64) -> Position {
    let course = rhumb_line::inverse(origin(), Position::from_degrees(50.0, 10.1).unwrap()).course;
    rhumb_line::direct(origin(), course, Distance::from_metres(metres)).unwrap()
}

fn legs(places: &[f64]) -> Vec<Sailed> {
    places
        .windows(2)
        .map(|pair| Sailed {
            from: east(pair[0]),
            to: east(pair[1]),
            set: None,
        })
        .collect()
}

#[track_caller]
fn near(found: f64, wanted: f64) {
    assert!((found - wanted).abs() < 1.0, "{found} and not {wanted}");
}

#[test]
fn a_piece_is_shortened_at_the_end_that_the_next_one_sails_again() {
    let mut piece = legs(&[0.0, 100.0, 300.0, 350.0]);
    shorten(&mut piece, 120.0, false);
    assert_eq!(piece.len(), 2);
    near(metres(&piece), 230.0);
    near(length(origin(), piece[1].to), 230.0);
    let mut piece = legs(&[0.0, 100.0, 300.0, 350.0]);
    shorten(&mut piece, 120.0, true);
    assert_eq!(piece.len(), 2);
    near(metres(&piece), 230.0);
    near(length(origin(), piece[0].from), 120.0);
}

#[test]
fn a_piece_shorter_than_what_is_sailed_again_is_left_empty() {
    let mut piece = legs(&[0.0, 100.0]);
    shorten(&mut piece, 120.0, false);
    assert!(piece.is_empty());
}
