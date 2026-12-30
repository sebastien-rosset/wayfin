//! SPEC-0231, criteria 1 to 8: the places and barriers that a course gives. Positions are in
//! metres east and north of 50° N 10° E.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;

fn origin() -> Position {
    Position::from_degrees(50.0, 10.0).unwrap()
}

fn at(x: f64, y: f64) -> Position {
    placed(&Plane::at(origin()), x, y).unwrap()
}

#[track_caller]
fn is_at(found: Position, x: f64, y: f64) {
    let found = xy(&Plane::at(origin()), found);
    let off = (found.x - x).hypot(found.y - y);
    assert!(off < 0.5, "({}, {}) and not ({x}, {y})", found.x, found.y);
}

fn mark_element(x: f64, y: f64) -> CourseElement {
    CourseElement::Mark {
        at: at(x, y),
        leave: RoundingSide::Port,
    }
}

#[test]
fn the_middle_of_a_line_is_halfway_between_its_ends() {
    let gate = CourseElement::Line {
        ends: [at(100.0, 200.0), at(300.0, 600.0)],
        toward: None,
    };
    is_at(middle(&gate), 200.0, 400.0);
    is_at(middle(&mark_element(5.0, 7.0)), 5.0, 7.0);
}

#[test]
fn a_turn_is_the_shorter_way_round() {
    assert_eq!(turn(350.0, 10.0), 20.0);
    assert_eq!(turn(10.0, 350.0), -20.0);
    assert_eq!(turn(0.0, 180.0), 180.0);
}

#[test]
fn a_mark_is_rounded_through_the_places_of_an_arc() {
    // East to the mark and back west, leaving it to port: south, east, then north of it.
    let element = mark(
        at(1000.0, 0.0),
        RoundingSide::Port,
        at(0.0, 0.0),
        at(0.0, 0.0),
        100.0,
    );
    let half = 120.0 * std::f64::consts::FRAC_1_SQRT_2;
    let wanted = [
        (1000.0, -120.0),
        (1000.0 + half, -half),
        (1120.0, 0.0),
        (1000.0 + half, half),
        (1000.0, 120.0),
    ];
    assert_eq!(element.places.len(), wanted.len());
    for (&found, (x, y)) in element.places.iter().zip(wanted) {
        is_at(found, x, y);
    }
    // The ray points back west, nine tenths of the way.
    assert_eq!(element.rays.len(), 1);
    is_at(element.rays[0][0], 1000.0, 0.0);
    is_at(element.rays[0][1], 100.0, 0.0);
}

#[test]
fn a_mark_left_to_starboard_is_rounded_the_other_way() {
    // North to the mark, then west: west of it, then north.
    let element = mark(
        at(0.0, 1000.0),
        RoundingSide::Starboard,
        at(0.0, 0.0),
        at(2000.0, 1000.0),
        100.0,
    );
    is_at(element.places[0], -120.0, 1000.0);
    is_at(*element.places.last().unwrap(), 0.0, 1120.0);
    assert_eq!(element.places.len(), 3);
    // The ray points south east, and reaches from the nearer of the two.
    let ray = 900.0 * std::f64::consts::FRAC_1_SQRT_2;
    is_at(element.rays[0][1], ray, 1000.0 - ray);
}

#[test]
fn a_mark_passed_turning_away_has_one_place_abeam_of_the_turn() {
    // East to the mark, then south, leaving it to port: south west of it.
    let element = mark(
        at(1000.0, 0.0),
        RoundingSide::Port,
        at(0.0, 0.0),
        at(1000.0, -1000.0),
        100.0,
    );
    let half = 120.0 * std::f64::consts::FRAC_1_SQRT_2;
    assert_eq!(element.places.len(), 1);
    is_at(element.places[0], 1000.0 - half, -half);
    assert_eq!(element.rays.len(), 1);
    is_at(
        element.rays[0][1],
        1000.0 + 900.0 / 2f64.sqrt(),
        900.0 / 2f64.sqrt(),
    );
}

#[test]
fn a_mark_turned_more_than_half_round_closes_no_ray() {
    let element = mark(
        at(1000.0, 0.0),
        RoundingSide::Port,
        at(0.0, 0.0),
        at(0.0, -500.0),
        100.0,
    );
    assert!(element.rays.is_empty());
    assert!(element.places.len() > 4);
}

fn places_of(
    ends: [(f64, f64); 2],
    toward: Option<f64>,
    before: (f64, f64),
    after: (f64, f64),
) -> Vec<Position> {
    let place = |(x, y): (f64, f64)| at(x, y);
    line(ends.map(place), toward, place(before), place(after), 10.0)
        .unwrap()
        .places
}

#[test]
fn a_line_is_crossed_where_the_straight_way_comes_to_it() {
    let ends = [(500.0, 100.0), (500.0, 300.0)];
    // Halfway between before and after, which is on the line.
    let places = places_of(ends, None, (0.0, 150.0), (1000.0, 250.0));
    is_at(places[0], 488.0, 200.0);
    is_at(places[1], 512.0, 200.0);
    // Three quarters of the way.
    let places = places_of(ends, None, (200.0, 110.0), (600.0, 190.0));
    is_at(places[0], 488.0, 170.0);
    is_at(places[1], 512.0, 170.0);
    // Past either end it keeps off the end.
    let places = places_of(ends, None, (0.0, 900.0), (1000.0, 900.0));
    is_at(places[0], 488.0, 288.0);
    let places = places_of(ends, None, (1000.0, -900.0), (0.0, -900.0));
    is_at(places[0], 512.0, 112.0);
    is_at(places[1], 488.0, 112.0);
}

#[test]
fn a_line_too_narrow_for_the_margin_is_crossed_at_its_middle() {
    let places = places_of(
        [(500.0, 100.0), (500.0, 120.0)],
        None,
        (0.0, 0.0),
        (1000.0, 0.0),
    );
    is_at(places[0], 488.0, 110.0);
    is_at(places[1], 512.0, 110.0);
}

#[test]
fn a_line_is_crossed_in_the_direction_given() {
    let ends = [(500.0, 100.0), (500.0, 300.0)];
    let west = -std::f64::consts::FRAC_PI_2;
    let places = places_of(ends, Some(west), (0.0, 200.0), (1000.0, 200.0));
    is_at(places[0], 512.0, 200.0);
    is_at(places[1], 488.0, 200.0);
    let places = places_of(ends, Some(-west), (1000.0, 200.0), (0.0, 200.0));
    is_at(places[0], 488.0, 200.0);
}

#[test]
fn a_direction_along_the_line_is_refused() {
    let ends = [at(500.0, 100.0), at(500.0, 300.0)];
    for wrong in [0.0, std::f64::consts::PI, f64::NAN] {
        let found = line(ends, Some(wrong), origin(), at(1000.0, 0.0), 10.0);
        assert!(found.is_err(), "{wrong}");
    }
}

#[test]
fn a_position_of_the_course_is_kept_off_and_can_be_gone_round() {
    let course = RaceCourse {
        elements: vec![mark_element(1000.0, 0.0)],
        keep_out: Vec::new(),
    };
    let walls = standing(&course, 100.0);
    assert_eq!(walls.areas.len(), 1);
    assert_eq!(walls.areas[0].len(), 16);
    is_at(walls.areas[0][0], 1000.0, 102.0);
    is_at(walls.areas[0][4], 1102.0, 0.0);
    assert_eq!(walls.places.len(), 16);
    is_at(walls.places[8], 1000.0, -120.0);
}

#[test]
fn a_keep_out_area_has_a_place_off_each_corner() {
    let square = vec![
        at(0.0, 0.0),
        at(100.0, 0.0),
        at(100.0, 100.0),
        at(0.0, 100.0),
    ];
    let course = RaceCourse {
        elements: Vec::new(),
        keep_out: vec![square.clone()],
    };
    let walls = standing(&course, 100.0);
    assert_eq!(walls.areas, [square]);
    let off = 20.0 * std::f64::consts::FRAC_1_SQRT_2;
    let wanted = [
        (-off, -off),
        (100.0 + off, -off),
        (100.0 + off, 100.0 + off),
        (-off, 100.0 + off),
    ];
    assert_eq!(walls.places.len(), wanted.len());
    for (&found, (x, y)) in walls.places.iter().zip(wanted) {
        is_at(found, x, y);
    }
}

fn problem() -> Problem {
    let margins = engine_api::Margins {
        under_keel: 0.5,
        land: 50.0,
        dangers: 40.0,
        lit_marks: 30.0,
        unlit_marks: 30.0,
        structures: 20.0,
        zone_margin: 500.0,
    };
    let limits = crate::profile::limits(
        &engine_api::BoatDimensions {
            draft: 2.0,
            air_draft: 15.0,
            beam: 4.0,
        },
        &crate::profile::STANDARD,
    );
    Problem {
        start: origin(),
        goal: at(0.0, -500.0),
        day: limits,
        night: limits,
        minimum: margins,
        close: engine_api::CloseQuarters {
            margins,
            length: 100.0,
        },
        channel_preference: 0.0,
        night_begins: engine_api::NightBegins::Sunset,
        timing: RouteTiming::Any,
    }
}

#[test]
fn the_searches_of_a_course_close_what_each_needs() {
    let gate = CourseElement::Line {
        ends: [at(500.0, -100.0), at(500.0, 100.0)],
        toward: None,
    };
    let course = RaceCourse {
        elements: vec![gate, mark_element(1000.0, 0.0)],
        keep_out: Vec::new(),
    };
    let chain = chain(&problem(), &course, 10.0).unwrap();
    let stretches = &chain.stretches;
    // Two for the gate, those of the mark, and the way to the goal.
    assert!(stretches.len() > 4);
    assert_eq!(stretches[0].from, origin());
    assert_eq!(stretches.last().unwrap().to, problem().goal);
    // The line is closed on the way to it and from it, never on the way across it.
    let line = [at(500.0, -100.0), at(500.0, 100.0)];
    let ends = |closed: &[[Position; 2]]| {
        closed
            .iter()
            .filter(|c| length(c[0], line[0]) < 1.0 && length(c[1], line[1]) < 1.0)
            .count()
    };
    assert_eq!(ends(&stretches[0].closed), 1);
    assert_eq!(ends(&stretches[1].closed), 0);
    assert_eq!(ends(&stretches[2].closed), 1);
    for pair in stretches.windows(2) {
        assert_eq!(pair[0].to, pair[1].from);
    }
    assert_eq!(chain.rounded.len(), 1);
    assert_eq!(chain.rounded[0].2, [2, stretches.len() - 1]);
}

#[test]
fn a_mark_named_twice_running_looks_past_itself() {
    let course = RaceCourse {
        elements: vec![mark_element(1000.0, 0.0), mark_element(1000.0, 0.0)],
        keep_out: Vec::new(),
    };
    let problem = Problem {
        goal: origin(),
        ..problem()
    };
    let chain = chain(&problem, &course, 10.0).unwrap();
    // Both look on to the goal, back west, and are rounded on the east of the mark.
    let east = |s: &Stretch| xy(&Plane::at(origin()), s.to).x > 1011.0;
    assert!(chain.stretches.iter().any(east));
}

#[test]
fn a_rounding_is_told_by_the_angle_swept() {
    let mark = at(1000.0, 0.0);
    // East, past the south of the mark, and on: anticlockwise.
    let south = [at(0.0, -100.0), at(1000.0, -100.0), at(2000.0, -100.0)];
    assert!(swept(&south, mark, RoundingSide::Port));
    assert!(!swept(&south, mark, RoundingSide::Starboard));
    let north = [at(0.0, 100.0), at(1000.0, 100.0), at(2000.0, 100.0)];
    assert!(swept(&north, mark, RoundingSide::Starboard));
    assert!(!swept(&north, mark, RoundingSide::Port));
    // To it and back the same way turns about nothing.
    let back = [at(0.0, 0.0), at(500.0, 0.0), at(0.0, 0.0)];
    assert!(!swept(&back, mark, RoundingSide::Port));
    assert!(!swept(&back, mark, RoundingSide::Starboard));
}

#[test]
fn a_route_that_enters_an_area_or_takes_the_wrong_side_is_not_kept() {
    let line = [at(0.0, -100.0), at(1000.0, -100.0), at(2000.0, -100.0)];
    let port = (at(1000.0, 0.0), RoundingSide::Port, [0, 1]);
    let starboard = (at(1000.0, 0.0), RoundingSide::Starboard, [0, 1]);
    let joins = [0, 1, 2];
    let open = Walls::default();
    assert!(keeps_course(&line, &joins, &[port], &open));
    assert!(!keeps_course(&line, &joins, &[port, starboard], &open));
    // A rounding over parts that there are not is not kept.
    let beyond = (at(1000.0, 0.0), RoundingSide::Port, [0, 2]);
    assert!(!keeps_course(&line, &joins, &[beyond], &open));
    let area = Walls {
        areas: vec![vec![
            at(1500.0, -200.0),
            at(1600.0, -200.0),
            at(1600.0, 0.0),
        ]],
        ..Walls::default()
    };
    assert!(!keeps_course(&line, &joins, &[port], &area));
}

#[test]
fn close_quarters_are_only_at_the_ends() {
    let point = |x: f64, set| CheckPoint {
        position: at(x, 0.0),
        method: engine_api::LegMethod::Rhumb,
        set,
    };
    let close = Some(LegSet::CloseQuarters);
    let ends = [at(0.0, 0.0), at(1000.0, 0.0)];
    let at_ends = [
        point(0.0, None),
        point(90.0, close),
        point(910.0, None),
        point(1000.0, close),
    ];
    assert!(!close_away(&at_ends, ends, 100.0));
    for (from, to) in [(0.0, 500.0), (500.0, 1000.0), (400.0, 600.0)] {
        let away = [point(from, None), point(to, close)];
        assert!(close_away(&away, ends, 100.0), "{from} {to}");
    }
    let passage = [point(400.0, None), point(600.0, Some(LegSet::Passage))];
    assert!(!close_away(&passage, ends, 100.0));
}

#[test]
fn each_stretch_is_timed_after_those_before_it() {
    let departing = RouteTiming::Departing {
        at: 10_000,
        speed: 2.0,
    };
    assert_eq!(
        timed(departing, 100.0),
        RouteTiming::Departing {
            at: 60_000,
            speed: 2.0
        }
    );
    let arriving = RouteTiming::Arriving {
        at: 100_000,
        speed: 4.0,
    };
    assert_eq!(
        timed(arriving, 100.0),
        RouteTiming::Arriving {
            at: 75_000,
            speed: 4.0
        }
    );
    assert_eq!(timed(RouteTiming::Any, 100.0), RouteTiming::Any);
}

#[test]
fn a_course_has_no_more_than_a_hundred_of_anything() {
    let marks = |count| RaceCourse {
        elements: vec![mark_element(0.0, 0.0); count],
        keep_out: Vec::new(),
    };
    let area = |corners| RaceCourse {
        elements: Vec::new(),
        keep_out: vec![vec![origin(); corners]],
    };
    assert!(check_course(&marks(100)).is_ok());
    assert!(check_course(&marks(101)).is_err());
    assert!(check_course(&area(3)).is_ok());
    assert!(check_course(&area(100)).is_ok());
    assert!(check_course(&area(2)).is_err());
    assert!(check_course(&area(101)).is_err());
    let both = RaceCourse {
        keep_out: vec![vec![origin(); 3]],
        ..marks(100)
    };
    assert!(check_course(&both).is_err());
}
