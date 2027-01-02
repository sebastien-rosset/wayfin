//! SPEC-0173, criteria 1, 2, 5 to 7 and 10.

#![allow(clippy::expect_used, clippy::indexing_slicing, clippy::float_cmp)]

use engine_api::{Leg, LegMethod, Monotonic, Pace, Route, RoutePoint, Whereabouts};
use geodesy::{Position, geodesic, rhumb_line};
use proptest::prelude::*;

use super::{average, estimate, in_order, places, usable};

fn at(latitude: f64, longitude: f64) -> Position {
    Position::from_degrees(latitude, longitude).expect("a position")
}

fn point(name: &str, position: Position, method: LegMethod) -> RoutePoint {
    RoutePoint {
        extras: Default::default(),
        position,
        name: name.to_owned(),
        waypoint: None,
        leg: Leg {
            method,
            ..Leg::default()
        },
        margins: None,
    }
}

/// Three points: a long great circle leg after the first, a rhumb line one after the second.
fn points() -> Vec<RoutePoint> {
    vec![
        point("a", at(45.0, -40.0), LegMethod::Rhumb),
        point("b", at(50.0, -10.0), LegMethod::GreatCircle),
        point("c", at(50.0, -5.0), LegMethod::Rhumb),
    ]
}

fn great_circle() -> f64 {
    geodesic::inverse(at(45.0, -40.0), at(50.0, -10.0))
        .distance
        .metres()
}

fn rhumb() -> f64 {
    rhumb_line::inverse(at(50.0, -10.0), at(50.0, -5.0))
        .distance
        .metres()
}

const START: i64 = 1_800_000_000_000;

#[test]
fn each_point_has_the_summed_legs_on_their_own_paths_and_the_time_at_the_speed() {
    let found = estimate(&points(), Some(0.0), Pace::Given(5.0), Some(START));
    let distances = [0.0, great_circle(), great_circle() + rhumb()];
    assert_eq!(found.len(), 3);
    for (arrival, (distance, name)) in found.iter().zip(distances.iter().zip(["a", "b", "c"])) {
        assert_eq!(arrival.name, name);
        assert!((arrival.distance.expect("distance") - distance).abs() < 1e-6);
        let seconds = arrival.seconds.expect("seconds");
        assert!((seconds - distance / 5.0).abs() < 1e-6);
        let millis = (seconds * 1000.0).round() as i64;
        assert_eq!(arrival.at, Some(START + millis));
        assert_eq!(arrival.local, None);
    }
}

#[test]
fn reversed_takes_points_and_legs_last_to_first() {
    let route = Route {
        profile: None,
        extras: Default::default(),
        name: "passage".to_owned(),
        note: String::new(),
        points: points(),
    };
    let forward = in_order(&route, false);
    assert_eq!(forward, route.points);
    let back = in_order(&route, true);
    let names: Vec<&str> = back.iter().map(|point| point.name.as_str()).collect();
    assert_eq!(names, ["c", "b", "a"]);
    assert_eq!(back[1].leg.method, LegMethod::Rhumb);
    assert_eq!(back[2].leg.method, LegMethod::GreatCircle);
}

#[test]
fn without_a_start_there_are_times_to_each_point_and_no_arrival() {
    let found = estimate(&points(), Some(100.0), Pace::Given(5.0), None);
    assert!(found.iter().all(|a| a.seconds.is_some() && a.at.is_none()));
}

#[test]
fn under_way_the_first_is_at_the_closing_speed_and_later_legs_at_the_average() {
    let pace = Pace::UnderWay {
        closing: Some(2.0),
        average: Some(4.0),
    };
    let found = estimate(&points(), Some(1000.0), pace, Some(START));
    let seconds: Vec<f64> = found.iter().map(|a| a.seconds.expect("seconds")).collect();
    assert!((seconds[0] - 500.0).abs() < 1e-9);
    assert!((seconds[1] - (500.0 + great_circle() / 4.0)).abs() < 1e-6);
    assert!((seconds[2] - (500.0 + (great_circle() + rhumb()) / 4.0)).abs() < 1e-6);
}

#[test]
fn not_closing_at_a_quarter_metre_a_second_there_is_no_estimate_at_all() {
    for closing in [None, Some(0.249), Some(0.0), Some(-3.0), Some(f64::NAN)] {
        let pace = Pace::UnderWay {
            closing,
            average: Some(4.0),
        };
        let found = estimate(&points(), Some(1000.0), pace, Some(START));
        assert_eq!(found.len(), 3);
        assert!(found.iter().all(|a| a.seconds.is_none() && a.at.is_none()));
        assert!(found.iter().all(|a| a.distance.is_some()));
    }
}

#[test]
fn without_an_average_of_a_quarter_metre_a_second_only_the_first_has_an_estimate() {
    for average in [None, Some(0.249)] {
        let pace = Pace::UnderWay {
            closing: Some(0.25),
            average,
        };
        let found = estimate(&points(), Some(1000.0), pace, Some(START));
        assert_eq!(found[0].seconds, Some(4000.0));
        assert!(found[1..].iter().all(|a| a.seconds.is_none()));
    }
}

#[test]
fn with_no_distance_to_the_first_there_is_neither_distance_nor_estimate() {
    let found = estimate(&points(), None, Pace::Given(5.0), Some(START));
    assert_eq!(found.len(), 3);
    assert!(
        found
            .iter()
            .all(|a| a.distance.is_none() && a.seconds.is_none())
    );
}

#[test]
fn an_arrival_past_the_calendar_is_absent_and_the_time_stays() {
    for start in [i64::MAX, i64::MIN, 253_402_207_199_000] {
        let found = estimate(&points(), Some(1000.0), Pace::Given(0.25), Some(start));
        assert!(found.iter().all(|a| a.seconds.is_some() && a.at.is_none()));
    }
}

#[test]
fn a_speed_is_usable_from_a_quarter_to_fifty_metres_a_second() {
    for speed in [0.25, 3.0, 50.0] {
        assert!(usable(speed), "{speed}");
    }
    for speed in [0.0, 0.249, 50.001, -5.0, f64::NAN, f64::INFINITY] {
        assert!(!usable(speed), "{speed}");
    }
}

#[test]
fn the_average_is_of_the_numbers_of_the_last_ten_minutes() {
    let second = Monotonic::from_secs;
    let now = second(1000);
    let speeds = [
        (second(399), 100.0),
        (second(400), 2.0),
        (second(999), 4.0),
        (second(1000), f64::NAN),
    ];
    assert_eq!(average(speeds, now), Some(3.0));
    assert_eq!(average([(second(999), f64::NAN)], now), None);
    assert_eq!(average([], now), None);
}

proptest! {
    #[test]
    fn no_route_and_no_speed_panics_and_estimates_never_go_back(
        places in prop::collection::vec((-90.0..=90.0_f64, -180.0..=180.0_f64), 0..8),
        first in prop::option::of(0.0..1e7_f64),
        speed in any::<f64>(),
        start in prop::option::of(any::<i64>()),
    ) {
        let points: Vec<RoutePoint> = places
            .into_iter()
            .map(|(lat, lon)| point("p", at(lat, lon), LegMethod::Rhumb))
            .collect();
        let found = estimate(&points, first, Pace::Given(speed), start);
        prop_assert_eq!(found.len(), points.len());
        let times: Vec<f64> = found.iter().filter_map(|a| a.seconds).collect();
        prop_assert!(times.windows(2).all(|pair| pair[0] <= pair[1]));
        prop_assert!(usable(speed) || times.is_empty());
    }
}

fn on_route(times: &[i64]) -> Vec<Whereabouts> {
    let route = points();
    let arrivals = estimate(&route, Some(0.0), Pace::Given(5.0), Some(START));
    let from = route[0].position;
    places(&route, from, &arrivals, Some(START), times)
        .into_iter()
        .map(|place| place.whereabouts)
        .collect()
}

// SPEC-0349, criteria 1 and 2.
#[test]
fn a_time_on_a_leg_is_that_far_along_its_path() {
    let millis = |metres: f64| START + (metres / 5.0 * 1000.0).round() as i64;
    let (first, second) = (great_circle(), rhumb());
    let found = on_route(&[
        START - 1,
        START,
        millis(first / 2.0),
        millis(first),
        millis(first + second / 2.0),
        millis(first + second) + 1000,
    ]);
    assert_eq!(found[0], Whereabouts::BeforeDeparture);
    assert_eq!(found[5], Whereabouts::AfterArrival);
    let there = |at: &Whereabouts| match at {
        Whereabouts::At {
            position,
            ahead,
            distance,
        } => (*position, *ahead, *distance),
        other => unreachable!("{other:?}"),
    };
    let near = |a: Position, b: Position| geodesic::inverse(a, b).distance.metres() < 1.0;
    assert!(near(there(&found[1]).0, at(45.0, -40.0)));
    // Half way along the great circle, which is far north of the rhumb line.
    let course = geodesic::inverse(at(45.0, -40.0), at(50.0, -10.0)).initial_azimuth;
    let half = geodesic::direct(
        at(45.0, -40.0),
        course,
        geodesy::Distance::from_metres(first / 2.0),
    )
    .expect("a position")
    .end;
    let (position, ahead, distance) = there(&found[2]);
    assert!(near(position, half) && ahead == 1, "{ahead}");
    assert!((distance - first / 2.0).abs() < 1.0);
    assert!(near(there(&found[3]).0, at(50.0, -10.0)));
    let (position, ahead, _) = there(&found[4]);
    assert!((position.latitude_degrees() - 50.0).abs() < 1e-6 && ahead == 2);
}

// SPEC-0349, criterion 4.
#[test]
fn past_the_estimate_nothing_is_known() {
    let route = points();
    let pace = Pace::UnderWay {
        closing: Some(5.0),
        average: None,
    };
    let arrivals = estimate(&route, Some(1000.0), pace, Some(START));
    let from = at(44.99, -40.0);
    let found = places(
        &route,
        from,
        &arrivals,
        Some(START),
        &[START, START + 900_000],
    );
    assert!(matches!(
        found[0].whereabouts,
        Whereabouts::At { ahead: 0, .. }
    ));
    assert_eq!(found[1].whereabouts, Whereabouts::Unknown);
    let undated = places(&route, from, &arrivals, None, &[START]);
    assert_eq!(undated[0].whereabouts, Whereabouts::Unknown);
}
