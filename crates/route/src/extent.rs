//! Which part of the world the lines of the library are in (SPEC-0163). Pure: `database` stores
//! the boxes and searches them.
//!
//! A test of boxes may find a thing that turns out to be just outside an area. It never misses one
//! that is inside.

use engine_api::{Area, Invalid, LegMethod};
use geodesy::{Position, geodesic};

/// The most points of one chunk of a line.
pub const CHUNK: usize = 64;

/// Flattening of WGS84.
const F: f64 = 1.0 / 298.257_223_563;

/// A box in degrees, `south` not above `north` and `west` not above `east`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extent {
    /// Its southern edge.
    pub south: f64,
    /// Its northern edge.
    pub north: f64,
    /// Its western edge, at least -180.
    pub west: f64,
    /// Its eastern edge, at most 180.
    pub east: f64,
}

impl Extent {
    /// Whether the two have a place in common; the edges count.
    pub fn meets(&self, other: &Self) -> bool {
        self.south <= other.north
            && other.south <= self.north
            && self.west <= other.east
            && other.west <= self.east
    }
}

/// Whether the area is one.
///
/// # Errors
///
/// A value is not a number or out of range, or south is above north.
pub fn check_area(area: &Area) -> Result<(), Invalid> {
    let latitude = -90.0..=90.0;
    let longitude = -180.0..=180.0;
    (latitude.contains(&area.south)
        && latitude.contains(&area.north)
        && longitude.contains(&area.west)
        && longitude.contains(&area.east)
        && area.south <= area.north)
        .then_some(())
        .ok_or(Invalid("area"))
}

/// Whether the tolerance is one.
///
/// # Errors
///
/// It is negative or not a number.
pub fn check_tolerance(metres: f64) -> Result<(), Invalid> {
    (metres >= 0.0).then_some(()).ok_or(Invalid("tolerance"))
}

/// The boxes to search for what is in the area: two where it crosses the 180° meridian, and one
/// more on the other side of that meridian where it only touches it, as both are one place.
pub fn spans(area: &Area) -> Vec<Extent> {
    let span = |west, east| Extent {
        south: area.south,
        north: area.north,
        west,
        east,
    };
    let mut spans = if area.west <= area.east {
        vec![span(area.west, area.east)]
    } else {
        vec![span(area.west, 180.0), span(-180.0, area.east)]
    };
    let (west, east) = (
        spans.iter().any(|s| s.west <= -180.0),
        spans.iter().any(|s| s.east >= 180.0),
    );
    if west && !east {
        spans.push(span(180.0, 180.0));
    }
    if east && !west {
        spans.push(span(-180.0, -180.0));
    }
    spans
}

/// The chunks of a line of `points` points, each as its first and last index. A chunk starts with
/// the last point of the one before, so that every leg is wholly in one.
pub fn chunks(points: usize) -> impl Iterator<Item = (usize, usize)> {
    let count = match points {
        0 => 0,
        _ => (points - 1).div_ceil(CHUNK - 1).max(1),
    };
    (0..count).map(move |i| {
        let first = i * (CHUNK - 1);
        (first, (first + CHUNK - 1).min(points - 1))
    })
}

/// The highest latitude, in degrees, of a great circle leg that leaves `from` at `azimuth`
/// radians: that of its vertex, by Clairaut's relation on the reduced latitude.
fn vertex(from: Position, azimuth: f64) -> f64 {
    let reduced = ((1.0 - F) * from.latitude_radians().tan()).atan();
    let cosine = (reduced.cos() * azimuth.sin()).abs().min(1.0);
    (cosine.acos().tan() / (1.0 - F)).atan().to_degrees()
}

/// The southern and northern edge of one leg.
fn latitudes(from: Position, to: Position, method: Option<LegMethod>) -> (f64, f64) {
    let (a, b) = (from.latitude_degrees(), to.latitude_degrees());
    let (mut south, mut north) = (a.min(b), a.max(b));
    if method == Some(LegMethod::GreatCircle) {
        let inverse = geodesic::inverse(from, to);
        let leaving = inverse.initial_azimuth.radians();
        let (start, end) = (leaving.cos(), inverse.final_azimuth.radians().cos());
        // It turns back between its ends only if it goes away from the equator and comes back.
        if start > 0.0 && end < 0.0 {
            north = north.max(vertex(from, leaving));
        }
        if start < 0.0 && end > 0.0 {
            south = south.min(-vertex(from, leaving));
        }
    }
    (south, north)
}

/// The boxes of one chunk: the points, joined by straight legs or, for a route, by `legs`, where
/// `legs[i]` goes from point `i` to the next. Two where it crosses the 180° meridian.
pub fn extents(points: &[Position], legs: Option<&[LegMethod]>) -> Vec<Extent> {
    let Some(first) = points.first() else {
        return Vec::new();
    };
    let (mut south, mut north) = (first.latitude_degrees(), first.latitude_degrees());
    // Longitude is followed without wrapping, so that the legs make one stretch of it.
    let mut at = first.longitude_degrees();
    let (mut low, mut high) = (at, at);
    let mut around = false;
    for (i, pair) in points.windows(2).enumerate() {
        let (from, to) = (pair[0], pair[1]);
        let method = legs.and_then(|legs| legs.get(i).copied());
        let (below, above) = latitudes(from, to, method);
        south = south.min(below);
        north = north.max(above);
        let mut east = to.longitude_degrees() - from.longitude_degrees();
        if (east.abs() - 180.0).abs() <= 1e-9 {
            around = true;
        } else if east > 180.0 {
            east -= 360.0;
        } else if east < -180.0 {
            east += 360.0;
        }
        at += east;
        low = low.min(at);
        high = high.max(at);
    }
    let width = high - low;
    let boxed = |west, east| Extent {
        south,
        north,
        west,
        east,
    };
    if around || width >= 360.0 {
        return vec![boxed(-180.0, 180.0)];
    }
    // Back into -180 to 180. What is already there is not touched, so that it stays exact.
    let turns = if (-180.0..=180.0).contains(&low) {
        0.0
    } else {
        ((low + 180.0) / 360.0).floor()
    };
    let (west, east) = (low - turns * 360.0, high - turns * 360.0);
    if east <= 180.0 {
        vec![boxed(west, east)]
    } else {
        vec![boxed(west, 180.0), boxed(-180.0, east - 360.0)]
    }
}

#[cfg(test)]
mod tests;
