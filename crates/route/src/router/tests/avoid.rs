//! SPEC-0205, criteria 4 and 9: keeping clear of ship channels and traffic schemes.

use super::*;

/// How far the route is from the line from start to goal where it is half way, in metres.
fn off_half_way(places: &[Position]) -> f64 {
    let plane = Plane::at(origin());
    places
        .windows(2)
        .find_map(|pair| {
            let [from, to] = [pair[0], pair[1]].map(|at| plane.xy(Point::new(at)));
            (from.x <= 1000.0 && to.x >= 1000.0 && to.x > from.x)
                .then(|| (from.y + (to.y - from.y) * (1000.0 - from.x) / (to.x - from.x)).abs())
        })
        .expect("the route goes past")
}

fn channel() -> Chart {
    let shape = square(200.0, -60.0, 1800.0, 60.0);
    with([thing("B", Class::Fairway, shape)])
}

fn scheme() -> Chart {
    let shape = square(400.0, -60.0, 1600.0, 60.0);
    with([thing("B", Class::TrafficLane, shape).attribute(117, "90")])
}

fn avoiding_channels(problem: &mut Problem) {
    problem.day.avoid_ship_channels = true;
    problem.night.avoid_ship_channels = true;
}

fn avoiding_schemes(problem: &mut Problem) {
    problem.day.scheme_distance = Some(200.0);
    problem.night.scheme_distance = Some(200.0);
}

// Criterion 9: a profile that avoids ship channels leaves one that has water outside it.
#[test]
fn a_profile_that_avoids_ship_channels_leaves_one() {
    let (places, _) = route(&by_day(), &channel());
    assert!(off_half_way(&places) < 60.0, "{places:?}");
    let mut avoiding = by_day();
    avoiding_channels(&mut avoiding);
    let (places, _) = route(&avoiding, &channel());
    assert!(off_half_way(&places) > 60.0, "{places:?}");
}

// Criterion 4: a profile that avoids schemes keeps its distance from one there is a way round.
#[test]
fn a_profile_that_avoids_schemes_keeps_its_distance() {
    let (places, _) = route(&by_day(), &scheme());
    assert!(off_half_way(&places) < 60.0, "{places:?}");
    let mut avoiding = by_day();
    avoiding_schemes(&mut avoiding);
    let (places, _) = route(&avoiding, &scheme());
    let off = off_half_way(&places);
    assert!((260.0..420.0).contains(&off), "{off} {places:?}");
}

// Criteria 16 and 17: with the traffic rules off neither is heeded.
#[test]
fn with_the_traffic_rules_off_nothing_is_avoided() {
    let mut off = by_day();
    avoiding_channels(&mut off);
    avoiding_schemes(&mut off);
    off.day.traffic_rules = false;
    off.night.traffic_rules = false;
    for chart in [channel(), scheme()] {
        let (places, _) = route(&off, &chart);
        assert_eq!(places.len(), 2, "{places:?}");
    }
}
