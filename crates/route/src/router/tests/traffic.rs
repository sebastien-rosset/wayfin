//! SPEC-0205, criteria 1 to 3 and 6: traffic separation schemes.

use super::super::water::Heeded;
use super::*;

fn lane(west: f64, south: f64, east: f64, north: f64, direction: &str) -> Thing {
    thing("B", Class::TrafficLane, square(west, south, east, north)).attribute(117, direction)
}

fn zone(west: f64, south: f64, east: f64, north: f64) -> Thing {
    let shape = square(west, south, east, north);
    thing("B", Class::TrafficSeparationZone, shape)
}

/// How far east and north the legs go within the box, sampled every metre or so.
fn east_within(places: &[Position], west: f64, south: f64, east: f64, north: f64) -> [f64; 2] {
    let plane = Plane::at(origin());
    let mut most = [0.0_f64; 2];
    for pair in places.windows(2) {
        let [from, to] = [pair[0], pair[1]].map(|at| plane.xy(Point::new(at)));
        let inside: Vec<Xy> = (0..=2_000)
            .map(|step| f64::from(step) / 2_000.0)
            .map(|t| Xy {
                x: from.x + (to.x - from.x) * t,
                y: from.y + (to.y - from.y) * t,
            })
            .filter(|at| at.x > west && at.x < east && at.y > south && at.y < north)
            .collect();
        if let (Some(first), Some(last)) = (inside.first(), inside.last()) {
            most[0] += (last.x - first.x).abs();
            most[1] += (last.y - first.y).abs();
        }
    }
    most
}

// Criterion 2: a zone along the way is not sailed along.
#[test]
fn a_separation_zone_is_not_sailed_along() {
    let chart = with([
        zone(300.0, -100.0, 1700.0, 100.0),
        lane(300.0, 100.0, 1700.0, 400.0, "270"),
        lane(300.0, -400.0, 1700.0, -100.0, "90"),
    ]);
    let (places, _) = route(&by_day(), &chart);
    // Through the eastbound lane, or clear of the scheme.
    let [along, _] = east_within(&places, 300.0, -100.0, 1700.0, 100.0);
    assert!(along < 130.0, "{along} {places:?}");
}

// Criterion 2: the line between two lanes is crossed only, like a zone.
#[test]
fn a_separation_line_is_not_sailed_along() {
    let line = Shape::Line(vec![m(300.0, 0.0), m(1700.0, 0.0)]);
    let chart = with([
        thing("B", Class::TrafficSeparationLine, line),
        lane(300.0, 0.0, 1700.0, 300.0, "270"),
        lane(300.0, -300.0, 1700.0, 0.0, "90"),
    ]);
    let (places, _) = route(&by_day(), &chart);
    // Not on the line, and never on its westbound side.
    let [along, _] = east_within(&places, 300.0, -0.5, 1700.0, 0.5);
    let [wrong, _] = east_within(&places, 300.0, 0.5, 1700.0, 300.0);
    assert!(along < 50.0 && wrong == 0.0, "{along} {wrong} {places:?}");
}

// Criteria 1 and 2: a scheme across the way is crossed near a right angle to its lanes.
#[test]
fn a_scheme_is_crossed_near_a_right_angle() {
    let chart = with([
        lane(600.0, -2_000.0, 900.0, 2_000.0, "180"),
        zone(900.0, -2_000.0, 1100.0, 2_000.0),
        lane(1100.0, -2_000.0, 1400.0, 2_000.0, "0"),
    ]);
    let mut problem = by_day();
    problem.goal = at(2000.0, 1800.0);
    let (places, _) = route(&problem, &chart);
    // Within the zone's width, the leg goes at most tan 30° of it to the north.
    let [east, north] = east_within(&places, 900.0, -2_000.0, 1100.0, 2_000.0);
    assert!(east > 150.0, "{places:?}");
    assert!(
        north <= east * 30_f64.to_radians().tan() + 1.0,
        "{places:?}"
    );
}

// Criterion 6: with no way but along a zone, there is no route and the zone is named.
#[test]
fn a_zone_that_closes_the_way_is_named() {
    let land = |south: f64, north: f64| {
        let shape = square(-25_000.0, south, 27_000.0, north);
        thing("B", Class::Land, shape)
    };
    // A zone that fills a strait, its lane running across it, so that it could only be sailed
    // along.
    let chart = with([
        land(100.0, 25_000.0),
        land(-25_000.0, -100.0),
        zone(500.0, -100.0, 1500.0, 100.0),
        lane(1500.0, -100.0, 1600.0, 100.0, "90"),
    ]);
    let why = none(&by_day(), &chart);
    let NoRoute::NoWay(closing) = &why else {
        panic!("{why:?}");
    };
    let classes: Vec<_> = closing.iter().map(|named| named.found.class).collect();
    assert_eq!(classes, [Some(Class::TrafficSeparationZone)]);
}

// Criterion 3: a lane that leads the way is followed; one that leads against it is gone round.
#[test]
fn a_lane_is_followed_in_its_direction_or_kept_clear_of() {
    let scheme = |direction| with([lane(500.0, -200.0, 1500.0, 200.0, direction)]);
    assert_eq!(route(&by_day(), &scheme("90")).0.len(), 2);
    let (places, _) = route(&by_day(), &scheme("270"));
    let [east, _] = east_within(&places, 500.0, -200.0, 1500.0, 200.0);
    assert!(east < 100.0, "{east} {places:?}");
}

// Criterion 2: an end that lies in a zone is reached, without sailing along the zone to it.
#[test]
fn an_end_in_a_zone_is_reached_without_sailing_along_it() {
    let chart = with([
        zone(300.0, -100.0, 3_000.0, 100.0),
        lane(300.0, 100.0, 3_000.0, 400.0, "270"),
        lane(300.0, -400.0, 3_000.0, -100.0, "90"),
    ]);
    let (places, _) = route(&by_day(), &chart);
    let [along, _] = east_within(&places, 300.0, -100.0, 3_000.0, 100.0);
    assert!(along <= 500.0, "{along} {places:?}");
}

/// A strait with a zone along its middle and a lane for westbound traffic either side, which a
/// route eastward can take only by giving no heed to them.
fn scheme_along_the_way() -> Chart {
    with([
        zone(300.0, -100.0, 1700.0, 100.0),
        lane(300.0, 100.0, 1700.0, 400.0, "270"),
        lane(300.0, -400.0, 1700.0, -100.0, "270"),
    ])
}

fn unheeding(mut problem: Problem) -> Problem {
    problem.day.traffic_rules = false;
    problem.night.traffic_rules = false;
    problem
}

// Criterion 16: with the traffic rules off, a route runs along a zone as along open water.
#[test]
fn with_the_rules_off_a_scheme_shapes_no_route() {
    let (places, _) = route(&unheeding(by_day()), &scheme_along_the_way());
    assert_eq!(places.len(), 2, "{places:?}");
}

// Criterion 17: what only serves the rules is not built: no lane or zone is held to bar a leg,
// and the mesh has no places of theirs.
#[test]
fn with_the_rules_off_nothing_is_built_for_them() {
    let area = area(origin(), at(2000.0, 0.0), 1.0).unwrap();
    let built = |chart: &Chart, traffic: bool| {
        let heeded = Heeded {
            traffic,
            avoid_channels: false,
            scheme_distance: None,
            turbulence: false,
        };
        let water = Water::read(&area, chart, &Kept::default(), heeded, &|| None)
            .unwrap()
            .unwrap();
        (water.triangles().len(), water.barring())
    };
    let open = with([]);
    let scheme = scheme_along_the_way();
    assert_eq!(built(&scheme, false), built(&open, false));
    let heeded = built(&scheme, true);
    assert!(
        heeded.0 > built(&open, true).0 && heeded.1 > 0,
        "{heeded:?}"
    );
}

// Criterion 17: what was built with the rules on is not taken for a solve with them off.
#[test]
fn what_was_built_under_one_setting_is_not_used_under_the_other() {
    let chart = scheme_along_the_way();
    let kept = Kept::default();
    let points = |problem: &Problem| match solve(problem, &chart, &kept, &|| None).unwrap() {
        Solved::Route { points, .. } => points.len(),
        Solved::NoRoute(why) => panic!("{why:?}"),
    };
    let heeding = points(&by_day());
    assert!(heeding > 2);
    assert_eq!(points(&unheeding(by_day())), 2);
    assert_eq!(points(&by_day()), heeding);
}
