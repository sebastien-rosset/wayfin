//! What a profile has a route keep out of or clear of where it can: ship channels and traffic
//! schemes (SPEC-0205). Such water costs more in a search; it is never barred.

use chart::model::Class;
use chart::pieces::{Point, Shape};
use chart::plane::{Plane, Xy};
use chart::query::Stored;
use geodesy::Position;

use crate::check::nearest;

#[cfg(test)]
mod tests;

/// The most places that a leg is looked at along, and that an edge is given.
const SAMPLES: f64 = 256.0;

/// The nearest that those of a leg need be, in metres.
const EVERY: f64 = 50.0;

/// How far apart the places beside an edge are that a search is given, in metres.
const PLACES_EVERY: f64 = 200.0;

/// How far beyond what is to be kept those places are, in metres.
const BEYOND: f64 = 20.0;

/// One thing to keep out of or clear of.
#[derive(Debug)]
pub(crate) struct KeepOff {
    shape: Shape,
    /// How far from it to stay, in metres; 0 to stay out of an area.
    distance: f64,
    /// Its box: the least and the most of longitude, then of latitude.
    bounds: [i32; 4],
}

/// The fairways among the features that `keep` takes, with `channels`, and the traffic schemes
/// with the distance to stay from them, with `schemes`.
pub(crate) fn keep_off(
    features: &[Stored<'_>],
    keep: &dyn Fn(&Stored<'_>) -> bool,
    channels: bool,
    schemes: Option<f64>,
) -> Vec<KeepOff> {
    features
        .iter()
        .filter_map(|f| {
            let distance = match f.class {
                Class::Fairway => channels.then_some(0.0),
                Class::TrafficLane
                | Class::TrafficSeparationZone
                | Class::TrafficSeparationLine => schemes,
                _ => None,
            }?;
            keep(f).then_some((f, distance))
        })
        .flat_map(|(f, distance)| {
            f.pieces.iter().filter_map(move |piece| {
                let points: Vec<&Point> = match &piece.shape {
                    Shape::Area(rings) => rings.iter().flatten().collect(),
                    Shape::Line(line) => line.iter().collect(),
                    Shape::Point(_) | Shape::Soundings(_) => return None,
                };
                Some(KeepOff {
                    bounds: [
                        points.iter().map(|p| p.longitude).min()?,
                        points.iter().map(|p| p.longitude).max()?,
                        points.iter().map(|p| p.latitude).min()?,
                        points.iter().map(|p| p.latitude).max()?,
                    ],
                    shape: piece.shape.clone(),
                    distance,
                })
            })
        })
        .collect()
}

impl KeepOff {
    /// Whether the place is within what is to be kept, and `spare` metres of it.
    fn holds(&self, plane: &Plane, at: Xy, spare: f64) -> bool {
        nearest(plane, &self.shape, at, at).0 <= self.distance + spare
    }

    /// Whether the box of the leg from `one` to `two` comes within the distance of its box.
    fn may_meet(&self, plane: &Plane, one: Xy, two: Xy, spare: f64) -> bool {
        let [west, east, south, north] = self.bounds;
        let low = plane.xy(Point {
            longitude: west,
            latitude: south,
        });
        let high = plane.xy(Point {
            longitude: east,
            latitude: north,
        });
        let reach = self.distance + spare;
        low.x - reach <= one.x.max(two.x)
            && high.x + reach >= one.x.min(two.x)
            && low.y - reach <= one.y.max(two.y)
            && high.y + reach >= one.y.min(two.y)
    }

    /// Places just beyond what is to be kept, beside each edge and past its ends, for a search to
    /// go round by.
    fn beside(&self, places: &mut Vec<Position>) {
        let lines: Vec<(&[Point], bool)> = match &self.shape {
            Shape::Area(rings) => rings.iter().map(|ring| (ring.as_slice(), true)).collect(),
            Shape::Line(line) => vec![(line.as_slice(), false)],
            Shape::Point(_) | Shape::Soundings(_) => Vec::new(),
        };
        let off = self.distance + BEYOND;
        for (line, closed) in lines {
            let edges = line.len().saturating_sub(usize::from(!closed));
            for (&from, &to) in line.iter().zip(line.iter().cycle().skip(1)).take(edges) {
                let (longitude, latitude) = from.degrees();
                let Ok(origin) = Position::from_degrees(latitude, longitude) else {
                    continue;
                };
                let plane = Plane::at(origin);
                let (_, end) = plane.edge(from, to);
                let length = end.x.hypot(end.y);
                if length <= 0.0 {
                    continue;
                }
                let way = Xy {
                    x: end.x / length,
                    y: end.y / length,
                };
                // Past each end too, so that a corner can be gone round.
                let long = length + 2.0 * off;
                let count = (long / PLACES_EVERY).ceil().clamp(1.0, SAMPLES);
                for number in 0..=count as u32 {
                    let along = long * f64::from(number) / count - off;
                    for side in [off, -off] {
                        let at = Xy {
                            x: way.x * along + way.y * side,
                            y: way.y * along - way.x * side,
                        };
                        if self.holds(&plane, at, 0.0) {
                            continue;
                        }
                        let (longitude, latitude) = plane.point(at).degrees();
                        places.extend(Position::from_degrees(latitude, longitude));
                    }
                }
            }
        }
    }
}

/// The places for a search to go round all of them by.
pub(crate) fn places(all: &[KeepOff]) -> Vec<Position> {
    let mut places = Vec::new();
    for one in all {
        one.beside(&mut places);
    }
    places
}

/// The metres of the leg from the origin of the plane to `to` that are within what is to be kept,
/// and `spare` of the distance more.
pub(crate) fn within(all: &[KeepOff], plane: &Plane, to: Xy, spare: f64) -> Within {
    let length = to.x.hypot(to.y);
    let mut found = Within::default();
    let origin = Xy { x: 0.0, y: 0.0 };
    let near: Vec<&KeepOff> = all
        .iter()
        .filter(|one| one.may_meet(plane, origin, to, spare * one.distance))
        .collect();
    if length <= 0.0 || near.is_empty() {
        return found;
    }
    let count = (length / EVERY).ceil().clamp(1.0, SAMPLES);
    let step = length / count;
    for number in 0..count as u32 {
        let part = (f64::from(number) + 0.5) / count;
        let at = Xy {
            x: to.x * part,
            y: to.y * part,
        };
        let held = near
            .iter()
            .any(|one| one.holds(plane, at, spare * one.distance));
        if held {
            found.metres += step;
            found.at.get_or_insert(part);
        }
    }
    found
}

/// What of a leg is within what is to be kept.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Within {
    pub(crate) metres: f64,
    /// Where it first is, as a part of the leg.
    pub(crate) at: Option<f64>,
}
