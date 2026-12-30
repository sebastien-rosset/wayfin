//! SPEC-0199, criterion 10: a route planned over a compiled store through `engine-api` passes the
//! check of a drawn route.

use engine_api::{ChartQueryError, NoRoute, RouteAnswer, RoutingProblem, Stop};

use super::*;

fn problem(start: Position, goal: Position) -> RoutingProblem {
    RoutingProblem {
        start,
        goal,
        boat: Some(BoatDimensions {
            draft: 2.0,
            air_draft: 15.0,
            beam: 4.0,
        }),
        profile: None,
        timing: RouteTiming::Any,
    }
}

#[test]
fn a_planned_route_passes_the_check_of_a_drawn_one() {
    let dir = Dir::new();
    // 20 m of water with a row of rocks from 10.000° to 10.010° E along 50.5° N.
    dir.add(&cell("C1", 10.0, 50.0, 20.0, 100, None));
    let charts = open(&dir);
    let asked = problem(at(10.005, 50.495), at(10.005, 50.505));
    let answer = charts.plan_route(&asked, &Stop::default()).unwrap();
    let RouteAnswer::Route(route) = answer else {
        panic!("{answer:?}");
    };
    assert!(route.checked.check.clear);
    assert!(route.points.len() > 2, "{route:?}");
    assert!(route.length.metres() > 1_100.0, "{route:?}");
    let drawn = charts
        .check_route(&route.points, asked.boat.as_ref(), None, &asked.timing)
        .unwrap();
    assert_eq!(drawn, route.checked);
    assert_eq!(
        charts.plan_route(&asked, &Stop::default()).unwrap(),
        RouteAnswer::Route(route)
    );
}

#[test]
fn what_cannot_be_planned_is_said() {
    let dir = Dir::new();
    dir.add(&cell("C1", 10.0, 50.0, 20.0, 0, None));
    let charts = open(&dir);
    let far = problem(at(10.5, 50.5), at(10.5, 54.0));
    let answer = charts.plan_route(&far, &Stop::default()).unwrap();
    assert_eq!(answer, RouteAnswer::NoRoute(NoRoute::TooFar));
    // The goal is off the chart, which is said of the goal before anything is searched.
    let off = problem(at(10.5, 50.5), at(10.5, 51.5));
    let answer = charts.plan_route(&off, &Stop::default()).unwrap();
    assert!(
        matches!(answer, RouteAnswer::NoRoute(NoRoute::GoalNotClear(_))),
        "{answer:?}"
    );
    let unknown = RoutingProblem {
        profile: Some("none-such".into()),
        ..problem(at(10.5, 50.5), at(10.51, 50.5))
    };
    assert!(matches!(
        charts.plan_route(&unknown, &Stop::default()),
        Err(ChartQueryError::Profile(_))
    ));
}

/// Criterion 14: what was built for a route is not used once a chart changes.
#[test]
fn a_route_after_a_new_chart_keeps_off_what_it_shows() {
    let dir = Dir::new();
    dir.add(&cell("C1", 10.0, 50.0, 20.0, 0, None));
    let charts = open(&dir);
    let asked = problem(at(10.005, 50.495), at(10.005, 50.505));
    let RouteAnswer::Route(before) = charts.plan_route(&asked, &Stop::default()).unwrap() else {
        panic!("no route");
    };
    assert_eq!(before.points.len(), 2);
    // A newer edition of the cell, with the row of rocks.
    dir.add(&cell("C1", 10.0, 50.0, 20.0, 100, None));
    let RouteAnswer::Route(after) = charts.plan_route(&asked, &Stop::default()).unwrap() else {
        panic!("no route");
    };
    assert!(after.points.len() > 2, "{after:?}");
}

/// SPEC-0206, criterion 11.
#[test]
fn a_stopped_solve_is_answered_with_nothing() {
    let dir = Dir::new();
    dir.add(&cell("C1", 10.0, 50.0, 20.0, 0, None));
    let charts = open(&dir);
    let asked = problem(at(10.005, 50.495), at(10.005, 50.505));
    let stop = Stop::default();
    stop.stop();
    assert_eq!(
        charts.plan_route(&asked, &stop),
        Err(ChartQueryError::Stopped)
    );
}
