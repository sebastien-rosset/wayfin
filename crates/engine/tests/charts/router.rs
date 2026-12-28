//! SPEC-0199, criterion 10: a route planned over a compiled store through `engine-api` passes the
//! check of a drawn route.

use engine_api::{ChartQueryError, NoRoute, RouteAnswer, RoutingProblem};

use super::*;

fn problem(start: Position, goal: Position) -> RoutingProblem {
    RoutingProblem {
        start,
        goal,
        boat: BoatDimensions {
            draft: 2.0,
            air_draft: 15.0,
            beam: 4.0,
        },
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
    let answer = charts.plan_route(&asked).unwrap();
    let RouteAnswer::Route(route) = answer else {
        panic!("{answer:?}");
    };
    assert!(route.checked.check.clear);
    assert!(route.points.len() > 2, "{route:?}");
    assert!(route.length.metres() > 1_100.0, "{route:?}");
    let drawn = charts
        .check_route(&route.points, &asked.boat, None, &asked.timing)
        .unwrap();
    assert_eq!(drawn, route.checked);
    assert_eq!(
        charts.plan_route(&asked).unwrap(),
        RouteAnswer::Route(route)
    );
}

#[test]
fn what_cannot_be_planned_is_said() {
    let dir = Dir::new();
    dir.add(&cell("C1", 10.0, 50.0, 20.0, 0, None));
    let charts = open(&dir);
    let far = problem(at(10.5, 50.5), at(10.5, 54.0));
    let answer = charts.plan_route(&far).unwrap();
    assert_eq!(answer, RouteAnswer::NoRoute(NoRoute::TooFar));
    // The goal is off the chart, which is said of the goal before anything is searched.
    let off = problem(at(10.5, 50.5), at(10.5, 51.5));
    let answer = charts.plan_route(&off).unwrap();
    assert!(
        matches!(answer, RouteAnswer::NoRoute(NoRoute::GoalNotClear(_))),
        "{answer:?}"
    );
    let unknown = RoutingProblem {
        profile: Some("none-such".into()),
        ..problem(at(10.5, 50.5), at(10.51, 50.5))
    };
    assert!(matches!(
        charts.plan_route(&unknown),
        Err(ChartQueryError::Profile(_))
    ));
}
