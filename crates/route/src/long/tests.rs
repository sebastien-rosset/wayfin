//! SPEC-0233: a passage of a few kilometres, cut into pieces of one.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use super::*;
use chart::coarse::Coarse;
use engine_api::{Area, NoRoute};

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

/// A grid of 100 m squares, open but for a wall with room on one side of the way.
fn open_grid() -> Coarse {
    let area = Area {
        south: 49.95,
        west: 9.95,
        north: 50.05,
        east: 10.25,
    };
    Coarse::new(&area, 100.0).unwrap()
}

fn along(places: usize) -> Vec<Position> {
    (0..=places).map(|step| east(step as f64 * 100.0)).collect()
}

#[test]
fn a_via_is_about_a_piece_along_the_way_and_none_on_a_short_one() {
    let grid = open_grid();
    let found = via(&along(100), 3_000.0, &grid).unwrap();
    let far = length(origin(), found);
    assert!((2_690.0..=3_310.0).contains(&far), "{far}");
    assert_eq!(via(&along(37), 3_000.0, &grid), None);
    assert!(via(&along(39), 3_000.0, &grid).is_some());
}

#[test]
fn a_failed_piece_is_closed_where_it_is_barred_or_half_way() {
    let way = along(100);
    let to = east(3_000.0);
    let none = NoRoute::NoWay(Vec::new());
    let half = blocked(&none, &way, to, 3_100.0).unwrap();
    near(length(origin(), half), 1_600.0);
    // A way shorter than half a piece is closed at its end.
    assert_eq!(blocked(&none, &way[..3], to, 3_000.0), Some(to));
    let at_via = NoRoute::GoalNotClear(Vec::new());
    assert_eq!(blocked(&at_via, &way, to, 3_000.0), Some(to));
    let at_start = NoRoute::StartNotClear(Vec::new());
    assert_eq!(blocked(&at_start, &way, to, 3_000.0), Some(to));
    assert_eq!(blocked(&NoRoute::OutOfTime, &way, to, 3_000.0), None);
    assert_eq!(blocked(&NoRoute::TooMuch, &way, to, 3_000.0), None);
}

#[test]
fn a_leg_exactly_as_long_as_what_is_sailed_again_goes_whole() {
    let mut piece = legs(&[0.0, 100.0, 200.0]);
    let last = length(piece[1].from, piece[1].to);
    shorten(&mut piece, last, false);
    assert_eq!(piece.len(), 1);
}

#[test]
fn an_area_is_read_in_tiles_that_cover_it_once() {
    let whole = Area {
        south: 47.0,
        west: 179.8,
        north: 47.6,
        east: -179.6,
    };
    let found = tiles(&whole);
    assert_eq!(found.len(), 9);
    let is = |area: &Area, south: f64, north: f64, west: f64, east: f64| {
        for (found, wanted) in [
            (area.south, south),
            (area.north, north),
            (area.west, west),
            (area.east, east),
        ] {
            assert!((found - wanted).abs() < 1e-9, "{found} and not {wanted}");
        }
    };
    is(&found[0], 47.0, 47.25, 179.8, -179.95);
    is(&found[1], 47.0, 47.25, -179.95, -179.7);
    is(&found[2], 47.0, 47.25, -179.7, -179.6);
    is(&found[8], 47.5, 47.6, -179.7, -179.6);
}

#[test]
fn the_places_about_a_piece_are_within_a_tenth_of_it() {
    let (near, long) = about(&along(100), 3_050.0);
    assert!((long - 10_000.0).abs() < 1.0, "{long}");
    assert_eq!(near.len(), 6);
    assert!((length(origin(), near[0]) - 2_800.0).abs() < 1.0);
    assert!((length(origin(), near[5]) - 3_300.0).abs() < 1.0);
}

#[test]
fn a_failure_at_a_true_end_or_one_too_many_is_the_answer() {
    let start = NoRoute::StartNotClear(Vec::new());
    let goal = NoRoute::GoalNotClear(Vec::new());
    let way = NoRoute::NoWay(Vec::new());
    assert_eq!(closing(&start, true, false, 1), None);
    assert_eq!(closing(&start, false, true, 1), Some(1));
    assert_eq!(closing(&goal, false, true, 1), None);
    assert_eq!(closing(&goal, true, false, 1), Some(1));
    assert_eq!(closing(&way, true, true, 1), Some(1));
    assert_eq!(closing(&way, true, true, 2), Some(2));
    assert_eq!(closing(&way, true, true, 6), Some(8));
    assert_eq!(closing(&way, true, true, 8), Some(16));
    assert_eq!(closing(&way, true, true, TRIES), Some(16));
    assert_eq!(closing(&way, true, true, TRIES + 1), None);
}

/// Criterion 11: a piece is looked for where the way to its end goes, not the rest of the way.
#[test]
fn the_way_up_to_the_end_of_a_piece_is_what_it_holds() {
    let way = along(3);
    assert_eq!(up_to(&way, way[1]), &way[..2]);
    assert_eq!(up_to(&way, east(150.0)), &way[..]);
}
