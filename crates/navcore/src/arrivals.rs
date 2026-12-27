//! When the boat is expected at each point ahead (SPEC-0173): distances over speeds. Pure.

use engine_api::{PointArrival, Pace, Route, RoutePoint};

/// The points of a route in the order followed, each with the leg that ends there.
pub fn in_order(route: &Route, reversed: bool) -> Vec<RoutePoint> {
    let _ = (route, reversed);
    Vec::new()
}

/// Whether a speed can be given for an estimate, in metres a second.
pub fn usable(speed: f64) -> bool {
    let _ = speed;
    false
}

/// The average of the speeds that are numbers.
pub fn average(speeds: impl IntoIterator<Item = f64>) -> Option<f64> {
    let _ = speeds.into_iter();
    None
}

/// The arrivals at `points`, in order. `first` is the distance to the first of them; `start` is the
/// instant the times count from, in milliseconds since 1970-01-01 UTC. Local times are left out.
pub fn estimate(
    points: &[RoutePoint],
    first: Option<f64>,
    pace: Pace,
    start: Option<i64>,
) -> Vec<PointArrival> {
    let _ = (points, first, pace, start);
    Vec::new()
}

#[cfg(test)]
mod tests;
