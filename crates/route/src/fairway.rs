//! Which side of a fairway's middle line a leg runs on (Rule 9, SPEC-0205). The middle at a place
//! is half way between the edges of the fairway, measured square to the course there.

use chart::model::{Class, Value};
use chart::pieces::{Point, Shape};
use chart::plane::{Plane, Xy};
use chart::query::{Stored, marks};
use geodesy::Position;

#[cfg(test)]
mod tests;

/// The most places that a leg is looked at along.
const SAMPLES: f64 = 256.0;

/// The nearest that those places need be, in metres.
const EVERY: f64 = 50.0;

/// How far apart the places are that a search is given to keep to a side by, in metres.
const PLACES_EVERY: f64 = 200.0;

/// The area of a fairway.
#[derive(Debug)]
pub(crate) struct Fairway {
    rings: Vec<Vec<Point>>,
    /// The way it is charted to run, in radians.
    orientation: Option<f64>,
    /// Its box: the least and the most of longitude, then of latitude.
    bounds: [i32; 4],
}

/// How a leg runs along fairways.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct PortSide {
    /// The metres that it is on the port side of a middle line.
    pub(crate) metres: f64,
    /// Whether it is on one for longer than the fairway is wide there, not only getting across.
    pub(crate) along: bool,
    /// Where the first such stretch starts, as a part of the leg.
    pub(crate) at: f64,
}

/// The fairways among the features that `keep` takes.
pub(crate) fn fairways(
    features: &[Stored<'_>],
    keep: &dyn Fn(&Stored<'_>) -> bool,
) -> Vec<Fairway> {
    features
        .iter()
        .filter(|f| f.class == Class::Fairway && keep(f))
        .flat_map(|f| {
            let orientation = match marks(f.record.told()).orientation {
                Value::Given(angle) => Some(angle.radians()),
                Value::Absent | Value::Unknown => None,
            };
            f.pieces.iter().filter_map(move |piece| {
                let Shape::Area(rings) = &piece.shape else {
                    return None;
                };
                let points = || rings.iter().flatten();
                Some(Fairway {
                    bounds: [
                        points().map(|p| p.longitude).min()?,
                        points().map(|p| p.longitude).max()?,
                        points().map(|p| p.latitude).min()?,
                        points().map(|p| p.latitude).max()?,
                    ],
                    rings: rings.clone(),
                    orientation,
                })
            })
        })
        .collect()
}

fn dot(a: Xy, b: Xy) -> f64 {
    a.x * b.x + a.y * b.y
}

/// The unit of the plane to starboard of a course.
fn starboard(course: Xy) -> Xy {
    Xy {
        x: course.y,
        y: -course.x,
    }
}

impl Fairway {
    /// Where the line through `at` along `way` leaves the fairway on each side, in metres from
    /// `at`; none when `at` is outside it.
    fn across(&self, plane: &Plane, at: Xy, way: Xy) -> Option<(f64, f64)> {
        let normal = starboard(way);
        let (mut low, mut high, mut beyond) = (f64::NEG_INFINITY, f64::INFINITY, 0_u32);
        for ring in &self.rings {
            for (&from, &to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let (a, b) = plane.edge(from, to);
                let side = |p: Xy| {
                    dot(
                        Xy {
                            x: p.x - at.x,
                            y: p.y - at.y,
                        },
                        normal,
                    )
                };
                let (one, two) = (side(a), side(b));
                // Half open, so that a corner on the line counts once.
                if (one > 0.0) == (two > 0.0) {
                    continue;
                }
                let part = one / (one - two);
                let meets = Xy {
                    x: a.x + (b.x - a.x) * part - at.x,
                    y: a.y + (b.y - a.y) * part - at.y,
                };
                let t = dot(meets, way);
                if t > 0.0 {
                    beyond += 1;
                    high = high.min(t);
                } else {
                    low = low.max(t);
                }
            }
        }
        (beyond % 2 == 1 && low.is_finite()).then_some((low, high))
    }

    /// Whether the course at `at` runs along the fairway, and how far off the line through its
    /// middle it is: metres to starboard of the middle, with the width there.
    fn off_middle(&self, plane: &Plane, at: Xy, course: Xy) -> Option<(f64, f64)> {
        let (low, high) = self.across(plane, at, starboard(course))?;
        let width = high - low;
        let along = match self.orientation {
            // Within 45° of the way it runs, either way.
            Some(runs) => {
                dot(
                    course,
                    Xy {
                        x: runs.sin(),
                        y: runs.cos(),
                    },
                )
                .abs()
                    >= 0.707
            }
            None => {
                let (back, on) = self.across(plane, at, course)?;
                on - back > 2.0 * width
            }
        };
        along.then_some((-(low + high) / 2.0, width))
    }

    fn may_meet(&self, west: i32, east: i32, south: i32, north: i32) -> bool {
        let [least, most, low, high] = self.bounds;
        least <= east && most >= west && low <= north && high >= south
    }

    /// The places a quarter of the way in from each edge, for a search to keep to a side by.
    pub(crate) fn places(&self) -> Vec<Position> {
        let mut places = Vec::new();
        for ring in &self.rings {
            for (&from, &to) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                let Some(plane) = plane_at(from) else {
                    continue;
                };
                // The plane is at `from`, so that the edge runs from its origin.
                let (_, end) = plane.edge(from, to);
                let length = end.x.hypot(end.y);
                if length <= 0.0 {
                    continue;
                }
                let way = Xy {
                    x: end.x / length,
                    y: end.y / length,
                };
                let count = (length / PLACES_EVERY).ceil().clamp(1.0, SAMPLES);
                for number in 0..count as u32 {
                    let along = length * (f64::from(number) + 0.5) / count;
                    let on_edge = Xy {
                        x: way.x * along,
                        y: way.y * along,
                    };
                    // A metre in from the edge, on whichever side the fairway is.
                    for inward in [
                        starboard(way),
                        starboard(Xy {
                            x: -way.x,
                            y: -way.y,
                        }),
                    ] {
                        let inside = Xy {
                            x: on_edge.x + inward.x,
                            y: on_edge.y + inward.y,
                        };
                        let Some((_, far)) = self.across(&plane, inside, inward) else {
                            continue;
                        };
                        let width = far + 1.0;
                        for share in [0.25, 0.75] {
                            let (longitude, latitude) = plane
                                .point(Xy {
                                    x: on_edge.x + inward.x * width * share,
                                    y: on_edge.y + inward.y * width * share,
                                })
                                .degrees();
                            places.extend(Position::from_degrees(latitude, longitude));
                        }
                    }
                }
            }
        }
        places
    }
}

fn plane_at(at: Point) -> Option<Plane> {
    let (longitude, latitude) = at.degrees();
    Position::from_degrees(latitude, longitude)
        .ok()
        .map(Plane::at)
}

/// How the leg from the origin of the plane to `to` on it runs along the fairways. A boat is on the starboard
/// side when all of its `beam` is. A fairway with less than `margin` and half the beam each side
/// of its middle has no side.
pub(crate) fn port_side(
    fairways: &[Fairway],
    plane: &Plane,
    to: Xy,
    beam: f64,
    margin: f64,
) -> PortSide {
    let length = to.x.hypot(to.y);
    let mut found = PortSide::default();
    if length <= 0.0 || fairways.is_empty() {
        return found;
    }
    let (from, end) = (plane.point(Xy { x: 0.0, y: 0.0 }), plane.point(to));
    let near: Vec<&Fairway> = fairways
        .iter()
        .filter(|f| {
            f.may_meet(
                from.longitude.min(end.longitude),
                from.longitude.max(end.longitude),
                from.latitude.min(end.latitude),
                from.latitude.max(end.latitude),
            )
        })
        .collect();
    if near.is_empty() {
        return found;
    }
    let course = Xy {
        x: to.x / length,
        y: to.y / length,
    };
    let count = (length / EVERY).ceil().clamp(1.0, SAMPLES);
    let step = length / count;
    let mut run = 0.0;
    for number in 0..count as u32 {
        let along = step * (f64::from(number) + 0.5);
        let at = Xy {
            x: course.x * along,
            y: course.y * along,
        };
        let port = near.iter().find_map(|fairway| {
            let (off, width) = fairway.off_middle(plane, at, course)?;
            (width / 2.0 >= margin + beam / 2.0 && off < beam / 2.0).then_some(width)
        });
        match port {
            Some(width) => {
                found.metres += step;
                run += step;
                if run > width && !found.along {
                    found.along = true;
                    found.at = (along - run / 2.0) / length;
                }
            }
            None => run = 0.0,
        }
    }
    found
}
