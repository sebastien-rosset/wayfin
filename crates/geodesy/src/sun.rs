//! Where the sun is (SPEC-0197): the approximate solar coordinates of the Astronomical Almanac, as
//! the US Naval Observatory publishes them (<https://aa.usno.navy.mil/faq/sun_approx>), which states
//! about 1 arcminute within two centuries of 2000. No refraction.

#[cfg(test)]
mod tests;

use crate::{Angle, Position};

/// How often the height is looked at for its highest and lowest points, which are about twelve
/// hours apart.
const STEP: i64 = 3_600_000;

/// A time at which the sun passes a height.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crossing {
    /// When, in milliseconds since 1970-01-01 UTC, to a second.
    pub millis: i64,
    /// Whether the sun is going up.
    pub rising: bool,
}

/// The times from `from` to `to`, both included, at which the sun's centre passes `height` at a
/// place, in order (SPEC-0304). The work grows with the span: a caller bounds it.
#[must_use]
pub fn crossings(at: Position, from: i64, to: i64, height: Angle) -> Vec<Crossing> {
    let mut found = Vec::new();
    if to < from {
        return found;
    }
    let value = |millis| elevation(at, millis).radians() - height.radians();
    // The ends of the parts in which the height only rises or only falls are the ends of the span
    // and the highest and lowest points in it. The step before the first and after the last show
    // a turn next to an end.
    // A crossing is dated at the first millisecond past the height, so looking from the one
    // before `from` finds a crossing at `from` itself.
    let first = from.saturating_sub(1);
    let mut start = (first, value(first));
    let mut before = (
        first.saturating_sub(STEP),
        value(first.saturating_sub(STEP)),
    );
    let mut here = start;
    loop {
        let next_at = here.0.saturating_add(STEP);
        let next = (next_at, value(next_at));
        if (here.1 - before.1) * (next.1 - here.1) < 0.0 {
            let turn = turning(&value, before.0, next.0, here.1 > before.1);
            if turn > start.0 && turn < to {
                let end = (turn, value(turn));
                found.extend(crossing(&value, start, end));
                start = end;
            }
        }
        if here.0 >= to {
            break;
        }
        before = here;
        here = next;
    }
    found.extend(crossing(&value, start, (to, value(to))));
    found
}

/// The highest point (`highest`) or the lowest between two times with one between them.
fn turning(value: &impl Fn(i64) -> f64, mut low: i64, mut high: i64, highest: bool) -> i64 {
    while high - low > 1_000 {
        let third = (high - low) / 3;
        let (left, right) = (low + third, high - third);
        if (value(left) < value(right)) == highest {
            low = left;
        } else {
            high = right;
        }
    }
    low.midpoint(high)
}

/// The crossing of zero between two points between which the value only rises or only falls. A
/// value of zero counts as above, so a crossing at the joint of two parts is found once.
fn crossing(value: &impl Fn(i64) -> f64, start: (i64, f64), end: (i64, f64)) -> Option<Crossing> {
    let rising = end.1 >= 0.0;
    if (start.1 >= 0.0) == rising {
        return None;
    }
    let (mut low, mut high) = (start.0, end.0);
    while high - low > 1 {
        let middle = low.midpoint(high);
        if (value(middle) >= 0.0) == rising {
            high = middle;
        } else {
            low = middle;
        }
    }
    Some(Crossing {
        millis: high,
        rising,
    })
}

/// The height of the sun's centre above the horizon at a place, at a time in milliseconds since
/// 1970-01-01 UTC. UT1 and terrestrial time are taken as UTC.
#[must_use]
pub fn elevation(at: Position, millis: i64) -> Angle {
    // Days since noon of 2000-01-01.
    let days = millis as f64 / 86_400_000.0 - 10_957.5;
    let anomaly = (357.529 + 0.985_600_28 * days)
        .rem_euclid(360.0)
        .to_radians();
    let mean = (280.459 + 0.985_647_36 * days).rem_euclid(360.0);
    let longitude = (mean + 1.915 * anomaly.sin() + 0.020 * (2.0 * anomaly).sin()).to_radians();
    let obliquity = (23.439 - 0.000_000_36 * days).to_radians();
    let ascension = (obliquity.cos() * longitude.sin()).atan2(longitude.cos());
    let declination = (obliquity.sin() * longitude.sin()).asin();
    // Greenwich mean sidereal time, in degrees.
    let sidereal = (280.460_618_37 + 360.985_647_366_29 * days).rem_euclid(360.0);
    let hour = (sidereal + at.longitude_degrees()).to_radians() - ascension;
    let latitude = at.latitude_degrees().to_radians();
    let height =
        latitude.sin() * declination.sin() + latitude.cos() * declination.cos() * hour.cos();
    Angle::from_radians(height.clamp(-1.0, 1.0).asin())
}
