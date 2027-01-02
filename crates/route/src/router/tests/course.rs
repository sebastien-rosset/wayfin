//! SPEC-0231, criteria 1 to 10: race courses, on 6 km of open water and more.

use engine_api::{CourseElement, RaceCourse, RoundingSide};

use super::*;
use crate::race::solve_course;

const CLEARANCE: f64 = 100.0;

fn open_water() -> Chart {
    with(sea("A", 20.0, 1))
}

fn mark(x: f64, y: f64, leave: RoundingSide) -> CourseElement {
    CourseElement::Mark {
        at: at(x, y),
        leave,
    }
}

fn course(elements: &[CourseElement]) -> RaceCourse {
    RaceCourse {
        elements: elements.to_vec(),
        keep_out: Vec::new(),
    }
}

fn solved(problem: &Problem, course: &RaceCourse) -> Solved {
    solve_course(
        problem,
        course,
        CLEARANCE,
        &open_water(),
        &Kept::default(),
        &|| None,
    )
    .unwrap()
}

/// The places of the route, which must be clear.
fn sailed(problem: &Problem, course: &RaceCourse) -> Vec<Position> {
    match solved(problem, course) {
        Solved::Route { points, check, .. } => {
            assert!(check.clear, "{check:?}");
            let places: Vec<_> = points.iter().map(|p| p.position).collect();
            assert_eq!(places.first(), Some(&problem.start));
            assert_eq!(places.last(), Some(&problem.goal));
            places
        }
        Solved::NoRoute(why) => panic!("no route: {why:?}"),
    }
}

/// The line as places a few metres apart, in metres east and north of the origin. Written apart
/// from the router.
fn walked(places: &[Position]) -> Vec<(f64, f64)> {
    let plane = Plane::at(origin());
    let xy: Vec<_> = places
        .iter()
        .map(|p| plane.xy(Point::new(*p)))
        .map(|p| (p.x, p.y))
        .collect();
    xy.windows(2)
        .flat_map(|leg| {
            let (a, b) = (leg[0], leg[1]);
            let steps = ((b.0 - a.0).hypot(b.1 - a.1) / 5.0).ceil().max(1.0);
            (0..=steps as u32).map(move |step| {
                let part = f64::from(step) / steps;
                (a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part)
            })
        })
        .collect()
}

/// The turns about each mark that the walk makes while it is within 250 m of it: positive for
/// anticlockwise, one value for each visit.
fn visits(walk: &[(f64, f64)], mark: (f64, f64)) -> Vec<f64> {
    let mut visits = Vec::new();
    let mut last: Option<f64> = None;
    for place in walk {
        let (x, y) = (place.0 - mark.0, place.1 - mark.1);
        if x.hypot(y) > 250.0 {
            last = None;
            continue;
        }
        let angle = y.atan2(x).to_degrees();
        match last {
            None => visits.push(0.0),
            Some(before) => {
                let turned = (angle - before + 540.0).rem_euclid(360.0) - 180.0;
                *visits.last_mut().unwrap() += turned;
            }
        }
        last = Some(angle);
    }
    visits
}

fn nearest_to(walk: &[(f64, f64)], mark: (f64, f64)) -> f64 {
    walk.iter()
        .map(|p| (p.0 - mark.0).hypot(p.1 - mark.1))
        .fold(f64::INFINITY, f64::min)
}

/// Where the walk crosses the upright line `x` between `south` and `north`: 1 eastward, -1
/// westward.
fn crossings(walk: &[(f64, f64)], x: f64, south: f64, north: f64) -> Vec<i32> {
    walk.windows(2)
        .filter_map(|pair| {
            let (a, b) = (pair[0], pair[1]);
            let across = (a.0 < x) != (b.0 < x);
            let y = a.1 + (x - a.0) / (b.0 - a.0) * (b.1 - a.1);
            (across && (south..=north).contains(&y)).then_some(if b.0 > a.0 { 1 } else { -1 })
        })
        .collect()
}

#[test]
fn a_windward_mark_is_rounded_on_the_side_given() {
    for (leave, sense) in [(RoundingSide::Port, 1.0), (RoundingSide::Starboard, -1.0)] {
        // Out east to the mark and back.
        let problem = Problem {
            goal: at(0.0, 0.0),
            ..by_day()
        };
        let walk = walked(&sailed(&problem, &course(&[mark(3000.0, 0.0, leave)])));
        let turns = visits(&walk, (3000.0, 0.0));
        assert_eq!(turns.len(), 1, "{turns:?}");
        assert!(turns[0] * sense > 150.0, "{turns:?}");
        assert!(nearest_to(&walk, (3000.0, 0.0)) >= CLEARANCE);
    }
}

#[test]
fn a_mark_beside_the_way_is_left_on_its_side() {
    for (leave, sense) in [(RoundingSide::Port, 1.0), (RoundingSide::Starboard, -1.0)] {
        let problem = Problem {
            goal: at(6000.0, 0.0),
            ..by_day()
        };
        let walk = walked(&sailed(&problem, &course(&[mark(3000.0, 10.0, leave)])));
        let turns = visits(&walk, (3000.0, 10.0));
        assert!(turns[0] * sense > 0.0, "{turns:?}");
        assert!(nearest_to(&walk, (3000.0, 10.0)) >= CLEARANCE);
    }
}

#[test]
fn a_line_is_crossed_between_its_ends_and_in_its_direction() {
    // A gate across the way, crossed eastward, and one that must be crossed westward, which
    // is sailed from beyond it.
    for (toward, sense) in [
        (std::f64::consts::FRAC_PI_2, 1),
        (-std::f64::consts::FRAC_PI_2, -1),
    ] {
        let gate = CourseElement::Line {
            ends: [at(3000.0, 400.0), at(3000.0, 900.0)],
            toward: Some(toward),
        };
        let problem = Problem {
            goal: at(6000.0, 0.0),
            ..by_day()
        };
        let walk = walked(&sailed(&problem, &course(&[gate])));
        let through = crossings(&walk, 3000.0, 400.0, 900.0);
        assert_eq!(through.first(), Some(&sense), "{through:?}");
        assert!(nearest_to(&walk, (3000.0, 400.0)) >= CLEARANCE);
        assert!(nearest_to(&walk, (3000.0, 900.0)) >= CLEARANCE);
    }
}

#[test]
fn no_leg_enters_a_keep_out_area() {
    let problem = Problem {
        goal: at(3000.0, 0.0),
        ..by_day()
    };
    let area = vec![
        at(1400.0, -300.0),
        at(1600.0, -300.0),
        at(1600.0, 200.0),
        at(1400.0, 200.0),
    ];
    let course = RaceCourse {
        elements: Vec::new(),
        keep_out: vec![area],
    };
    let walk = walked(&sailed(&problem, &course));
    let inside = |p: &(f64, f64)| (1401.0..1599.0).contains(&p.0) && (-299.0..199.0).contains(&p.1);
    assert!(!walk.iter().any(inside));
}

#[test]
fn a_course_that_cannot_be_sailed_has_no_route() {
    let around = |x: f64, y: f64| {
        vec![
            at(x - 300.0, y - 300.0),
            at(x + 300.0, y - 300.0),
            at(x + 300.0, y + 300.0),
            at(x - 300.0, y + 300.0),
        ]
    };
    let course = RaceCourse {
        elements: vec![mark(1500.0, 0.0, RoundingSide::Port)],
        keep_out: vec![around(1500.0, 0.0)],
    };
    assert!(matches!(solved(&by_day(), &course), Solved::NoRoute(_)));
}

#[test]
fn what_is_no_course_is_refused() {
    let line = CourseElement::Line {
        ends: [at(1000.0, 0.0), at(1000.0, 0.0)],
        toward: None,
    };
    let two_corners = RaceCourse {
        elements: Vec::new(),
        keep_out: vec![vec![at(0.0, 500.0), at(100.0, 500.0)]],
    };
    let many = course(&vec![mark(1000.0, 0.0, RoundingSide::Port); 101]);
    for wrong in [course(&[line]), two_corners, many] {
        let answer = solve_course(
            &by_day(),
            &wrong,
            CLEARANCE,
            &open_water(),
            &Kept::default(),
            &|| None,
        );
        assert_eq!(answer, Err(ChartQueryError::BadRequest));
    }
}

#[test]
fn an_empty_course_changes_nothing() {
    let with_none = solved(&by_day(), &RaceCourse::default());
    let without = solve(&by_day(), &open_water(), &Kept::default(), &|| None).unwrap();
    assert_eq!(with_none, without);
}

#[test]
fn night_margins_apply_when_the_boat_comes_to_a_stretch_after_dark() {
    let problem = Problem {
        goal: at(0.0, 0.0),
        ..problem(RouteTiming::Arriving {
            at: MIDNIGHT,
            speed: 3.0,
        })
    };
    let Solved::Route { legs, .. } =
        solved(&problem, &course(&[mark(3000.0, 0.0, RoundingSide::Port)]))
    else {
        panic!("no route");
    };
    assert!(legs.iter().all(|leg| leg.night));
    assert_eq!(legs.last().unwrap().arrives, Some(MIDNIGHT));
}

/// SPEC-0003 case S9: three marks with alternating sides, one rounded twice, a gate, a finish
/// line and a keep-out area.
#[test]
fn the_reference_course_is_sailed() {
    let gate = CourseElement::Line {
        ends: [at(2000.0, -200.0), at(2000.0, 200.0)],
        toward: Some(-std::f64::consts::FRAC_PI_2),
    };
    let finish = CourseElement::Line {
        ends: [at(500.0, -1500.0), at(500.0, -1100.0)],
        toward: Some(-std::f64::consts::FRAC_PI_2),
    };
    let elements = [
        mark(4000.0, 0.0, RoundingSide::Port),
        mark(2500.0, 1500.0, RoundingSide::Starboard),
        gate,
        mark(4000.0, 0.0, RoundingSide::Port),
        mark(1500.0, -1500.0, RoundingSide::Starboard),
        finish,
    ];
    let area = vec![
        at(900.0, 500.0),
        at(1600.0, 500.0),
        at(1600.0, 1200.0),
        at(900.0, 1200.0),
    ];
    let problem = Problem {
        goal: at(0.0, -1300.0),
        ..by_day()
    };
    let course = RaceCourse {
        elements: elements.to_vec(),
        keep_out: vec![area],
    };
    let walk = walked(&sailed(&problem, &course));
    let first = visits(&walk, (4000.0, 0.0));
    assert_eq!(first.len(), 2, "{first:?}");
    assert!(first.iter().all(|&turn| turn > 30.0), "{first:?}");
    for (at, sense) in [((2500.0, 1500.0), -1.0), ((1500.0, -1500.0), -1.0)] {
        let turns = visits(&walk, at);
        assert!(turns.len() == 1 && turns[0] * sense > 30.0, "{turns:?}");
    }
    for mark in [(4000.0, 0.0), (2500.0, 1500.0), (1500.0, -1500.0)] {
        assert!(nearest_to(&walk, mark) >= CLEARANCE);
    }
    // Eastward on the way out, before the gate is next; then westward as the course asks.
    assert_eq!(crossings(&walk, 2000.0, -200.0, 200.0), [1, -1]);
    assert_eq!(crossings(&walk, 500.0, -1500.0, -1100.0), [-1]);
    let inside = |p: &(f64, f64)| (901.0..1599.0).contains(&p.0) && (501.0..1199.0).contains(&p.1);
    assert!(!walk.iter().any(inside));
}

// SPEC-0231, criterion 11: the crossing place is chosen where the line can be crossed.
#[test]
fn a_gate_is_crossed_where_it_is_clear() {
    // The gate is foul from its southern end to 500 m north of the straight way: on the places
    // of the crossing first picked, and then only between them.
    let gate = CourseElement::Line {
        ends: [at(3000.0, -300.0), at(3000.0, 1500.0)],
        toward: Some(std::f64::consts::FRAC_PI_2),
    };
    let problem = Problem {
        goal: at(6000.0, 0.0),
        ..by_day()
    };
    for (west, east) in [(2800.0, 3200.0), (2990.0, 3010.0)] {
        let chart = with([thing("B", Class::Land, square(west, -400.0, east, 500.0))]);
        let solved = solve_course(
            &problem,
            &course(std::slice::from_ref(&gate)),
            CLEARANCE,
            &chart,
            &Kept::default(),
            &|| None,
        )
        .unwrap();
        let Solved::Route { points, check, .. } = solved else {
            panic!("{solved:?}");
        };
        assert!(check.clear, "{check:?}");
        let places: Vec<_> = points.iter().map(|p| p.position).collect();
        let walk = walked(&places);
        assert_eq!(crossings(&walk, 3000.0, 500.0, 1500.0), [1]);
        assert_eq!(crossings(&walk, 3000.0, -300.0, 500.0), [0_i32; 0]);
    }
}

/// A gate from `south` to `north` at `x`, crossed eastward.
fn eastward(x: f64, south: f64, north: f64) -> CourseElement {
    CourseElement::Line {
        ends: [at(x, south), at(x, north)],
        toward: Some(std::f64::consts::FRAC_PI_2),
    }
}

fn land(west: f64, south: f64, east: f64, north: f64) -> Thing {
    thing("B", Class::Land, square(west, south, east, north))
}

// SPEC-0231, criterion 11: also where it is the whole route that refuses the place.
#[test]
fn a_place_that_the_whole_route_refuses_is_left() {
    let problem = Problem {
        goal: at(6000.0, 0.0),
        ..by_day()
    };
    let gate = course(&[eastward(3000.0, -300.0, 1500.0)]);
    for half in [120.0, 130.0, 150.0] {
        let chart = with([land(3000.0 - half, -half, 3000.0 + half, half)]);
        let solved = solve_course(
            &problem,
            &gate,
            CLEARANCE,
            &chart,
            &Kept::default(),
            &|| None,
        )
        .unwrap();
        assert!(matches!(solved, Solved::Route { .. }), "{half}: {solved:?}");
    }
}

// SPEC-0231, criterion 11: every place of a later line is tried again after an earlier one moves.
#[test]
fn an_earlier_line_is_moved_and_the_later_one_tried_again() {
    let problem = Problem {
        goal: at(5000.0, 0.0),
        ..by_day()
    };
    let gates = course(&[
        eastward(2000.0, -600.0, 600.0),
        eastward(3000.0, -600.0, 600.0),
    ]);
    let chart = with([
        land(1995.0, 150.0, 2500.0, 190.0),
        land(1995.0, -190.0, 2500.0, -150.0),
        land(2400.0, -190.0, 2500.0, 190.0),
        land(2700.0, 300.0, 3300.0, 800.0),
        land(2700.0, -800.0, 3300.0, -300.0),
    ]);
    let solved = solve_course(
        &problem,
        &gates,
        CLEARANCE,
        &chart,
        &Kept::default(),
        &|| None,
    )
    .unwrap();
    assert!(matches!(solved, Solved::Route { .. }), "{solved:?}");
}

// SPEC-0231, criterion 11: time that runs out is said, not what an earlier place met.
#[test]
fn a_time_limit_reached_while_places_are_tried_is_what_is_said() {
    let problem = Problem {
        goal: at(6000.0, 0.0),
        ..by_day()
    };
    let gate = course(&[eastward(3000.0, -300.0, 1500.0)]);
    let chart = with([land(2800.0, -400.0, 3200.0, 500.0)]);
    let asked = std::cell::Cell::new(0_u32);
    let solve = |limit: u32| {
        asked.set(0);
        let halted = || {
            asked.set(asked.get() + 1);
            (asked.get() > limit).then_some(crate::router::Halt::OutOfTime)
        };
        solve_course(
            &problem,
            &gate,
            CLEARANCE,
            &chart,
            &Kept::default(),
            &halted,
        )
        .unwrap()
    };
    assert!(matches!(solve(u32::MAX), Solved::Route { .. }));
    let whole = asked.get();
    for tenth in 1..10 {
        let found = solve(whole / 10 * tenth);
        assert!(
            matches!(
                found,
                Solved::NoRoute(NoRoute::OutOfTime) | Solved::Route { .. }
            ),
            "{tenth}: {found:?}"
        );
    }
}
