//! SPEC-0205, criteria 7 and 10: fairways.

use super::*;

// Criterion 7: with water enough outside it, nothing draws a route into a fairway or holds it
// there.
#[test]
fn a_fairway_with_water_to_spare_beside_it_does_not_draw_the_route() {
    let beside = thing("B", Class::Fairway, square(-200.0, 150.0, 2200.0, 350.0));
    let (places, _) = route(&by_day(), &with([beside]));
    assert_eq!(places.len(), 2, "{places:?}");
    // The start is in the fairway and the straight way to the goal leaves it at once.
    let around = thing("B", Class::Fairway, square(-200.0, -100.0, 200.0, 900.0));
    let (places, _) = route(&by_day(), &with([around]));
    assert_eq!(places.len(), 2, "{places:?}");
}

/// A fairway running east and west, `half` metres each side of the line from start to goal.
fn across(half: f64) -> Chart {
    let shape = square(-600.0, -half, 2600.0, half);
    with([thing("B", Class::Fairway, shape)])
}

/// How far north the route is half way, in metres.
fn north_half_way(places: &[Position]) -> f64 {
    let plane = Plane::at(origin());
    places
        .windows(2)
        .find_map(|pair| {
            let [from, to] = [pair[0], pair[1]].map(|at| plane.xy(Point::new(at)));
            let [west, east] = if from.x < to.x {
                [from, to]
            } else {
                [to, from]
            };
            (west.x <= 1000.0 && east.x >= 1000.0 && east.x > west.x)
                .then_some(west.y + (east.y - west.y) * (1000.0 - west.x) / (east.x - west.x))
        })
        .expect("the route goes past")
}

// Criterion 8: along a fairway the route keeps to the starboard side of its middle, going each
// way.
#[test]
fn a_route_along_a_fairway_keeps_to_its_starboard_side() {
    let (places, _) = route(&by_day(), &across(200.0));
    let north = north_half_way(&places);
    assert!((-200.0..=-2.0).contains(&north), "{north} {places:?}");
    let mut back = by_day();
    (back.start, back.goal) = (back.goal, back.start);
    let (places, _) = route(&back, &across(200.0));
    let north = north_half_way(&places);
    assert!((2.0..200.0).contains(&north), "{north} {places:?}");
}

// Criterion 8: one too narrow for the margins on both sides of its middle has no side.
// Criteria 16 and 17: nor has any with the traffic rules off.
#[test]
fn a_narrow_fairway_and_the_rules_off_leave_the_route_straight() {
    let (places, _) = route(&by_day(), &across(30.0));
    assert_eq!(places.len(), 2, "{places:?}");
    let mut off = by_day();
    off.day.traffic_rules = false;
    off.night.traffic_rules = false;
    let (places, _) = route(&off, &across(200.0));
    assert_eq!(places.len(), 2, "{places:?}");
}
