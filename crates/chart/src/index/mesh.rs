//! The mesh: a triangulation along the boundaries of land and depth areas (ADR-0041).

use std::collections::{HashMap, HashSet};

use engine_api::Area;
use geodesy::Position;
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};

use super::flat::{Flat, Xy, clip};
use super::hazards::{Detail, Ring};
use crate::model::Class;
use crate::pieces::Shape;
use crate::plane::{along, between, crossing};
use crate::query::{MARKS, STRUCTURES, Stored};

/// What is at the middle of a triangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Water {
    /// Land.
    Land,
    /// Water of this charted depth in metres, the shallowest that the deciding cells give.
    Depth(f64),
    /// Water of no known depth.
    Unknown,
    /// Unsurveyed water.
    Unsurveyed,
    /// No chart.
    Uncovered,
}

/// A triangle of the mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct Triangle {
    /// Its corners, anticlockwise.
    pub corners: [Position; 3],
    /// The triangle across each edge, from corner 0 to 1, 1 to 2 and 2 to 0.
    /// A mesh is large, and each number is kept small for it.
    pub neighbours: [Option<u32>; 3],
    /// What is at its middle.
    pub water: Water,
}

impl Triangle {
    /// The middle of the triangle.
    #[must_use]
    pub fn middle(&self) -> Position {
        let [a, b, c] = self.corners;
        // Longitudes are taken the short way from the first corner.
        let turned = |other: Position| {
            let step = other.longitude_degrees() - a.longitude_degrees();
            step - 360.0 * (step / 360.0).round()
        };
        let longitude = a.longitude_degrees() + (turned(b) + turned(c)) / 3.0;
        let longitude = longitude - 360.0 * (longitude / 360.0).round();
        let latitude = (a.latitude_degrees() + b.latitude_degrees() + c.latitude_degrees()) / 3.0;
        Position::from_degrees(latitude, longitude).unwrap_or(a)
    }
}

/// The number of buckets along each side of the area, for finding what holds a place.
const BUCKETS: i64 = 64;

/// The areas that say what is at a place.
struct Says<'a> {
    areas: Vec<(&'a str, Class, Option<f64>, Ring)>,
    buckets: HashMap<(i64, i64), Vec<usize>>,
    size: (f64, f64),
}

impl<'a> Says<'a> {
    fn bucket(&self, x: f64, y: f64) -> (i64, i64) {
        let at = |value: f64, size: f64| ((value / size).floor() as i64).clamp(0, BUCKETS - 1);
        (at(x, self.size.0), at(y, self.size.1))
    }

    fn new(flat: &Flat, corner: Xy, features: &[Stored<'a>]) -> Self {
        let size = |side: f64| (side / BUCKETS as f64).max(1.0);
        let mut says = Self {
            areas: Vec::new(),
            buckets: HashMap::new(),
            size: (size(corner.x), size(corner.y)),
        };
        for feature in features {
            let depth = feature.record.values.area_depth();
            if !matches!(
                feature.class,
                Class::Land | Class::UnsurveyedArea | Class::DepthArea | Class::DredgedArea
            ) {
                continue;
            }
            for piece in feature.pieces {
                let Shape::Area(rings) = &piece.shape else {
                    continue;
                };
                let ring = Ring::new(flat, rings);
                let [west, east, south, north] = ring.bounds();
                let (first, last) = (says.bucket(west, south), says.bucket(east, north));
                for x in first.0..=last.0 {
                    for y in first.1..=last.1 {
                        says.buckets
                            .entry((x, y))
                            .or_default()
                            .push(says.areas.len());
                    }
                }
                says.areas.push((feature.cell, feature.class, depth, ring));
            }
        }
        says
    }

    fn at(&self, at: Xy, detail: &Detail) -> Water {
        let Some(level) = detail.level(at) else {
            return Water::Uncovered;
        };
        let mut unsurveyed = false;
        let mut unknown = false;
        let mut shallowest: Option<f64> = None;
        for &place in self
            .buckets
            .get(&self.bucket(at.x, at.y))
            .into_iter()
            .flatten()
        {
            let Some((cell, class, depth, ring)) = self.areas.get(place) else {
                continue;
            };
            if !ring.holds(at) || !detail.decides_at(cell, level) {
                continue;
            }
            match (class, depth) {
                (Class::Land, _) => return Water::Land,
                (Class::UnsurveyedArea, _) => unsurveyed = true,
                (_, None) => unknown = true,
                (_, Some(depth)) => {
                    shallowest = Some(shallowest.map_or(*depth, |s| s.min(*depth)));
                }
            }
        }
        match shallowest {
            _ if unsurveyed => Water::Unsurveyed,
            Some(depth) if !unknown => Water::Depth(depth),
            _ => Water::Unknown,
        }
    }
}

type Cdt = ConstrainedDelaunayTriangulation<Point2<f64>>;

/// The place to the centimetre, so that a position shared by two boundaries is one.
fn snapped(at: Xy) -> Point2<f64> {
    let snap = |value: f64| (value * 100.0).round() / 100.0;
    Point2::new(snap(at.x), snap(at.y))
}

/// The side of a square of the grid that crossing boundaries are looked for in, in metres.
const SQUARE: f64 = 200.0;

/// The longest piece of a boundary in the mesh, in metres.
const PIECE: f64 = 500.0;

/// The most pieces of one boundary: 2,000 km, far past the widest area. A count that is computed
/// is bounded, so that nothing can fill the memory.
const MOST_PIECES: f64 = 4_096.0;

/// The most boundaries in one square: beyond it the comparing of each with each would not end.
const CROWDED: usize = 5_000;

/// The places of boundaries in squares, and the pieces they are cut into, that are allowed: a number for each boundary, as a short
/// one takes one to three squares, and some to spare for long ones, up to a limit. Boundaries
/// that would fill the memory with squares are refused, and few boundaries take little of it
/// however long they are.
const PLACES_EACH: u64 = 8;
const SPARE_PLACES: u64 = 1 << 20;
const MOST_PLACES: u64 = 4 * super::MAX_POSITIONS as u64;

/// The most places, or pieces, that this many boundaries may take.
fn allowed(boundaries: usize) -> u64 {
    PLACES_EACH
        .saturating_mul(boundaries as u64)
        .saturating_add(SPARE_PLACES)
        .min(MOST_PLACES)
}

/// How far beside a square, in metres, a segment still counts as passing through it, so that
/// rounding cannot hide a crossing at the side of one.
const SLACK: f64 = 0.01;

/// The square of the grid that a coordinate is in. Not `div_euclid`, which takes a remainder of the
/// numbers as well and is slow.
fn square(value: f64) -> i64 {
    (value / SQUARE).floor() as i64
}

/// Each segment in the squares it passes through, column by column: not in all those of the box
/// around it, which for a long slanting one are millions. None when there are too many.
fn gridded(segments: &[(Xy, Xy)]) -> Option<HashMap<(i64, i64), Vec<usize>>> {
    let mut squares: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut left = allowed(segments.len());
    for (place, &(a, b)) in segments.iter().enumerate() {
        let (west, east) = (a.x.min(b.x), a.x.max(b.x));
        let (first, last) = (square(west), square(east));
        for x in first..=last {
            // A column costs too, so that the walk ends even where it holds no place.
            left = left.checked_sub(1)?;
            // The ends of the part of the segment in this column.
            let height = |side: f64| {
                if east > west {
                    a.y + (side.clamp(west, east) - a.x) / (b.x - a.x) * (b.y - a.y)
                } else {
                    a.y
                }
            };
            let (one, other) = if east > west {
                let side = x as f64 * SQUARE;
                (height(side - SLACK), height(side + SQUARE + SLACK))
            } else {
                (a.y, b.y)
            };
            let low = square(one.min(other) - SLACK);
            let high = square(one.max(other) + SLACK);
            for y in low..=high {
                // One at a time, so that no count worked out beforehand can be wrong.
                left = left.checked_sub(1)?;
                squares.entry((x, y)).or_default().push(place);
            }
        }
    }
    Some(squares)
}

/// Each boundary once, by its ends to the centimetre in either direction: areas that touch each
/// give the boundary between them, and so do the cells that cover the same water.
fn distinct(segments: &[(Xy, Xy)]) -> Vec<(Xy, Xy)> {
    let end = |at: Xy| {
        let at = snapped(at);
        ((at.x * 100.0).round() as i64, (at.y * 100.0).round() as i64)
    };
    let mut seen = HashSet::with_capacity(segments.len());
    segments
        .iter()
        .copied()
        .filter(|&(a, b)| {
            let (a, b) = (end(a), end(b));
            seen.insert((a.min(b), a.max(b)))
        })
        .collect()
}

/// The segments cut where they cross each other, so that `spade` is left only the crossings that
/// rounding makes, and the number of them is bounded by [`CROWDED`].
pub(super) fn uncrossed(segments: &[(Xy, Xy)]) -> Option<Vec<(Xy, Xy)>> {
    let squares = gridded(segments)?;
    if squares.values().any(|here| here.len() > CROWDED) {
        return None;
    }
    let mut cuts: Vec<Vec<f64>> = vec![Vec::new(); segments.len()];
    // The box of each segment of a square, from west to east, so that only segments whose boxes
    // meet are compared. Rounding may leave the boxes of two that cross just apart.
    const APART: f64 = 0.001;
    let mut boxes: Vec<(f64, f64, f64, f64, usize)> = Vec::new();
    for ((x, y), here) in &squares {
        boxes.clear();
        boxes.extend(here.iter().filter_map(|&place| {
            let &(a, b) = segments.get(place)?;
            let (west, east) = (a.x.min(b.x), a.x.max(b.x));
            Some((west, east, a.y.min(b.y), a.y.max(b.y), place))
        }));
        boxes.sort_unstable_by(|one, other| one.0.total_cmp(&other.0));
        for (i, &(_, east, south, north, one)) in boxes.iter().enumerate() {
            for &(west, _, other_south, other_north, other) in boxes.iter().skip(i + 1) {
                if west > east + APART {
                    break;
                }
                if other_south > north + APART || south > other_north + APART {
                    continue;
                }
                // In the order of the segments, which says from which of them the place of a
                // crossing is worked out.
                let (one, other) = (one.min(other), one.max(other));
                let (Some(&(a, b)), Some(&(c, d))) = (segments.get(one), segments.get(other))
                else {
                    continue;
                };
                let Some(t) = crossing(a, b, c, d) else {
                    continue;
                };
                let at = between(a, b, t);
                // Once, in the square that holds the crossing.
                if (square(at.x), square(at.y)) != (*x, *y) {
                    continue;
                }
                for (place, t, from, to) in [(one, t, a, b), (other, along(at, c, d), c, d)] {
                    // Neighbouring edges and the boundary that two areas share touch at their
                    // ends, where there is nothing to cut.
                    let inside = [from, to].iter().all(|end| {
                        let (dx, dy) = (end.x - at.x, end.y - at.y);
                        dx * dx + dy * dy > 0.01 * 0.01
                    });
                    if let Some(cuts) = cuts.get_mut(place).filter(|_| inside) {
                        cuts.push(t);
                    }
                }
            }
        }
    }
    let mut parts = Vec::with_capacity(segments.len());
    let mut left = allowed(segments.len());
    for (&(a, b), mut cuts) in segments.iter().zip(cuts) {
        cuts.sort_by(f64::total_cmp);
        cuts.push(1.0);
        let mut from = a;
        for t in cuts {
            let to = between(a, b, t);
            let pieces = ((to.x - from.x).hypot(to.y - from.y) / PIECE)
                .ceil()
                .clamp(1.0, MOST_PIECES) as u32;
            let mut at = from;
            for piece in 1..=pieces {
                left = left.checked_sub(1)?;
                let next = between(from, to, f64::from(piece) / f64::from(pieces));
                parts.push((at, next));
                at = next;
            }
            from = to;
        }
    }
    Some(parts)
}

/// The triangulation that has the segments as edges, each once. All positions go in first and the edges
/// after. A part that rounding still makes cross an edge is split where they cross. None when
/// boundaries are too crowded to compare.
pub(super) fn triangulate(segments: &[(Xy, Xy)], corners: [Xy; 4]) -> Option<Cdt> {
    let mut cdt = Cdt::new();
    // The corners of the area, so that water with no boundary near is meshed too.
    for corner in corners {
        // A place that is not finite is refused, and there is none.
        let _ = cdt.insert(snapped(corner));
    }
    let parts = uncrossed(&distinct(segments))?;
    // Each position once, in strips from south to north that are gone along in turn, so that
    // each is near the one before and `spade` finds its place at once. Sorted with the ends of
    // the parts that are there, so that each end gets its vertex without being looked for.
    let key = |at: Point2<f64>| {
        let strip = (at.x / SQUARE).floor() as i64;
        let along = (at.y * 100.0).round() as i64;
        let along = if strip % 2 == 0 { along } else { -along };
        (strip, along, (at.x * 100.0).round() as i64)
    };
    let mut ends: Vec<_> = parts
        .iter()
        .flat_map(|&(a, b)| [a, b])
        .enumerate()
        .map(|(end, at)| (key(snapped(at)), end, snapped(at)))
        .collect();
    ends.sort_unstable_by_key(|&(key, end, _)| (key, end));
    let mut handles = vec![None; ends.len()];
    for here in ends.chunk_by(|one, other| one.0 == other.0) {
        let vertex = here.first().and_then(|&(_, _, at)| cdt.insert(at).ok());
        for &(_, end, _) in here {
            if let Some(handle) = handles.get_mut(end) {
                *handle = vertex;
            }
        }
    }
    let edges: Vec<_> = handles
        .as_chunks::<2>()
        .0
        .iter()
        .filter_map(|pair| match *pair {
            [Some(from), Some(to)] => Some((from, to)),
            _ => None,
        })
        .collect();
    for (from, to) in edges {
        if from != to {
            cdt.add_constraint_and_split(from, to, |at| at);
        }
    }
    Some(cdt)
}

/// What is at each triangle, in the order of the faces.
///
/// Every boundary of an area that says what is somewhere is an edge of the triangulation, so all
/// triangles that are reached from one another without crossing such an edge are alike. Only the
/// middle of the largest of them is asked, which is the one furthest from where rounding to the
/// centimetre could put it on the other side of a boundary.
fn water(cdt: &Cdt, says: &Says<'_>, detail: &Detail) -> Vec<Water> {
    let mut regions = vec![None; cdt.num_all_faces()];
    let mut largest: Vec<(f64, Xy)> = Vec::new();
    let mut reached = Vec::new();
    for start in cdt.inner_faces() {
        if regions.get(start.fix().index()) != Some(&None) {
            continue;
        }
        let region = largest.len();
        largest.push((f64::NEG_INFINITY, Xy { x: 0.0, y: 0.0 }));
        reached.push(start.fix());
        if let Some(place) = regions.get_mut(start.fix().index()) {
            *place = Some(region);
        }
        while let Some(face) = reached.pop() {
            let face = cdt.face(face);
            let [a, b, c] = face.positions();
            let area = ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs();
            if let Some(best) = largest.get_mut(region).filter(|best| area > best.0) {
                *best = (
                    area,
                    Xy {
                        x: (a.x + b.x + c.x) / 3.0,
                        y: (a.y + b.y + c.y) / 3.0,
                    },
                );
            }
            for edge in face.adjacent_edges() {
                if edge.is_constraint_edge() {
                    continue;
                }
                let Some(next) = edge.rev().face().as_inner() else {
                    continue;
                };
                if let Some(place @ None) = regions.get_mut(next.fix().index()) {
                    *place = Some(region);
                    reached.push(next.fix());
                }
            }
        }
    }
    let said: Vec<Water> = largest.iter().map(|&(_, at)| says.at(at, detail)).collect();
    cdt.inner_faces()
        .map(|face| {
            regions
                .get(face.fix().index())
                .copied()
                .flatten()
                .and_then(|region| said.get(region).copied())
                .unwrap_or(Water::Uncovered)
        })
        .collect()
}

pub(crate) fn build(
    flat: &Flat,
    area: &Area,
    features: &[Stored<'_>],
    detail: &Detail,
    halted: &dyn Fn() -> bool,
) -> Option<Vec<Triangle>> {
    let Ok(corner) = Position::from_degrees(area.north, area.east) else {
        return Some(Vec::new());
    };
    let corner = flat.xy(corner);
    let mut segments = Vec::new();
    // Places of the mesh that no boundary gives, by which a way goes round a thing.
    let mut places = Vec::new();
    for feature in features {
        let says = matches!(
            feature.class,
            Class::Land
                | Class::UnsurveyedArea
                | Class::DepthArea
                | Class::DredgedArea
                | Class::Coverage
        );
        // What a way goes round, or along the edge of: the router needs places beside each.
        let thing = STRUCTURES.contains(&feature.class)
            || MARKS.contains(&feature.class)
            || matches!(
                feature.class,
                Class::UnderwaterRock
                    | Class::Wreck
                    | Class::Obstruction
                    | Class::TrafficSeparationZone
                    | Class::TrafficSeparationLine
            );
        if !says && !thing {
            continue;
        }
        for piece in feature.pieces {
            match &piece.shape {
                Shape::Area(rings) => {
                    for ring in rings {
                        let ring = flat.line(ring);
                        for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                            segments.extend(clip(a, b, flat.area()));
                        }
                    }
                }
                Shape::Line(line) if thing => {
                    let line = flat.line(line);
                    for (&a, &b) in line.iter().zip(line.iter().skip(1)) {
                        segments.extend(clip(a, b, flat.area()));
                    }
                }
                Shape::Point(at) if thing => {
                    places.extend(flat.line(std::slice::from_ref(at)));
                }
                Shape::Line(_) | Shape::Point(_) | Shape::Soundings(_) => {}
            }
        }
    }

    // None where halted: the caller asks that before it reads anything into it.
    if halted() {
        return None;
    }
    let mut cdt = triangulate(
        &segments,
        [
            (0.0, 0.0),
            (corner.x, 0.0),
            (corner.x, corner.y),
            (0.0, corner.y),
        ]
        .map(|(x, y)| Xy { x, y }),
    )?;
    if halted() {
        return None;
    }
    // Given back before the triangles are made: with them it is the most that is held.
    drop(segments);
    // In strips gone along from south to north, so that `spade` finds each place at once.
    places.retain(|at| (0.0..=corner.x).contains(&at.x) && (0.0..=corner.y).contains(&at.y));
    places.sort_by(|a, b| {
        let strip = |at: &Xy| (at.x / SQUARE).floor();
        strip(a)
            .total_cmp(&strip(b))
            .then_with(|| a.y.total_cmp(&b.y))
    });
    for at in places {
        // A place that is not finite is refused, and there is none.
        let _ = cdt.insert(snapped(at));
    }

    let says = Says::new(flat, corner, features);
    // The number of each triangle, by the index of its face.
    let mut numbers = vec![None; cdt.num_all_faces()];
    for (number, face) in cdt.inner_faces().enumerate() {
        if let Some(place) = numbers.get_mut(face.fix().index()) {
            *place = Some(number);
        }
    }
    let number_of = |index: usize| numbers.get(index).copied().flatten();
    let water = water(&cdt, &says, detail);
    let triangles = cdt
        .inner_faces()
        .zip(water)
        .filter_map(|(face, water)| {
            let points = face.vertices().map(|v| v.position());
            let [a, b, c] = points.map(|p| flat.back(Xy { x: p.x, y: p.y }));
            let neighbours = face.adjacent_edges().map(|edge| {
                let number = number_of(edge.rev().face().as_inner()?.fix().index())?;
                u32::try_from(number).ok()
            });
            Some(Triangle {
                corners: [a?, b?, c?],
                neighbours,
                water,
            })
        })
        .collect();
    Some(triangles)
}
