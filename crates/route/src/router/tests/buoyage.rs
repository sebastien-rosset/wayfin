//! SPEC-0205, criteria 11 to 14: lateral marks.

use super::*;

/// A lateral mark: `category` is 1 for port-hand and 2 for starboard-hand.
fn mark(category: &str, x: f64, y: f64) -> Thing {
    thing("B", Class::LateralBuoy, point(x, y)).attribute(36, category)
}

/// Where the charts say the direction of buoyage, in degrees.
fn direction(degrees: &str) -> Thing {
    let all = square(-25_000.0, -25_000.0, 27_000.0, 25_000.0);
    thing("B", Class::LocalDirectionOfBuoyage, all).attribute(117, degrees)
}

/// How far north the route is where it is level with the mark, in metres.
fn north_at(places: &[Position], x: f64) -> f64 {
    let plane = Plane::at(origin());
    places
        .windows(2)
        .find_map(|pair| {
            let [from, to] = [pair[0], pair[1]].map(|at| plane.xy(Point::new(at)));
            (from.x <= x && to.x >= x && to.x > from.x)
                .then_some(from.y + (to.y - from.y) * (x - from.x) / (to.x - from.x))
        })
        .expect("the route goes past")
}

fn outside_noted(problem: &Problem, chart: &Chart) -> (Vec<Position>, bool) {
    let Solved::Route { points, check, .. } =
        solve(problem, chart, &Kept::default(), &|| None).unwrap()
    else {
        panic!("no route")
    };
    assert!(check.clear, "{check:?}");
    let noted = check
        .findings
        .iter()
        .any(|f| f.kind == FindingKind::OutsideChannel);
    (points.iter().map(|p| p.position).collect(), noted)
}

// Criterion 12: where the two ways are as long, the mark is left on its side. The direction of
// buoyage is east, so the channel is south of a port-hand mark and north of a starboard-hand one.
#[test]
fn a_mark_is_left_on_the_side_that_the_direction_of_buoyage_gives() {
    for (category, wanted) in [("1", -1.0), ("2", 1.0)] {
        // A little nearer the side that is wanted, so that the other way is the shorter.
        let chart = with([direction("90"), mark(category, 1000.0, wanted * 5.0)]);
        let (places, noted) = outside_noted(&by_day(), &chart);
        let north = north_at(&places, 1000.0);
        assert!(north * wanted > 20.0, "{category}: {north} {places:?}");
        assert!(!noted, "{category}");
    }
}

// Criterion 12: with water enough, the other side may be taken, and the leg says so.
#[test]
fn a_mark_is_passed_outside_where_that_is_shorter_and_the_leg_says_so() {
    let chart = with([direction("90"), mark("1", 1000.0, -200.0)]);
    let (places, noted) = outside_noted(&by_day(), &chart);
    assert_eq!(places.len(), 2, "{places:?}");
    assert!(noted);
}

// Criterion 13: with no direction to tell, no side is preferred and the mark is kept off.
#[test]
fn a_mark_with_no_direction_to_tell_has_no_side() {
    let chart = with([mark("1", 1000.0, -5.0)]);
    let (places, noted) = outside_noted(&by_day(), &chart);
    let north = north_at(&places, 1000.0);
    assert!(north > 25.0, "{north} {places:?}");
    assert!(!noted);
}

// Criterion 11: with no water outside them, the route goes between each pair in order.
#[test]
fn a_route_passes_between_the_pairs_of_a_channel_with_no_water_beside_it() {
    let channel = square(-200.0, -100.0, 2200.0, 100.0);
    let (Shape::Area(mut rings), Shape::Area(hole)) = (
        square(-25_000.0, -25_000.0, 27_000.0, 25_000.0),
        channel.clone(),
    ) else {
        unreachable!()
    };
    rings.extend(hole);
    let all = || square(-25_000.0, -25_000.0, 27_000.0, 25_000.0);
    let mut things = vec![
        thing("B", Class::Coverage, all()).values(|v| v.coverage_category = Value::Given(1)),
        thing("B", Class::DepthArea, Shape::Area(rings)).depth(1.0),
        thing("B", Class::DepthArea, channel).depth(20.0),
        thing("B", Class::DataQuality, all()).values(|v| v.zone_of_confidence = Value::Given(1)),
    ];
    for x in [500.0, 1500.0] {
        things.push(mark("1", x, 90.0));
        things.push(mark("2", x, -90.0));
    }
    let (places, noted) = outside_noted(&by_day(), &Chart(things));
    for x in [500.0, 1500.0] {
        assert!(north_at(&places, x).abs() < 90.0, "{places:?}");
    }
    assert!(!noted);
}

// Criterion 11: with water enough outside a pair, the route need not go between.
#[test]
fn a_route_need_not_pass_between_a_pair_with_water_outside_it() {
    let chart = with([mark("1", 1000.0, 800.0), mark("2", 1000.0, 600.0)]);
    let (places, _) = outside_noted(&by_day(), &chart);
    assert_eq!(places.len(), 2, "{places:?}");
}

// Criteria 16 and 17: with the traffic rules off no side is preferred and none is noted.
#[test]
fn with_the_traffic_rules_off_a_mark_has_no_side() {
    let chart = with([direction("90"), mark("1", 1000.0, -5.0)]);
    let mut problem = by_day();
    problem.day.traffic_rules = false;
    problem.night.traffic_rules = false;
    let (places, noted) = outside_noted(&problem, &chart);
    let north = north_at(&places, 1000.0);
    assert!(north > 25.0, "{north} {places:?}");
    assert!(!noted);
}

// Criterion 13: a junction mark, of a preferred channel (CATLAM 3 and 4), has a channel on each
// side of it, so neither is preferred or noted.
#[test]
fn a_junction_mark_has_no_side() {
    for category in ["3", "4"] {
        let chart = with([direction("90"), mark(category, 1000.0, -5.0)]);
        let (places, noted) = outside_noted(&by_day(), &chart);
        let north = north_at(&places, 1000.0);
        assert!(north > 25.0, "{category}: {north} {places:?}");
        assert!(!noted, "{category}");
    }
}
