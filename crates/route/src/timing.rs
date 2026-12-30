//! When each leg of a route is sailed, and whether in the dark (SPEC-0197). Pure.

#[cfg(test)]
mod tests;

use engine_api::{
    CheckPoint, CheckedLeg, MAX_CHECK_METRES, MAX_CHECK_POINTS, NightBegins, RouteTiming,
};
use geodesy::{Position, sun};

use crate::check::{leg, on};

/// The slowest speed of a timed check, in metres per second (SPEC-0173).
const SLOWEST: f64 = 0.25;

/// The fastest.
const FASTEST: f64 = 50.0;

/// The first instant after those of a timed check: 2100-01-01, in milliseconds since 1970.
const END: i64 = 4_102_444_800_000;

/// How often along a leg the sun is looked for, in seconds. It moves little more than a degree.
const STEP: f64 = 300.0;

/// Each leg of the line: its times, and whether there is a moment of darkness on it. With no
/// timing there are no times, and every leg may be sailed in the dark.
///
/// `None` when the speed or a time is not allowed, or the line is not one that is checked.
#[must_use]
pub fn legs(
    points: &[CheckPoint],
    timing: &RouteTiming,
    night_begins: NightBegins,
) -> Option<Vec<CheckedLeg>> {
    if !(2..=MAX_CHECK_POINTS).contains(&points.len()) {
        return None;
    }
    let lines: Vec<_> = points
        .iter()
        .zip(points.iter().skip(1))
        .map(|(from, to)| {
            let (length, course) = leg(from.position, to.position, to.method);
            (from.position, course, to.method, length)
        })
        .collect();
    let total: f64 = lines.iter().map(|(.., length)| length).sum();
    if total.is_nan() || total > MAX_CHECK_METRES {
        return None;
    }
    let (at, speed, arriving) = match *timing {
        RouteTiming::Any => {
            let unknown = CheckedLeg {
                departs: None,
                arrives: None,
                night: true,
                set: None,
            };
            let named = points.iter().skip(1).map(|point| CheckedLeg {
                set: point.set,
                ..unknown
            });
            return Some(named.collect());
        }
        RouteTiming::Departing { at, speed } => (at, speed, false),
        RouteTiming::Arriving { at, speed } => (at, speed, true),
    };
    if !(SLOWEST..=FASTEST).contains(&speed) || !(0..END).contains(&at) {
        return None;
    }
    // Milliseconds to sail so many metres; far below what an i64 holds.
    let time = |metres: f64| (metres / speed * 1000.0).round() as i64;
    let start = if arriving { at - time(total) } else { at };
    if start < 0 || start + time(total) >= END {
        return None;
    }
    let mut sailed = 0.0;
    let named = points.iter().skip(1).map(|point| point.set);
    let found = lines
        .into_iter()
        .zip(named)
        .map(|((from, course, method, length), set)| {
            let departs = start + time(sailed);
            let samples = (length / speed / STEP).ceil().max(1.0) as u32;
            let night = (0..=samples).any(|sample| {
                let along = length * f64::from(sample) / f64::from(samples);
                let place: Position = on(from, course, method, along).unwrap_or(from);
                sun::elevation(place, departs + time(along)).degrees()
                    < night_begins.sun_elevation_degrees()
            });
            sailed += length;
            CheckedLeg {
                departs: Some(departs),
                arrives: Some(start + time(sailed)),
                night,
                set,
            }
        });
    Some(found.collect())
}
