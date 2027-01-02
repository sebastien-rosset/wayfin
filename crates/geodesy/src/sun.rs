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
    let (ascension, declination, sidereal) = sun_at(millis);
    let hour = (sidereal + at.longitude_degrees()).to_radians() - ascension;
    let latitude = at.latitude_degrees().to_radians();
    let height =
        latitude.sin() * declination.sin() + latitude.cos() * declination.cos() * hour.cos();
    Angle::from_radians(height.clamp(-1.0, 1.0).asin())
}

/// The sun's right ascension and declination in radians, and Greenwich mean sidereal time in
/// degrees.
fn sun_at(millis: i64) -> (f64, f64, f64) {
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
    (ascension, declination, sidereal)
}

/// The azimuth step at which a boundary is sampled, in degrees.
const AZIMUTH: f64 = 1.0;
/// A step of longitude above which the azimuth step is halved, in degrees: near a pole.
const WIDEST: f64 = 5.0;
/// The most samples of a boundary: a whole turn at the finest step. It bounds the loop whatever
/// the arithmetic in it does.
const MOST: u32 = 360 * 64;

/// The part of the world where the sun is below a height, on the sphere that [`elevation`] uses
/// (SPEC-0316).
#[derive(Debug, Clone, Default)]
pub struct Dark {
    /// Closed rings, none across the 180° meridian.
    pub rings: Vec<Vec<Position>>,
    /// The boundary where the sun is going down.
    pub dusk: Vec<Vec<Position>>,
    /// The boundary where the sun is coming up.
    pub dawn: Vec<Vec<Position>>,
}

/// A point of a boundary: longitude, not wrapped, and latitude, in degrees.
type Point = (f64, f64);

fn wrapped(longitude: f64) -> f64 {
    (longitude + 180.0).rem_euclid(360.0) - 180.0
}

/// A position; the western side of the meridian is kept just east of it, since -180 reads back
/// as 180.
fn placed((longitude, latitude): Point) -> Option<Position> {
    let longitude = longitude.clamp(-179.999_999_9, 180.0);
    Position::from_degrees(latitude.clamp(-90.0, 90.0), longitude).ok()
}

fn line(points: &[Point]) -> Vec<Position> {
    points.iter().copied().filter_map(placed).collect()
}

/// The small circle of `radius` degrees about a centre, its longitudes running on without a jump.
fn circle(centre_latitude: f64, centre_longitude: f64, radius: f64) -> Vec<Point> {
    let (c, r) = (centre_latitude.to_radians(), radius.to_radians());
    let at = |azimuth: f64, near: f64| {
        let a = azimuth.to_radians();
        let sine = c.sin() * r.cos() + c.cos() * r.sin() * a.cos();
        let latitude = sine.clamp(-1.0, 1.0).asin();
        let east = (a.sin() * r.sin() * c.cos()).atan2(r.cos() - c.sin() * latitude.sin());
        let longitude = centre_longitude + east.to_degrees();
        (near + wrapped(longitude - near), latitude.to_degrees())
    };
    let mut points = vec![at(0.0, centre_longitude)];
    let mut azimuth = 0.0;
    let mut step = AZIMUTH;
    for _ in 0..MOST {
        if azimuth >= 360.0 {
            break;
        }
        let near = points
            .last()
            .map_or(centre_longitude, |point: &Point| point.0);
        let next = (azimuth + step).min(360.0);
        let point = at(next, near);
        if (point.0 - near).abs() > WIDEST && step > AZIMUTH / 64.0 {
            step /= 2.0;
            continue;
        }
        points.push(point);
        azimuth = next;
        step = AZIMUTH;
    }
    points
}

/// Where the segment between two points is at a longitude.
fn at_longitude(a: Point, b: Point, longitude: f64) -> Point {
    let share = if (b.0 - a.0).abs() < f64::EPSILON {
        0.0
    } else {
        (longitude - a.0) / (b.0 - a.0)
    };
    (longitude, a.1 + (b.1 - a.1) * share)
}

/// The part of a ring on one side of a meridian.
fn clipped(ring: &[Point], longitude: f64, keeps: impl Fn(f64) -> bool) -> Vec<Point> {
    let mut out = Vec::new();
    let mut last = ring.last().copied();
    for &point in ring {
        if let Some(from) = last
            && keeps(from.0) != keeps(point.0)
        {
            out.push(at_longitude(from, point, longitude));
        }
        if keeps(point.0) {
            out.push(point);
        }
        last = Some(point);
    }
    out
}

/// The rings of a cap: cut at the meridian, or taken on to the pole that it holds.
fn rings(circle: &[Point], centre_latitude: f64, radius: f64) -> Vec<Vec<Point>> {
    let pole = if 90.0 - centre_latitude < radius {
        Some(90.0)
    } else if 90.0 + centre_latitude < radius {
        Some(-90.0)
    } else {
        None
    };
    if let Some(pole) = pole {
        // One latitude for each longitude: in order of longitude, closed along the pole.
        let mut points: Vec<Point> = circle.iter().map(|p| (wrapped(p.0), p.1)).collect();
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
            return Vec::new();
        };
        let beyond = (first.0 + 360.0, first.1);
        let edge = at_longitude(last, beyond, 180.0).1;
        let mut ring = vec![(-180.0, edge)];
        ring.extend(points);
        ring.extend([
            (180.0, edge),
            (180.0, pole),
            // Along the pole in two halves: no edge is more than half way round.
            (0.0, pole),
            (-180.0, pole),
            (-180.0, edge),
        ]);
        return vec![ring];
    }
    [-360.0, 0.0, 360.0]
        .into_iter()
        .filter_map(|shift| {
            let moved: Vec<Point> = circle.iter().map(|p| (p.0 + shift, p.1)).collect();
            let east = clipped(&moved, -180.0, |x| x >= -180.0);
            let mut ring = clipped(&east, 180.0, |x| x <= 180.0);
            if ring.len() < 3 {
                return None;
            }
            ring.push(ring[0]);
            Some(ring)
        })
        .collect()
}

/// The world where the sun's centre is below `height` at a time.
#[must_use]
pub fn below(millis: i64, height: Angle) -> Dark {
    let (ascension, declination, sidereal) = sun_at(millis);
    // Where the sun is overhead.
    let longitude = wrapped(ascension.to_degrees() - sidereal);
    let latitude = declination.to_degrees();
    let radius = 90.0 + height.radians().to_degrees();
    // The cap lies about the point opposite.
    let circle = circle(-latitude, wrapped(longitude + 180.0), radius);
    let mut dark = Dark {
        rings: rings(&circle, -latitude, radius)
            .iter()
            .map(|ring| line(ring))
            .collect(),
        ..Dark::default()
    };
    // The sun is going down where it is west of the meridian.
    let evening = |x: f64| wrapped(x - longitude) > 0.0;
    let mut run: Vec<Point> = Vec::new();
    let mut side = None;
    let mut end = |run: &mut Vec<Point>, side: Option<bool>| {
        if run.len() > 1 {
            let lines = if side == Some(true) {
                &mut dark.dusk
            } else {
                &mut dark.dawn
            };
            lines.push(line(run));
        }
        run.clear();
    };
    let mut last: Option<Point> = None;
    for &(x, y) in &circle {
        let point = (wrapped(x), y);
        let now = evening(point.0);
        if let Some(from) = last
            && (point.0 - from.0).abs() > 180.0
        {
            // Across the meridian: the line ends at one side of it and goes on from the other.
            let toward = if from.0 > 0.0 { 360.0 } else { -360.0 };
            let edge = if from.0 > 0.0 { 180.0 } else { -180.0 };
            let cut = at_longitude(from, (point.0 + toward, point.1), edge);
            run.push(cut);
            end(&mut run, side);
            run.push((-edge, cut.1));
        }
        if side.is_some_and(|side| side != now) {
            run.push(point);
            end(&mut run, side);
        }
        run.push(point);
        side = Some(now);
        last = Some(point);
    }
    end(&mut run, side);
    dark
}
