//! When the boat is expected at each point ahead (SPEC-0173): distances over speeds. Pure.

use std::ops::RangeInclusive;
use std::time::Duration;

use engine_api::{Leg, Monotonic, Pace, PointArrival, Route, RoutePoint};

use crate::active_course::{range, stops};

/// The speeds an estimate is made with, in metres a second: below, a still receiver reports as much;
/// above is no boat this serves.
const SPEEDS: RangeInclusive<f64> = 0.25..=50.0;

/// How far back the average speed over ground goes.
const AVERAGED: Duration = Duration::from_secs(600);

/// The instants a calendar has, in milliseconds since 1970 UTC.
const CALENDAR: RangeInclusive<i64> = -377_705_023_201_000..=253_402_207_200_000;

/// The points of a route in the order followed, each with the leg that ends there.
pub fn in_order(route: &Route, reversed: bool) -> Vec<RoutePoint> {
    stops(route, reversed)
        .into_iter()
        .map(|stop| RoutePoint {
            extras: Default::default(),
            position: stop.point.position,
            name: stop.point.name,
            waypoint: None,
            leg: Leg {
                method: stop.method,
                arrival_radius: stop.radius,
                cross_track_limit: stop.cross_track_limit,
            },
            margins: None,
        })
        .collect()
}

/// Whether a speed can be given for an estimate, in metres a second.
pub fn usable(speed: f64) -> bool {
    SPEEDS.contains(&speed)
}

/// The average of the speeds of the 10 minutes up to `now` that are numbers.
pub fn average(speeds: impl IntoIterator<Item = (Monotonic, f64)>, now: Monotonic) -> Option<f64> {
    let (sum, count) = speeds
        .into_iter()
        .filter(|(at, speed)| now.since(*at) <= AVERAGED && speed.is_finite())
        .map(|(_, speed)| speed)
        .fold((0.0, 0.0), |(sum, count), speed| (sum + speed, count + 1.0));
    (count > 0.0).then_some(sum / count)
}

/// The arrivals at `points`, in order. `first` is the distance to the first of them; `start` is the
/// instant the times count from, in milliseconds since 1970-01-01 UTC. Local times are left out.
pub fn estimate(
    points: &[RoutePoint],
    first: Option<f64>,
    pace: Pace,
    start: Option<i64>,
) -> Vec<PointArrival> {
    let (to_first, after) = match pace {
        Pace::Given(speed) => (Some(speed), Some(speed)),
        Pace::UnderWay { closing, average } => (closing, average),
    };
    let to_first = to_first.filter(|speed| usable(*speed));
    let after = after.filter(|speed| usable(*speed));
    let mut distance = first;
    let mut seconds = first.zip(to_first).map(|(metres, speed)| metres / speed);
    let mut before = None;
    points
        .iter()
        .map(|point| {
            if let Some(from) = before.replace(point.position) {
                let leg = range(from, point.position, point.leg.method).0;
                distance = distance.map(|so_far| so_far + leg);
                seconds = seconds
                    .zip(after)
                    .map(|(so_far, speed)| so_far + leg / speed);
            }
            PointArrival {
                position: point.position,
                name: point.name.clone(),
                distance,
                seconds,
                at: start
                    .zip(seconds)
                    .and_then(|(start, seconds)| later(start, seconds)),
                local: None,
            }
        })
        .collect()
}

/// `seconds` after `start`, when a calendar has both.
fn later(start: i64, seconds: f64) -> Option<i64> {
    // A float too large for an integer saturates, and the sum then leaves the calendar.
    #[allow(clippy::cast_possible_truncation)]
    let millis = (seconds * 1000.0).round() as i64;
    Some(start)
        .filter(|start| CALENDAR.contains(start))?
        .checked_add(millis)
        .filter(|at| CALENDAR.contains(at))
}

#[cfg(test)]
mod tests;
