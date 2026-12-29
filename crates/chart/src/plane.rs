//! Distances near a place, on a flat plane in metres east and north of it.
//!
//! The plane uses the radii of curvature of WGS84 at its origin. Over the few miles that a query or
//! a piece of a leg spans it is exact to far less than the accuracy of any chart.

use geodesy::Position;

use crate::pieces::{Point, covers};

#[cfg(test)]
mod tests;

/// The radius of WGS84 and the square of its eccentricity.
const RADIUS: f64 = 6_378_137.0;
const ECCENTRICITY_SQUARED: f64 = 0.006_694_379_990_14;

/// Units of a stored position in a degree.
const UNITS: f64 = 1e7;

/// A place on the plane: metres east and north of the origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Xy {
    /// Metres east.
    pub x: f64,
    /// Metres north.
    pub y: f64,
}

/// Metres east and north of a place, near it.
#[derive(Debug, Clone, Copy)]
pub struct Plane {
    longitude: f64,
    latitude: f64,
    east: f64,
    north: f64,
}

/// The same angle from -180 to 180 degrees.
pub(crate) fn turned(degrees: f64) -> f64 {
    degrees - 360.0 * (degrees / 360.0).round()
}

impl Plane {
    /// The plane whose origin is the position.
    #[must_use]
    pub fn at(position: Position) -> Self {
        let (sin, cos) = position.latitude_radians().sin_cos();
        let under = 1.0 - ECCENTRICITY_SQUARED * sin * sin;
        let degree = std::f64::consts::PI / 180.0;
        Self {
            longitude: position.longitude_degrees(),
            latitude: position.latitude_degrees(),
            east: RADIUS / under.sqrt() * cos * degree,
            north: RADIUS * (1.0 - ECCENTRICITY_SQUARED) / (under * under.sqrt()) * degree,
        }
    }

    /// Where a stored position is, taking the shorter way round in longitude.
    #[must_use]
    pub fn xy(&self, at: Point) -> Xy {
        let (longitude, latitude) = at.degrees();
        Xy {
            x: turned(longitude - self.longitude) * self.east,
            y: (latitude - self.latitude) * self.north,
        }
    }

    /// The edge from `a` to `b`, which takes the shorter way round.
    #[must_use]
    pub fn edge(&self, a: Point, b: Point) -> (Xy, Xy) {
        let from = self.xy(a);
        let (a_longitude, _) = a.degrees();
        let (b_longitude, b_latitude) = b.degrees();
        let to = Xy {
            x: from.x + turned(b_longitude - a_longitude) * self.east,
            y: (b_latitude - self.latitude) * self.north,
        };
        (from, to)
    }

    /// The stored position nearest a place of the plane.
    #[must_use]
    pub fn point(&self, at: Xy) -> Point {
        let longitude = turned(self.longitude + at.x / self.east);
        let latitude = self.latitude + at.y / self.north;
        Point {
            longitude: (longitude * UNITS).round() as i32,
            latitude: (latitude * UNITS).round() as i32,
        }
    }

    /// Whether the rings hold the place. The meridian of 180° is one place, written two ways.
    #[must_use]
    pub fn holds(&self, rings: &[Vec<Point>], at: Xy) -> bool {
        let point = self.point(at);
        let other = (point.longitude.abs() >= 1_800_000_000).then(|| Point {
            longitude: -point.longitude,
            ..point
        });
        std::iter::once(point)
            .chain(other)
            .any(|point| covers(rings, point))
    }
}

/// How far along the edge from `a` to `b`, from 0 to 1, the nearest place to `p` is.
#[must_use]
pub fn along(p: Xy, a: Xy, b: Xy) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    if length > 0.0 {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / length).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// The place a part `t` of the way from `a` to `b`.
#[must_use]
pub fn between(a: Xy, b: Xy, t: f64) -> Xy {
    Xy {
        x: a.x + t * (b.x - a.x),
        y: a.y + t * (b.y - a.y),
    }
}

/// The distance from `p` to the edge from `a` to `b`.
#[must_use]
pub fn point_to_edge(p: Xy, a: Xy, b: Xy) -> f64 {
    let nearest = between(a, b, along(p, a, b));
    (nearest.x - p.x).hypot(nearest.y - p.y)
}

/// Where the edges from `a` to `b` and from `c` to `d` cross, as the part of the first, if they
/// cross at one place.
#[must_use]
pub fn crossing(a: Xy, b: Xy, c: Xy, d: Xy) -> Option<f64> {
    let (rx, ry) = (b.x - a.x, b.y - a.y);
    let (sx, sy) = (d.x - c.x, d.y - c.y);
    let below = rx * sy - ry * sx;
    // Parallel, to within what rounding leaves of two pieces of one line: a quotient of two
    // such remainders would place a crossing anywhere. Squares are compared, because this is
    // asked of every two boundaries that are near each other.
    if below * below <= 1e-24 * (rx * rx + ry * ry) * (sx * sx + sy * sy) {
        return None;
    }
    let t = ((c.x - a.x) * sy - (c.y - a.y) * sx) / below;
    let u = ((c.x - a.x) * ry - (c.y - a.y) * rx) / below;
    ((0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
}

/// The distance between the edges from `a` to `b` and from `c` to `d`.
#[must_use]
pub fn edge_to_edge(a: Xy, b: Xy, c: Xy, d: Xy) -> f64 {
    if crossing(a, b, c, d).is_some() {
        return 0.0;
    }
    point_to_edge(a, c, d)
        .min(point_to_edge(b, c, d))
        .min(point_to_edge(c, a, b))
        .min(point_to_edge(d, a, b))
}
