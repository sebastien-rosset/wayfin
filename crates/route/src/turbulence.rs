//! Charted water turbulence: what is near a leg, and what being there costs a search (SPEC-0230).
//! It never bars.

use chart::model::Class;
use chart::pieces::{Point, Shape};
use chart::plane::{Plane, Xy};
use chart::query::{Stored, turbulence_category};
use geodesy::Position;

use crate::check::nearest;

#[cfg(test)]
mod tests;

/// How far from a charted place its turbulence is taken to reach, in metres.
pub(crate) const REACH: f64 = 500.0;

/// The nearest that the places a leg is looked at need be, in metres.
const EVERY: f64 = 50.0;

/// The most places that a leg is looked at.
const SAMPLES: f64 = 2048.0;

/// The places round a thing that a search is given to go by, and how far beyond the reach.
const ROUND: u32 = 8;
const BEYOND: f64 = 20.0;

/// The `CATWAT` codes of breakers and of bombora, which weigh whole; all else weighs half.
const BREAKERS: u8 = 1;
const BOMBORA: u8 = 5;

/// One charted thing that the water is rough at.
#[derive(Debug)]
pub(crate) struct Rough {
    shape: Shape,
    /// What a metre at its middle adds, as a share of what the profile allows.
    weight: f64,
    /// Its box: the least and the most of longitude, then of latitude.
    bounds: [i32; 4],
}

/// The turbulence among the features.
pub(crate) fn rough(features: &[Stored<'_>]) -> Vec<Rough> {
    features
        .iter()
        .filter(|feature| feature.class == Class::WaterTurbulence)
        .flat_map(|feature| {
            let weight = match turbulence_category(feature.record.told()) {
                Some(BREAKERS | BOMBORA) => 1.0,
                _ => 0.5,
            };
            feature.pieces.iter().filter_map(move |piece| {
                let points: Vec<Point> = match &piece.shape {
                    Shape::Point(at) => vec![*at],
                    Shape::Line(line) => line.clone(),
                    Shape::Area(rings) => rings.iter().flatten().copied().collect(),
                    Shape::Soundings(_) => return None,
                };
                Some(Rough {
                    bounds: [
                        points.iter().map(|p| p.longitude).min()?,
                        points.iter().map(|p| p.longitude).max()?,
                        points.iter().map(|p| p.latitude).min()?,
                        points.iter().map(|p| p.latitude).max()?,
                    ],
                    shape: piece.shape.clone(),
                    weight,
                })
            })
        })
        .collect()
}

impl Rough {
    /// Whether the box of the leg from `one` to `two` comes within the reach of its box.
    fn may_meet(&self, plane: &Plane, one: Xy, two: Xy) -> bool {
        let [west, east, south, north] = self.bounds;
        let low = plane.xy(Point {
            longitude: west,
            latitude: south,
        });
        let high = plane.xy(Point {
            longitude: east,
            latitude: north,
        });
        low.x - REACH <= one.x.max(two.x)
            && high.x + REACH >= one.x.min(two.x)
            && low.y - REACH <= one.y.max(two.y)
            && high.y + REACH >= one.y.min(two.y)
    }

    /// What a metre at the place adds, as a share of what the profile allows: the weight at the
    /// thing, falling evenly to nothing at the reach.
    fn at(&self, plane: &Plane, at: Xy) -> f64 {
        let distance = nearest(plane, &self.shape, at, at).0;
        self.weight * (1.0 - distance / REACH).max(0.0)
    }
}

/// The metres that the leg from the origin of the plane to `to` counts for beyond its length, for
/// a profile that allows no more: at each place the dearest of the things there counts.
pub(crate) fn extra(all: &[Rough], plane: &Plane, to: Xy) -> f64 {
    let length = to.x.hypot(to.y);
    let origin = Xy { x: 0.0, y: 0.0 };
    let near: Vec<&Rough> = all
        .iter()
        .filter(|one| one.may_meet(plane, origin, to))
        .collect();
    if length <= 0.0 || near.is_empty() {
        return 0.0;
    }
    let count = (length / EVERY).ceil().clamp(1.0, SAMPLES);
    let step = length / count;
    (0..count as u32)
        .map(|number| {
            let part = (f64::from(number) + 0.5) / count;
            let at = Xy {
                x: to.x * part,
                y: to.y * part,
            };
            step * near.iter().map(|one| one.at(plane, at)).fold(0.0, f64::max)
        })
        .sum()
}

/// Places just out of reach, round each point of each thing, for a search to go by.
pub(crate) fn places(all: &[Rough]) -> Vec<Position> {
    let mut places = Vec::new();
    for one in all {
        let points: Vec<Point> = match &one.shape {
            Shape::Point(at) => vec![*at],
            Shape::Line(line) => line.clone(),
            Shape::Area(rings) => rings.iter().flatten().copied().collect(),
            Shape::Soundings(_) => Vec::new(),
        };
        for point in points {
            let (longitude, latitude) = point.degrees();
            let Ok(origin) = Position::from_degrees(latitude, longitude) else {
                continue;
            };
            let plane = Plane::at(origin);
            for side in 0..ROUND {
                let course = std::f64::consts::TAU * f64::from(side) / f64::from(ROUND);
                let at = Xy {
                    x: course.sin() * (REACH + BEYOND),
                    y: course.cos() * (REACH + BEYOND),
                };
                let (longitude, latitude) = plane.point(at).degrees();
                places.extend(Position::from_degrees(latitude, longitude));
            }
        }
    }
    places
}
