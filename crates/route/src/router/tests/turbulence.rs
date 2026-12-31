//! SPEC-0230, criteria 4, 5 and 8: turbulence on the way.

use super::*;

/// Breakers at each of the places, from 1 km east of the origin.
fn breakers(places: impl IntoIterator<Item = (f64, f64)>) -> Vec<Thing> {
    places
        .into_iter()
        .map(|(x, y)| thing("B", Class::WaterTurbulence, point(x, y)).attribute(69, "1"))
        .collect()
}

fn allowing(turbulence_detour: f64) -> Problem {
    let mut problem = by_day();
    problem.day.turbulence_detour = turbulence_detour;
    problem.night.turbulence_detour = turbulence_detour;
    problem
}

#[test]
fn a_way_through_overlapping_turbulence_stays_open() {
    // A wall of breakers right across the water, 3 km each way.
    let wall = breakers((-30..=30).map(|step| (1000.0, 100.0 * f64::from(step))));
    let (places, length) = route(&allowing(1.0), &with(wall));
    assert!(places.len() >= 2 && length < 3000.0, "{places:?}");
}

#[test]
fn a_way_round_is_taken_only_where_the_profile_allows_its_length() {
    // Breakers on the line: the way round them is a little longer than 2 km.
    let chart = with(breakers([(1000.0, 0.0)]));
    let (_, keen) = route(&allowing(1.0), &chart);
    let (_, straight) = route(&allowing(0.0), &chart);
    assert!((straight - 2000.0).abs() < 1.0, "{straight}");
    assert!(keen > 2050.0 && keen < 2600.0, "{keen}");
    let (_, unwilling) = route(&allowing(0.05), &chart);
    assert!(unwilling < 2010.0, "{unwilling}");
}
