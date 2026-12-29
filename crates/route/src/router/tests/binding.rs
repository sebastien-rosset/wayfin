//! SPEC-0206, criteria 1 to 6: an answer of no route names the limit that binds, and where.

use engine_api::{Binding, Clearance, FindingKind, Limit};

use super::*;

/// The one thing named where there is no way past a strait closed by `across`, from x 900 m to
/// 1100 m.
fn named(across: Thing) -> Binding {
    let shore =
        |south: f64, north: f64| thing("B", Class::Land, square(-25_000.0, south, 27_000.0, north));
    let chart = with([shore(600.0, 25_000.0), shore(-25_000.0, -600.0), across]);
    let why = none(&by_day(), &chart);
    let NoRoute::NoWay(mut closing) = why else {
        panic!("{why:?}");
    };
    assert_eq!(closing.len(), 1, "{closing:?}");
    closing.remove(0)
}

fn across() -> Shape {
    square(900.0, -700.0, 1100.0, 700.0)
}

/// Criterion 1.
#[test]
fn too_little_water_names_the_depth_needed_and_charted() {
    let found = named(thing("B", Class::DepthArea, across()).depth(1.0));
    // The margin under the keel is given up before the router gives up.
    let needed = Limit::Depth {
        draft: 2.0,
        under_keel: 0.0,
    };
    assert_eq!(found.limit, Some(needed));
    assert_eq!(found.found.kind, FindingKind::Shallow { depth: 1.0 });
    assert!(found.found.position.longitude_degrees() > 10.0);
}

/// Criterion 2.
#[test]
fn too_low_a_bridge_names_the_air_draft_and_what_is_charted() {
    let bridge = thing("B", Class::Bridge, square(990.0, -700.0, 1010.0, 700.0))
        .values(|v| v.vertical_clearance = Value::Given(10.0));
    let found = named(bridge);
    let needed = Limit::Overhead {
        air_draft: 15.0,
        overhead: 1.0,
    };
    assert_eq!(found.limit, Some(needed));
    assert_eq!(found.found.class, Some(Class::Bridge));
    let charted = FindingKind::OverheadTooLow {
        clearance: Some(10.0),
    };
    assert_eq!(found.found.kind, charted);
}

/// Criterion 3: with the margin given up, what is left of it is the hull.
#[test]
fn a_gap_narrower_than_the_boat_names_the_margin_from_land() {
    let (problem, chart) = walls(3.0);
    let why = none(&problem, &chart);
    let NoRoute::NoWay(closing) = &why else {
        panic!("{why:?}");
    };
    let limit = Limit::Clearance {
        from: Clearance::Land,
        metres: 0.0,
        beam: 4.0,
    };
    let limits: Vec<_> = closing.iter().map(|b| b.limit).collect();
    assert_eq!(limits, [Some(limit)]);
}

/// Criterion 4.
#[test]
fn a_closed_area_and_a_lane_are_named() {
    let closed = thing("B", Class::RestrictedArea, across()).attribute(131, "7");
    let found = named(closed);
    assert_eq!(found.limit, Some(Limit::Entry));
    assert_eq!(found.found.class, Some(Class::RestrictedArea));
    let lane = thing(
        "B",
        Class::TrafficLane,
        square(500.0, -700.0, 1500.0, 700.0),
    )
    .attribute(117, "270");
    let found = named(lane);
    assert_eq!(found.limit, Some(Limit::Lane));
    assert_eq!(found.found.class, Some(Class::TrafficLane));
}

/// Criterion 6: water that no chart covers is not a limit of the boat's.
#[test]
fn what_is_not_a_limit_is_named_as_none() {
    let ring = |west: f64, east: f64| square(west, -25_000.0, east, 25_000.0);
    let half = |west: f64, east: f64| {
        vec![
            thing("B", Class::Coverage, ring(west, east))
                .values(|v| v.coverage_category = Value::Given(1)),
            thing("B", Class::DepthArea, ring(west, east)).depth(20.0),
        ]
    };
    let chart = Chart(
        half(-25_000.0, 900.0)
            .into_iter()
            .chain(half(1_100.0, 27_000.0))
            .collect(),
    );
    let why = none(&by_day(), &chart);
    let NoRoute::NoWay(closing) = &why else {
        panic!("{why:?}");
    };
    assert!(closing.iter().all(|b| b.limit.is_none()), "{closing:?}");
}

/// Criterion 3: a pier, a mark and a separation zone are each named for what they are.
#[test]
fn each_kind_of_thing_that_closes_names_its_own_limit() {
    let clear = |from| {
        Some(Limit::Clearance {
            from,
            metres: 0.0,
            beam: 4.0,
        })
    };
    let pier = named(thing("B", Class::ShorelineConstruction, across()));
    assert_eq!(pier.limit, clear(Clearance::Structures));
    // Buoys too close together for the boat to pass between, from shore to shore.
    let buoys = (-600..=600)
        .step_by(3)
        .map(|y| thing("B", Class::SpecialBuoy, point(1000.0, f64::from(y))));
    let shore =
        |south: f64, north: f64| thing("B", Class::Land, square(-25_000.0, south, 27_000.0, north));
    let chart = with(buoys.chain([shore(600.0, 25_000.0), shore(-25_000.0, -600.0)]));
    let NoRoute::NoWay(closing) = none(&by_day(), &chart) else {
        panic!("a route");
    };
    let limits: Vec<_> = closing.iter().map(|b| b.limit).collect();
    assert_eq!(limits, [clear(Clearance::Marks)]);
    // A zone beside a lane, along the whole of the strait.
    let chart = with([
        shore(100.0, 25_000.0),
        shore(-25_000.0, -100.0),
        thing(
            "B",
            Class::TrafficSeparationZone,
            square(500.0, -100.0, 1500.0, 100.0),
        ),
        thing(
            "B",
            Class::TrafficLane,
            square(1500.0, -100.0, 1600.0, 100.0),
        )
        .attribute(117, "90"),
    ]);
    let NoRoute::NoWay(closing) = none(&by_day(), &chart) else {
        panic!("a route");
    };
    let limits: Vec<_> = closing.iter().map(|b| b.limit).collect();
    assert_eq!(limits, [Some(Limit::Separation)]);
}

/// Criteria 1 and 3: an end is judged by its own limits, the start's by day and the goal's in
/// the dark that the passage ends in.
#[test]
fn an_end_that_is_not_clear_names_its_own_limit() {
    let block = |x: f64| {
        thing(
            "B",
            Class::Land,
            square(x - 100.0, -100.0, x + 100.0, 100.0),
        )
    };
    let beam = |x: f64| {
        // Over an hour across the 2 km, from before sunset.
        let mut problem = problem(RouteTiming::Departing {
            at: NOON + 7 * 3_600_000,
            speed: 0.5,
        });
        problem.night.beam = 6.0;
        let found = match none(&problem, &with([block(x)])) {
            NoRoute::StartNotClear(found) | NoRoute::GoalNotClear(found) => found,
            why => panic!("{why:?}"),
        };
        match found.first().and_then(|b| b.limit) {
            Some(Limit::Clearance { beam, .. }) => beam,
            other => panic!("{other:?}"),
        }
    };
    assert!((beam(0.0) - 4.0).abs() < f64::EPSILON);
    assert!((beam(2000.0) - 6.0).abs() < f64::EPSILON);
}
