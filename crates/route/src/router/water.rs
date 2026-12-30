//! What the search knows of an area: the routing index, what the check bars that the index does
//! not know, and what the check blocked in an earlier search.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

use chart::cover::{Rings, holds_all};
use chart::index::{Hazard, Index, Refused, Triangle, Water as At};
use chart::model::{Class, Value};
use chart::pieces::{Point, Shape};
use chart::plane::{Plane, Xy, between};
use chart::query::{Stored, marks};

use crate::buoyage::{Side, sides};
use crate::fairway::{Fairway, fairways, port_side};
use crate::keep_off::{self, KeepOff, keep_off, within};
use crate::turbulence::{self, Rough, rough};
use engine_api::{Area, ChartQueryError, CheckLimits, Finding, NoRoute};
use geodesy::{Position, rhumb_line};

use super::walls::Walls;
use super::{Halted, Kept, Problem, length};

mod bars;
#[cfg(test)]
mod tests;

use bars::Bars;

use crate::check::{
    Source, against, charted_cable, clearance_under, lane, nearest, only_of_traffic,
    open_beside_spans, passes_charted, restrictions, spans_of, zone_margins,
};

/// How far apart the places are that the zone of confidence is asked for along a leg, in metres.
const ZONES_EVERY: f64 = 500.0;

/// The most of them.
const MOST_ZONES: f64 = 64.0;

/// What a leg keeps beyond each clearance, in metres: the index and the check measure the same
/// distance to a few millimetres of each other, and a way is pulled to the very edge of it.
const SLACK: f64 = 0.05;

/// How far from an end that lies in a separation zone a leg is left as it is, in metres.
const BESIDE_AN_END: f64 = 500.0;

/// What is never passed under or through by some boats.
#[derive(Debug)]
enum Bar {
    /// Something overhead: its clearance that counts, if known, and what a cable charts without
    /// one.
    Overhead(Option<f64>, Option<f64>),
    /// A bridge of unknown clearance, but where these spans cover it (SPEC-0209).
    Spanned(Arc<[Shape]>),
    /// Entry is prohibited.
    Prohibited,
    /// A traffic lane, which is not taken against its direction.
    Lane(Box<chart::record::Record>),
    /// A separation zone or line, which is only crossed, near a right angle to this direction of
    /// the traffic beside it, in degrees.
    Separation(f64),
}

impl Barrier {
    /// The positions of the spans that it keeps.
    fn spanned(&self) -> usize {
        let Bar::Spanned(spans) = &self.bar else {
            return 0;
        };
        spans.iter().map(positions_of).sum()
    }
}

/// How much longer a way may be to stay to starboard along a fairway, as a share of the length
/// that it would run on the port side.
const FAIRWAY_PORT: f64 = 0.1;

/// What of the traffic rules a solve heeds: what is built of an area depends on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Heeded {
    /// The traffic rules at all.
    pub(crate) traffic: bool,
    /// Ship channels are kept out of.
    pub(crate) avoid_channels: bool,
    /// The distance to keep from schemes that are kept clear of.
    pub(crate) scheme_distance: Option<f64>,
    /// Water turbulence is kept clear of where the profile allows (SPEC-0230).
    pub(crate) turbulence: bool,
}

/// How much longer a way may be to keep out of what is avoided, as a share of the length that it
/// would run in it.
const AVOIDED: f64 = 1.0;

/// The sides of the lateral marks, in the order of their west ends.
#[derive(Debug)]
struct Sides {
    all: Vec<(i32, Side)>,
    /// The width of the widest, in the units of a longitude.
    widest: i32,
}

impl Sides {
    fn new(sides: Vec<Side>) -> Self {
        let west = |side: &Side| side.mark.longitude.min(side.end.longitude);
        let widest = sides
            .iter()
            .map(|side| side.mark.longitude.abs_diff(side.end.longitude))
            .max()
            .and_then(|width| i32::try_from(width).ok())
            .unwrap_or(0);
        let mut all: Vec<(i32, Side)> = sides.into_iter().map(|side| (west(&side), side)).collect();
        all.sort_by_key(|&(west, _)| west);
        Self { all, widest }
    }

    /// How many marks the leg passes outside of.
    fn outside(&self, from: Position, to: Position) -> usize {
        if self.all.is_empty() {
            return 0;
        }
        let [one, two] = [from, to].map(point);
        let (west, east) = (
            one.longitude.min(two.longitude),
            one.longitude.max(two.longitude),
        );
        let first = west.saturating_sub(self.widest);
        let start = self.all.partition_point(|&(at, _)| at < first);
        let plane = Plane::at(from);
        let (a, b) = (Xy { x: 0.0, y: 0.0 }, plane.xy(two));
        self.all
            .iter()
            .skip(start)
            .take_while(|&&(at, _)| at <= east)
            .filter(|(_, side)| side.crossed(&plane, a, b).is_some())
            .count()
    }
}

/// An area where a chart has data.
#[derive(Debug)]
struct Covered {
    rings: Vec<Vec<Point>>,
    /// Its box, when the area is that box.
    rectangle: Option<Bounds>,
}

impl Covered {
    fn new(rings: Vec<Vec<Point>>) -> Self {
        let bounds = Bounds::of(&Shape::Area(rings.clone()));
        let [low, .., high] = bounds.0;
        // Every side of a rectangle runs along one side of its box.
        let along = |a: &Point, b: &Point| {
            [low.longitude, high.longitude]
                .iter()
                .any(|&side| a.longitude == side && b.longitude == side)
                || [low.latitude, high.latitude]
                    .iter()
                    .any(|&side| a.latitude == side && b.latitude == side)
        };
        let rectangle = match rings.as_slice() {
            [ring] => ring
                .iter()
                .zip(ring.iter().cycle().skip(1))
                .all(|(a, b)| along(a, b)),
            _ => false,
        };
        Self {
            rectangle: rectangle.then_some(bounds),
            rings,
        }
    }
}

/// The areas where charts have data.
fn coverage(features: &[Stored<'_>]) -> Vec<Covered> {
    features
        .iter()
        .filter(|f| {
            f.class == Class::Coverage && f.record.values.coverage_category == Value::Given(1)
        })
        .flat_map(|f| f.pieces)
        .filter_map(|piece| match &piece.shape {
            Shape::Area(rings) => Some(Covered::new(rings.clone())),
            _ => None,
        })
        .collect()
}

/// A thing that bars some boats, with the cell that says so and the box it is in.
#[derive(Debug)]
struct Barrier {
    cell: String,
    bar: Bar,
    shape: Shape,
    bounds: Bounds,
}

/// A place the check blocked: nothing comes nearer than `radius` to it.
struct Ruled {
    at: Point,
    radius: f64,
}

/// What the charts alone give of an area, whoever sails it.
#[derive(Debug)]
pub(super) struct Built {
    index: Index,
    bars: Bars,
    coverage: Vec<Covered>,
    /// What a leg passes outside of the lateral marks, from west to east.
    sides: Sides,
    /// The fairways, along which a side is kept to.
    fairways: Vec<Fairway>,
    /// What the profile has a route keep out of or clear of.
    avoided: Vec<KeepOff>,
    /// Where the water is charted as rough.
    rough: Vec<Rough>,
    /// About the memory that all of this takes.
    bytes: usize,
}

/// What a triangle and a position of a feature add to the memory of what is built, in bytes. On
/// five areas of the NOAA cells the sum was 3 to 40% more than what was allocated.
const PER_TRIANGLE: usize = 200;
const PER_POSITION: usize = 90;

impl Built {
    pub(super) fn bytes(&self) -> usize {
        self.bytes
    }
}

fn positions(feature: &Stored<'_>) -> usize {
    feature
        .pieces
        .iter()
        .map(|piece| positions_of(&piece.shape))
        .sum()
}

fn positions_of(shape: &Shape) -> usize {
    match shape {
        Shape::Point(_) => 1,
        Shape::Soundings(soundings) => soundings.len(),
        Shape::Line(line) => line.len(),
        Shape::Area(rings) => rings.iter().map(Vec::len).sum(),
    }
}

/// What one solve knows of an area.
pub(super) struct Water {
    built: Arc<Built>,
    /// The zone of confidence by square, as each was first asked for.
    zones: RefCell<HashMap<(i64, i64), u8>>,
    ruled: Vec<Ruled>,
    /// The level of the margins that `ruled` was found under.
    level: u8,
    /// The start and the goal.
    pub(super) ends: Vec<Point>,
    /// What a race course closes to this search.
    pub(super) walls: Walls,
    /// The leg that the last search without a way would have had to sail next: from the place
    /// nearest the far end that it reached, to that end; with how far was sailed there.
    pub(super) stopped: Cell<Option<([Position; 2], f64)>>,
    /// Kept from one search to the next, so that a search made again tests only new legs.
    answers: RefCell<Answers>,
    /// How many legs were tested.
    #[cfg(test)]
    tested: Cell<usize>,
}

/// The zone of confidence of a place that nothing assesses.
const UNASSESSED: u8 = 6;

/// The most legs whose answer is kept from one search to the next, in under 50 MB: twice what
/// 80 NM of coast asks about. Legs beyond it are tested again.
const MOST_ANSWERS: usize = 1_800_000;

/// The answers of the legs that were tested: each margins and floor asked with, and by those and
/// the two ends whether the leg keeps them.
#[derive(Default)]
struct Answers {
    asked: Vec<(CheckLimits, Option<f64>)>,
    legs: HashMap<Leg, bool>,
}

/// A leg and what it was asked with: its ends as the charts write places, to about a centimetre,
/// which is closer than [`SLACK`], and the number of the margins and floor. Exact places would
/// take twice the memory.
type Leg = ([i32; 4], u32);

impl Answers {
    fn key(
        &mut self,
        from: Position,
        to: Position,
        limits: &CheckLimits,
        floor: Option<f64>,
    ) -> Leg {
        let asked = (*limits, floor);
        let which = self.asked.iter().position(|one| *one == asked);
        let which = which.unwrap_or_else(|| {
            self.asked.push(asked);
            self.asked.len() - 1
        });
        let [one, two] = [from, to].map(point);
        let ends = [one.latitude, one.longitude, two.latitude, two.longitude];
        (ends, u32::try_from(which).unwrap_or(u32::MAX))
    }
}

/// The side of a square of the zone cache in degrees: about 11 m.
const SQUARE: f64 = 1e-4;

/// The box of places on a plane: the least and the most, east then north.
#[derive(Clone, Copy)]
struct Span(Xy, Xy);

impl Span {
    fn of(places: impl Iterator<Item = Xy>) -> Self {
        let none = Self(
            Xy {
                x: f64::INFINITY,
                y: f64::INFINITY,
            },
            Xy {
                x: f64::NEG_INFINITY,
                y: f64::NEG_INFINITY,
            },
        );
        places.fold(none, |Self(low, high), at| {
            Self(
                Xy {
                    x: low.x.min(at.x),
                    y: low.y.min(at.y),
                },
                Xy {
                    x: high.x.max(at.x),
                    y: high.y.max(at.y),
                },
            )
        })
    }
}

/// The corners of the box of a shape.
#[derive(Debug)]
struct Bounds([Point; 4]);

impl Bounds {
    fn of(shape: &Shape) -> Self {
        let points: Vec<Point> = match shape {
            Shape::Point(at) => vec![*at],
            Shape::Soundings(soundings) => soundings.iter().map(|&(at, _)| at).collect(),
            Shape::Line(line) => line.clone(),
            Shape::Area(rings) => rings.iter().flatten().copied().collect(),
        };
        let [mut west, mut south] = [i32::MAX; 2];
        let [mut east, mut north] = [i32::MIN; 2];
        for at in points {
            west = west.min(at.longitude);
            east = east.max(at.longitude);
            south = south.min(at.latitude);
            north = north.max(at.latitude);
        }
        let corner = |longitude, latitude| Point {
            longitude,
            latitude,
        };
        Self([
            corner(west, south),
            corner(west, north),
            corner(east, south),
            corner(east, north),
        ])
    }

    /// Whether the box holds the box of the leg with `spare` metres around it.
    fn holds(&self, plane: &Plane, leg: Span, spare: f64) -> bool {
        let Span(low, high) = Span::of(self.0.iter().map(|&at| plane.xy(at)));
        low.x + spare <= leg.0.x
            && high.x - spare >= leg.1.x
            && low.y + spare <= leg.0.y
            && high.y - spare >= leg.1.y
    }

    /// Whether the box comes within `within` metres of the box of the leg.
    fn near(&self, plane: &Plane, leg: Span, within: f64) -> bool {
        let Span(low, high) = Span::of(self.0.iter().map(|&at| plane.xy(at)));
        low.x - within <= leg.1.x
            && high.x + within >= leg.0.x
            && low.y - within <= leg.1.y
            && high.y + within >= leg.0.y
    }
}

fn point(at: Position) -> Point {
    Point::new(at)
}

impl Water {
    /// Reads the area, or takes what was built of it before. The inner error says why the router
    /// does not take it.
    pub(super) fn read(
        area: &Area,
        source: &dyn Source,
        kept: &Kept,
        heeded: Heeded,
        halted: &Halted<'_>,
    ) -> Result<Result<Self, NoRoute>, ChartQueryError> {
        // Taken before the features, so that a change between the two is seen the next time.
        let revision = source.revision()?;
        let built = if let Some(built) = kept.get(area, revision, heeded) {
            built
        } else {
            let mut read = Err(NoRoute::NoWay(Vec::new()));
            source.near(area, &mut |features, cells| {
                // What only the traffic rules use is left out before anything is built of it.
                let ruled: Vec<Stored<'_>>;
                let features = if heeded.traffic {
                    features
                } else {
                    ruled = features
                        .iter()
                        .filter(|feature| !only_of_traffic(feature))
                        .copied()
                        .collect();
                    &ruled
                };
                let halted = || halted().is_some();
                read = match Index::build_within(area, features, cells, &halted) {
                    Ok(index) => {
                        let bars = all_barriers(features);
                        let spans = bars.iter().map(Barrier::spanned).sum::<usize>();
                        let read = features.iter().map(positions).sum::<usize>();
                        Ok(Built {
                            bytes: PER_TRIANGLE * index.triangles().len()
                                + PER_POSITION * (read + spans),
                            index,
                            bars: Bars::new(bars),
                            sides: Sides::new(if heeded.traffic {
                                sides(features, &|_| true)
                            } else {
                                Vec::new()
                            }),
                            coverage: coverage(features),
                            avoided: if heeded.traffic {
                                keep_off(
                                    features,
                                    &|_| true,
                                    heeded.avoid_channels,
                                    heeded.scheme_distance,
                                )
                            } else {
                                Vec::new()
                            },
                            rough: if heeded.turbulence {
                                rough(features)
                            } else {
                                Vec::new()
                            },
                            fairways: if heeded.traffic {
                                fairways(features, &|_| true)
                            } else {
                                Vec::new()
                            },
                        })
                    }
                    Err(Refused::Area) => Err(NoRoute::TooFar),
                    // The caller asks why it was halted.
                    Err(Refused::Halted) => Err(NoRoute::OutOfTime),
                    Err(Refused::TooMuch) => Err(NoRoute::TooMuch),
                };
            })?;
            let built = match read {
                Ok(built) => Arc::new(built),
                Err(why) => return Ok(Err(why)),
            };
            kept.put(*area, revision, heeded, Arc::clone(&built));
            built
        };
        Ok(Ok(Self {
            built,
            zones: RefCell::default(),
            ruled: Vec::new(),
            level: 0,
            ends: Vec::new(),
            walls: Walls::default(),
            stopped: Cell::default(),
            answers: RefCell::default(),
            #[cfg(test)]
            tested: Cell::default(),
        }))
    }

    /// The zone of confidence at the middle of the square that holds the place.
    fn zone(&self, at: Position) -> u8 {
        let square = |degrees: f64| (degrees / SQUARE).floor() as i64;
        let key = (
            square(at.latitude_degrees()),
            square(at.longitude_degrees()),
        );
        *self.zones.borrow_mut().entry(key).or_insert_with(|| {
            let middle = |part: i64| (part as f64 + 0.5) * SQUARE;
            let middle = Position::from_degrees(middle(key.0), middle(key.1)).unwrap_or(at);
            self.built.index.zone(middle)
        })
    }

    /// The places that let a search keep to a side of the fairways, and go round what it avoids.
    pub(super) fn side_places(&self) -> Vec<Position> {
        let mut places: Vec<Position> = self
            .built
            .fairways
            .iter()
            .flat_map(Fairway::places)
            .collect();
        places.extend(keep_off::places(&self.built.avoided));
        places.extend(turbulence::places(&self.built.rough));
        places.extend_from_slice(&self.walls.places);
        places
    }

    /// How many lanes, separation zones and lines are held to bar a leg.
    #[cfg(test)]
    pub(super) fn barring(&self) -> usize {
        self.built.bars.of_traffic()
    }

    pub(super) fn triangles(&self) -> &[Triangle] {
        self.built.index.triangles()
    }

    /// Whether the triangle is water that this boat might use.
    pub(super) fn navigable(triangle: &Triangle, limits: &CheckLimits, floor: Option<f64>) -> bool {
        let needed = floor.unwrap_or(limits.draft + limits.under_keel);
        match triangle.water {
            At::Depth(depth) => depth >= needed,
            At::Unknown | At::Unsurveyed => needed == f64::NEG_INFINITY,
            At::Land | At::Uncovered => false,
        }
    }

    /// Whether the straight leg keeps everything it must, sailed from `from` to `to`.
    ///
    /// With a `floor`, the charted depth of an area need only be that; a rock, wreck or
    /// obstruction is still kept off where it is shallower than the draft.
    pub(super) fn clear(
        &self,
        from: Position,
        to: Position,
        limits: &CheckLimits,
        floor: Option<f64>,
    ) -> bool {
        let key = self.answers.borrow_mut().key(from, to, limits, floor);
        let known = self.answers.borrow().legs.get(&key).copied();
        let kept = known.unwrap_or_else(|| {
            let kept = self.keeps(from, to, limits, floor);
            let legs = &mut self.answers.borrow_mut().legs;
            if legs.len() < MOST_ANSWERS {
                legs.insert(key, kept);
            }
            kept
        });
        // What is ruled out grows from search to search, so it is asked every time.
        kept && !self.is_ruled_out(from, to) && !self.walls.bars(from, to)
    }

    fn is_ruled_out(&self, from: Position, to: Position) -> bool {
        let plane = Plane::at(from);
        let (a, b) = (Xy { x: 0.0, y: 0.0 }, plane.xy(point(to)));
        self.ruled
            .iter()
            .any(|ruled| nearest(&plane, &Shape::Point(ruled.at), a, b).0 < ruled.radius)
    }

    /// Whether the leg keeps everything that the charts hold, apart from what is ruled out.
    fn keeps(
        &self,
        from: Position,
        to: Position,
        limits: &CheckLimits,
        floor: Option<f64>,
    ) -> bool {
        #[cfg(test)]
        self.tested.set(self.tested.get() + 1);
        let metres = length(from, to);
        let inverse = rhumb_line::inverse(from, to);
        let samples = (metres / ZONES_EVERY).ceil().clamp(1.0, MOST_ZONES);
        let zone = (0..=samples as u32)
            .filter_map(|sample| {
                let along = metres * f64::from(sample) / samples;
                let along = geodesy::Distance::from_metres(along);
                rhumb_line::direct(from, inverse.course, along).ok()
            })
            .chain([to])
            .map(|at| self.zone(at))
            .max()
            .unwrap_or(6);
        let (position, fixed, part) = zone_margins(zone, limits);
        let needed = limits.draft + limits.under_keel;
        let required = needed + fixed + part * needed;
        // A rock of a chart that surveys it poorly keeps that chart's margins, however well
        // another surveys the water the leg is in, as the check has it.
        let (poor_position, poor_fixed, poor_part) = zone_margins(UNASSESSED, limits);
        let poor_required = needed + poor_fixed + poor_part * needed;
        let hull = limits.beam / 2.0;
        let marks = limits.lit_marks.max(limits.unlit_marks);
        let widest = [
            limits.land,
            limits.dangers,
            limits.lit_marks,
            limits.unlit_marks,
            limits.structures,
        ]
        .into_iter()
        .fold(0.0, f64::max);
        let plane = Plane::at(from);
        let (a, b) = (Xy { x: 0.0, y: 0.0 }, plane.xy(point(to)));
        [
            (Hazard::Land, limits.land, position),
            (
                Hazard::Shallow {
                    required: floor.unwrap_or(required),
                },
                limits.dangers,
                position,
            ),
            // A rock is no part of the depth of the area around it.
            (Hazard::Danger { required }, limits.dangers, position),
            (
                Hazard::PoorDanger {
                    required: poor_required,
                },
                limits.dangers,
                poor_position,
            ),
            (Hazard::Unsurveyed, limits.dangers, position),
            (Hazard::Structure, limits.structures, position),
            (Hazard::LitMark, limits.lit_marks, position),
            (Hazard::UnlitMark, marks, position),
        ]
        .into_iter()
        .filter(|(hazard, ..)| {
            !matches!(hazard, Hazard::Unsurveyed) || floor != Some(f64::NEG_INFINITY)
        })
        .all(|(hazard, clearance, position)| {
            let within = hull + clearance + position + SLACK;
            self.built
                .index
                .distance(from, to, hazard, within)
                .is_none()
        }) && !self.barred(&plane, a, b, inverse.course.degrees(), position, limits)
            && self.covered(&plane, a, b, hull + widest)
    }

    fn barred(
        &self,
        plane: &Plane,
        a: Xy,
        b: Xy,
        course: f64,
        margin: f64,
        limits: &CheckLimits,
    ) -> bool {
        let hull = limits.beam / 2.0;
        let leg = Span::of([a, b].into_iter());
        self.built.bars.any(plane, leg, hull + margin, |barrier| {
            let Barrier {
                cell,
                bar,
                shape,
                bounds,
            } = barrier;
            // A thing whose box is out of reach is not looked at further.
            if !bounds.near(plane, leg, hull + margin) {
                return false;
            }
            let within = match bar {
                Bar::Overhead(clearance, charted) => {
                    let needed = limits.air_draft + limits.overhead;
                    let opted = charted.zip(limits.cable_margin);
                    if clearance.is_some_and(|clearance| clearance >= needed)
                        || opted.is_some_and(|(charted, margin)| {
                            passes_charted(charted, margin, limits)
                        })
                    {
                        return false;
                    }
                    hull + margin
                }
                Bar::Prohibited => hull + margin,
                Bar::Spanned(spans) => {
                    let within = hull + margin;
                    let spans: Vec<&Shape> = spans.iter().collect();
                    if nearest(plane, shape, a, b).0 > within
                        || !open_beside_spans(plane, shape, &spans, a, b, within)
                    {
                        return false;
                    }
                    within
                }
                Bar::Lane(record) => {
                    let feature = Stored {
                        cell: "",
                        place: 0,
                        class: Class::TrafficLane,
                        record,
                        pieces: &[],
                    };
                    // Stricter than the check, which only notes a course just off the reverse
                    // of the lane: a search would make its way against one in zigzags of those.
                    // A leg from an end in the lane is left as the check has it.
                    let kind = lane(&feature, course, limits.lane_angle);
                    let strict = kind.is_some() || against(&feature, course);
                    let at_end = || {
                        self.ends.iter().any(|&end| {
                            let end = plane.xy(end);
                            let ends_there = [a, b]
                                .iter()
                                .any(|p| (p.x - end.x).hypot(p.y - end.y) < 0.5);
                            ends_there && nearest(plane, shape, end, end).0 <= 0.0
                        })
                    };
                    if !strict || (!kind.is_some_and(|kind| kind.blocks()) && at_end()) {
                        return false;
                    }
                    hull
                }
                Bar::Separation(traffic) => {
                    let off = (course - traffic).rem_euclid(180.0);
                    let square = (off - 90.0).abs() <= limits.lane_angle.to_degrees() + 1e-9;
                    // The way out of or into an end that lies in the zone is left as it is.
                    let beside_an_end = || {
                        self.ends.iter().any(|&end| {
                            let end = plane.xy(end);
                            let near = [a, b]
                                .iter()
                                .all(|p| (p.x - end.x).hypot(p.y - end.y) <= BESIDE_AN_END);
                            near && nearest(plane, shape, end, end).0 <= hull
                        })
                    };
                    if square || beside_an_end() {
                        return false;
                    }
                    hull
                }
            };
            let (distance, part) = nearest(plane, shape, a, b);
            // What a more detailed cell covers is that cell's to say, as in the route check.
            distance <= within && {
                let (longitude, latitude) = plane.point(between(a, b, part)).degrees();
                Position::from_degrees(latitude, longitude)
                    .map_or(true, |at| self.built.index.decides(cell, at))
            }
        })
    }

    /// Whether the charts cover the leg and all within `reach` of it, as the check needs.
    fn covered(&self, plane: &Plane, a: Xy, b: Xy, reach: f64) -> bool {
        let leg = Span::of([a, b].into_iter());
        // Most legs lie well inside one cell's rectangle, which is quick to see.
        let inside = self.built.coverage.iter().any(|one| {
            one.rectangle
                .as_ref()
                .is_some_and(|bounds| bounds.holds(plane, leg, reach))
        });
        inside || {
            let rings: Vec<Rings<'_>> = self
                .built
                .coverage
                .iter()
                .map(|c| c.rings.as_slice())
                .collect();
            holds_all(plane, &rings, a, b, reach)
        }
    }

    /// Forgets what was blocked under other margins, since other ones block elsewhere.
    pub(super) fn ruled_at(&mut self, level: u8) {
        if level != self.level {
            self.ruled.clear();
            self.level = level;
        }
    }

    /// Keeps the search off what the check blocked; whether there was anything new to keep off.
    pub(super) fn rule_out(&mut self, findings: &[Finding], problem: &Problem) -> bool {
        let hull = problem.day.beam / 2.0;
        let before = self.ruled.len();
        for finding in findings.iter().filter(|finding| finding.kind.blocks()) {
            let radius = finding.distance.metres() + hull + 50.0;
            let near = |end: Position| length(end, finding.position) <= radius;
            let radius = if near(problem.start) || near(problem.goal) {
                1.0
            } else {
                radius
            };
            self.ruled.push(Ruled {
                at: point(finding.position),
                radius,
            });
        }
        self.ruled.len() > before
    }

    /// The metres that the leg counts for beyond its length for the turbulence it passes, for a
    /// profile that allows `detour` of the way through it to keep clear (SPEC-0230).
    pub(super) fn rough(&self, from: Position, to: Position, detour: f64) -> f64 {
        if self.built.rough.is_empty() {
            return 0.0;
        }
        let plane = Plane::at(from);
        let to = plane.xy(point(to));
        detour * turbulence::extra(&self.built.rough, &plane, to)
    }

    /// The metres that the leg counts for beyond its length, being outside dredged channels.
    pub(super) fn outside(
        &self,
        from: Position,
        to: Position,
        beside: f64,
        preference: f64,
        below: f64,
        (wrong_side, margin): (f64, f64),
    ) -> f64 {
        let mut marks = self.built.sides.outside(from, to) as f64 * wrong_side;
        if !self.built.avoided.is_empty() {
            let plane = Plane::at(from);
            let to = plane.xy(point(to));
            marks += AVOIDED * within(&self.built.avoided, &plane, to, 0.0).metres;
        }
        if !self.built.fairways.is_empty() {
            let plane = Plane::at(from);
            let to = plane.xy(point(to));
            let port = port_side(&self.built.fairways, &plane, to, 2.0 * beside, margin);
            marks += FAIRWAY_PORT * port.metres;
        }
        if preference <= 0.0 || !self.built.index.has_dredged(below) {
            return marks;
        }
        marks + preference * self.built.index.outside_dredged(from, to, beside, below)
    }
}

/// What bars some boats among the features.
fn all_barriers(features: &[Stored<'_>]) -> Vec<Barrier> {
    // The lanes that say which way their traffic goes, in degrees.
    let lanes: Vec<(&Shape, f64)> = features
        .iter()
        .filter(|feature| feature.class == Class::TrafficLane)
        .filter_map(
            |feature| match marks(&feature.record.attributes).orientation {
                Value::Given(orientation) => Some((feature, orientation.degrees())),
                Value::Absent | Value::Unknown => None,
            },
        )
        .flat_map(|(feature, degrees)| {
            let pieces = feature.pieces.iter();
            pieces.map(move |piece| (&piece.shape, degrees))
        })
        .collect();
    let separations = features
        .iter()
        .flat_map(|feature| separations(feature, &lanes));
    features
        .iter()
        .flat_map(|feature| barriers(feature, features))
        .chain(separations)
        .collect()
}

/// The separation zones and lines, each with the way of the traffic beside it. The check only
/// notes them, and one with no lane to tell that way is left to the note.
fn separations(feature: &Stored<'_>, lanes: &[(&Shape, f64)]) -> Vec<Barrier> {
    if !matches!(
        feature.class,
        Class::TrafficSeparationZone | Class::TrafficSeparationLine
    ) {
        return Vec::new();
    }
    feature
        .pieces
        .iter()
        .filter_map(|piece| {
            Some(Barrier {
                cell: feature.cell.to_owned(),
                bar: Bar::Separation(traffic_beside(&piece.shape, lanes)?),
                shape: piece.shape.clone(),
                bounds: Bounds::of(&piece.shape),
            })
        })
        .collect()
}

/// Which way the traffic goes in the lane nearest to the shape, in degrees: that of the scheme
/// that a separation zone or line is part of.
fn traffic_beside(shape: &Shape, lanes: &[(&Shape, f64)]) -> Option<f64> {
    let corners: &[Point] = match shape {
        Shape::Line(line) => line,
        Shape::Area(rings) => rings.first()?,
        Shape::Point(_) | Shape::Soundings(_) => return None,
    };
    let (longitude, latitude) = corners.first()?.degrees();
    let plane = Plane::at(Position::from_degrees(latitude, longitude).ok()?);
    let apart = |lane: &Shape| {
        corners
            .iter()
            .map(|&corner| {
                let at = plane.xy(corner);
                nearest(&plane, lane, at, at).0
            })
            .fold(f64::INFINITY, f64::min)
    };
    lanes
        .iter()
        .map(|&(lane, degrees)| (apart(lane), degrees))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, degrees)| degrees)
}

/// What the check bars of the feature.
fn barriers(feature: &Stored<'_>, features: &[Stored<'_>]) -> Vec<Barrier> {
    let spans = spans_of(feature, features);
    let kept: Arc<[Shape]> = spans.iter().map(|&shape| shape.clone()).collect();
    let overhead = clearance_under(feature.class, &feature.record.values).map(|clearance| {
        let counted = match clearance {
            Value::Given(clearance) => Some(*clearance),
            Value::Absent | Value::Unknown => None,
        };
        Bar::Overhead(
            counted,
            charted_cable(feature.class, &feature.record.values),
        )
    });
    let kind = || {
        if overhead.is_some() {
            None
        } else if restrictions(feature).0 {
            Some(true)
        } else {
            let directed = marks(feature.record.told()).orientation;
            let lane = feature.class == Class::TrafficLane && matches!(directed, Value::Given(_));
            lane.then_some(false)
        }
    };
    let kind = kind();
    feature
        .pieces
        .iter()
        .filter_map(|piece| {
            let bar = match (&overhead, kind) {
                _ if !spans.is_empty() => Bar::Spanned(Arc::clone(&kept)),
                (Some(Bar::Overhead(clearance, charted)), _) => Bar::Overhead(*clearance, *charted),
                (_, Some(true)) => Bar::Prohibited,
                (_, Some(false)) => Bar::Lane(Box::new(feature.record.clone())),
                _ => return None,
            };
            Some(Barrier {
                cell: feature.cell.to_owned(),
                bar,
                shape: piece.shape.clone(),
                bounds: Bounds::of(&piece.shape),
            })
        })
        .collect()
}
