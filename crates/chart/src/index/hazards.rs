//! The hazards of an area, in a grid, and the distance from a leg to the nearest.

use std::collections::HashMap;

use engine_api::ChartValue;

use super::flat::{Flat, Xy};
use crate::model::{Class, Header};
use crate::pieces::{Point, Shape};
use crate::plane::{between, edge_to_edge, point_to_edge};
use crate::query::{MARKS, STRUCTURES, Stored, usage_of};

/// The side of a square of the grid, in metres.
const SQUARE: f64 = 500.0;

/// The side of a square in which the areas that may hold a place are listed, in metres. Coarser
/// than for edges, because an area can be as wide as the whole index.
const AREA_SQUARE: f64 = 2000.0;

/// The longest part of an edge of a less detailed cell that is kept or left out whole.
const BIT: f64 = 100.0;

/// The most parts that one edge is cut into.
const BITS: f64 = 100_000.0;

/// How far apart a light and its mark may be charted.
const SAME_PLACE: f64 = 1.0;

/// A kind of hazard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hazard {
    /// Land and coastline.
    Land,
    /// Water shallower than this many metres, or of no known depth.
    Shallow {
        /// The depth that is needed.
        required: f64,
    },
    /// Unsurveyed water.
    Unsurveyed,
    /// A structure in the water.
    Structure,
    /// A mark with a light, or a light.
    LitMark,
    /// A mark with no light.
    UnlitMark,
}

/// The kind and depth of one item; an unknown depth is below every other.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Land,
    Depth(f64),
    Unsurveyed,
    Structure,
    LitMark,
    UnlitMark,
}

impl Kind {
    fn is(self, wanted: Hazard) -> bool {
        match (self, wanted) {
            (Self::Depth(depth), Hazard::Shallow { required }) => depth < required,
            (Self::Land, Hazard::Land)
            | (Self::Unsurveyed, Hazard::Unsurveyed)
            | (Self::Structure, Hazard::Structure)
            | (Self::LitMark, Hazard::LitMark)
            | (Self::UnlitMark, Hazard::UnlitMark) => true,
            _ => false,
        }
    }
}

/// Rings on the map, with the box that holds them: west, east, south, north. The edges are
/// also kept in bands from south to north, because a depth area can have many thousands of them
/// and a place is looked for in it for every triangle.
#[derive(Debug, Clone)]
pub(crate) struct Ring {
    bands: Vec<Vec<(Xy, Xy)>>,
    bounds: [f64; 4],
}

/// The most bands of a ring.
const BANDS: usize = 512;

impl Ring {
    pub(crate) fn new(flat: &Flat, rings: &[Vec<Point>]) -> Self {
        let rings: Vec<Vec<Xy>> = rings
            .iter()
            .map(|ring| ring.iter().map(|&at| flat.stored(at)).collect())
            .collect();
        let bounds = rings.iter().flatten().fold(
            [
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ],
            |b, at| {
                [
                    b[0].min(at.x),
                    b[1].max(at.x),
                    b[2].min(at.y),
                    b[3].max(at.y),
                ]
            },
        );
        let edges = rings.iter().map(Vec::len).sum::<usize>();
        let mut ring = Self {
            bands: vec![Vec::new(); (edges / 8).clamp(1, BANDS)],
            bounds,
        };
        for points in &rings {
            for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
                let (low, high) = (ring.band(a.y.min(b.y)), ring.band(a.y.max(b.y)));
                for band in ring.bands.iter_mut().take(high + 1).skip(low) {
                    band.push((a, b));
                }
            }
        }
        ring
    }

    /// The band that holds the northing, or the nearest one.
    fn band(&self, y: f64) -> usize {
        let [_, _, south, north] = self.bounds;
        let last = self.bands.len().saturating_sub(1);
        // A ring with no height has one band.
        (((y - south) / (north - south) * self.bands.len() as f64) as usize).min(last)
    }

    /// Whether the place is inside an odd number of the rings.
    pub(crate) fn holds(&self, at: Xy) -> bool {
        let [west, east, south, north] = self.bounds;
        if at.x < west || at.x > east || at.y < south || at.y > north {
            return false;
        }
        let crossings = self
            .bands
            .get(self.band(at.y))
            .into_iter()
            .flatten()
            .filter(|(a, b)| {
                (a.y > at.y) != (b.y > at.y)
                    && at.x < a.x + (at.y - a.y) / (b.y - a.y) * (b.x - a.x)
            })
            .count();
        crossings % 2 == 1
    }

    pub(crate) fn bounds(&self) -> [f64; 4] {
        self.bounds
    }
}

/// Which cells decide what is at a place: the most detailed that cover it (SPEC-0191).
#[derive(Debug, Clone)]
pub(crate) struct Detail {
    coverage: Vec<(String, u8, Ring)>,
    usages: HashMap<String, Option<u8>>,
}

impl Detail {
    pub(crate) fn new(flat: &Flat, features: &[Stored<'_>], cells: &[Header]) -> Self {
        let coverage = features
            .iter()
            .filter(|f| {
                f.class == Class::Coverage
                    && f.record.values.coverage_category == ChartValue::Given(1)
            })
            .flat_map(|f| {
                let usage = usage_of(cells, f.cell).unwrap_or(0);
                f.pieces.iter().filter_map(move |piece| match &piece.shape {
                    Shape::Area(rings) => Some((f.cell.to_owned(), usage, Ring::new(flat, rings))),
                    _ => None,
                })
            })
            .collect();
        let usages = cells
            .iter()
            .map(|cell| (cell.name.clone(), usage_of(cells, &cell.name)))
            .collect();
        Self { coverage, usages }
    }

    /// The highest usage of the cells that cover the place, if any does.
    pub(crate) fn level(&self, at: Xy) -> Option<u8> {
        self.coverage
            .iter()
            .filter(|(_, _, ring)| ring.holds(at))
            .map(|&(_, usage, _)| usage)
            .max()
    }

    /// Whether what the cell says of the place counts, apart from dangers.
    pub(crate) fn decides(&self, cell: &str, at: Xy) -> bool {
        match self.usages.get(cell).copied().flatten() {
            None => true,
            Some(usage) => usage >= self.level(at).unwrap_or(0),
        }
    }
}

#[derive(Debug)]
struct Edge {
    a: Xy,
    b: Xy,
    kind: Kind,
}

#[derive(Debug)]
struct Filled {
    ring: Ring,
    kind: Kind,
    /// The cell whose word it is, unless it is a danger, which counts wherever it is.
    cell: Option<String>,
}

#[derive(Debug)]
pub(crate) struct Hazards {
    edges: Vec<Edge>,
    areas: Vec<Filled>,
    squares: HashMap<(i64, i64), Vec<usize>>,
    /// The areas whose box meets each coarse square.
    holding: HashMap<(i64, i64), Vec<usize>>,
    detail: Detail,
}

fn square(value: f64) -> i64 {
    (value / SQUARE).floor() as i64
}

fn given(value: &ChartValue<f64>) -> f64 {
    match value {
        ChartValue::Given(depth) => *depth,
        ChartValue::Absent | ChartValue::Unknown => f64::NEG_INFINITY,
    }
}

/// The kind of the feature and whether it counts from every cell.
fn kind_of(feature: &Stored<'_>, lit: bool) -> Option<(Kind, bool)> {
    let values = &feature.record.values;
    Some(match feature.class {
        Class::DepthArea | Class::DredgedArea => (Kind::Depth(given(&values.depth_from)), false),
        Class::DepthContour => (Kind::Depth(given(&values.contour_depth)), false),
        Class::UnderwaterRock | Class::Wreck | Class::Obstruction => {
            (Kind::Depth(given(&values.sounding_depth)), true)
        }
        Class::Land | Class::Coastline => (Kind::Land, false),
        Class::UnsurveyedArea => (Kind::Unsurveyed, false),
        class if STRUCTURES.contains(&class) => (Kind::Structure, false),
        class if MARKS.contains(&class) && lit => (Kind::LitMark, false),
        class if MARKS.contains(&class) => (Kind::UnlitMark, false),
        _ => return None,
    })
}

impl Hazards {
    pub(crate) fn build(flat: &Flat, features: &[Stored<'_>], detail: &Detail) -> Self {
        let lights: Vec<Xy> = features
            .iter()
            .filter(|f| f.class == Class::Light)
            .flat_map(|f| f.pieces)
            .filter_map(|piece| match piece.shape {
                Shape::Point(at) => Some(flat.stored(at)),
                _ => None,
            })
            .collect();
        let shows_light = |f: &Stored<'_>| {
            f.class == Class::Light
                || f.pieces.iter().any(|piece| match piece.shape {
                    Shape::Point(at) => {
                        let at = flat.stored(at);
                        lights
                            .iter()
                            .any(|l| (l.x - at.x).hypot(l.y - at.y) <= SAME_PLACE)
                    }
                    _ => false,
                })
        };
        let mut built = Self {
            edges: Vec::new(),
            areas: Vec::new(),
            squares: HashMap::new(),
            holding: HashMap::new(),
            detail: Detail {
                coverage: Vec::new(),
                usages: HashMap::new(),
            },
        };
        for feature in features {
            let lit = MARKS.contains(&feature.class) && shows_light(feature);
            let Some((kind, everywhere)) = kind_of(feature, lit) else {
                continue;
            };
            let cell = (!everywhere).then_some(feature.cell);
            for piece in feature.pieces {
                match &piece.shape {
                    Shape::Point(at) => {
                        let at = flat.stored(*at);
                        built.edge(at, at, kind, cell, detail);
                    }
                    Shape::Soundings(soundings) => {
                        for &(at, depth) in soundings {
                            let at = flat.stored(at);
                            built.edge(at, at, Kind::Depth(depth), cell, detail);
                        }
                    }
                    Shape::Line(line) => {
                        for pair in line.windows(2) {
                            if let &[a, b] = pair {
                                let (a, b) = (flat.stored(a), flat.stored(b));
                                built.edge(a, b, kind, cell, detail);
                            }
                        }
                    }
                    Shape::Area(rings) => {
                        let ring = Ring::new(flat, rings);
                        for one in rings {
                            for (&a, &b) in one.iter().zip(one.iter().cycle().skip(1)) {
                                let (a, b) = (flat.stored(a), flat.stored(b));
                                built.edge(a, b, kind, cell, detail);
                            }
                        }
                        let [west, east, south, north] = ring.bounds();
                        let coarse = |value: f64| (value / AREA_SQUARE).floor() as i64;
                        for x in coarse(west)..=coarse(east) {
                            for y in coarse(south)..=coarse(north) {
                                built
                                    .holding
                                    .entry((x, y))
                                    .or_default()
                                    .push(built.areas.len());
                            }
                        }
                        built.areas.push(Filled {
                            ring,
                            kind,
                            cell: cell.map(str::to_owned),
                        });
                    }
                }
            }
        }
        built.detail = detail.clone();
        built
    }

    /// Whether an area of one of the kinds, of a cell that decides there, holds the place.
    fn inside(&self, at: Xy, wanted: &[Hazard]) -> bool {
        let coarse = |value: f64| (value / AREA_SQUARE).floor() as i64;
        self.holding
            .get(&(coarse(at.x), coarse(at.y)))
            .into_iter()
            .flatten()
            .filter_map(|&place| self.areas.get(place))
            .any(|area| {
                wanted.iter().any(|&wanted| area.kind.is(wanted))
                    && area.ring.holds(at)
                    && area
                        .cell
                        .as_deref()
                        .is_none_or(|cell| self.detail.decides(cell, at))
            })
    }

    /// Adds an edge, or of a less detailed cell the parts of it that no finer cell covers.
    fn edge(&mut self, a: Xy, b: Xy, kind: Kind, cell: Option<&str>, detail: &Detail) {
        let finest = detail.coverage.iter().map(|&(_, usage, _)| usage).max();
        let usage = cell.and_then(|cell| detail.usages.get(cell).copied().flatten());
        let less = usage.is_some_and(|usage| finest.is_some_and(|finest| usage < finest));
        let (Some(cell), true) = (cell, less) else {
            self.push(a, b, kind);
            return;
        };
        let parts = ((b.x - a.x).hypot(b.y - a.y) / BIT).ceil().clamp(1.0, BITS);
        for part in 0..parts as u32 {
            let from = between(a, b, f64::from(part) / parts);
            let to = between(a, b, f64::from(part + 1) / parts);
            // Kept unless both ends are of a finer chart.
            if detail.decides(cell, from) || detail.decides(cell, to) {
                self.push(from, to, kind);
            }
        }
    }

    fn push(&mut self, a: Xy, b: Xy, kind: Kind) {
        let place = self.edges.len();
        self.edges.push(Edge { a, b, kind });
        for x in square(a.x.min(b.x))..=square(a.x.max(b.x)) {
            for y in square(a.y.min(b.y))..=square(a.y.max(b.y)) {
                self.squares.entry((x, y)).or_default().push(place);
            }
        }
    }

    /// Whether any hazard of the kinds is within `within` metres of the place. It stops at the
    /// first one, which is what makes it cheap enough to ask for every triangle.
    pub(crate) fn near(&self, at: Xy, wanted: &[Hazard], within: f64) -> bool {
        let close = |place: &usize| {
            self.edges.get(*place).is_some_and(|edge| {
                wanted.iter().any(|&wanted| edge.kind.is(wanted))
                    && point_to_edge(at, edge.a, edge.b) <= within
            })
        };
        self.inside(at, wanted)
            || (square(at.x - within)..=square(at.x + within)).any(|x| {
                (square(at.y - within)..=square(at.y + within))
                    .any(|y| self.squares.get(&(x, y)).into_iter().flatten().any(close))
            })
    }

    pub(crate) fn distance(&self, from: Xy, to: Xy, wanted: Hazard, within: f64) -> Option<f64> {
        if self.inside(from, &[wanted]) || self.inside(to, &[wanted]) {
            return Some(0.0);
        }
        let mut nearest: Option<f64> = None;
        let mut take = |place: usize| {
            let Some(edge) = self.edges.get(place) else {
                return;
            };
            if !edge.kind.is(wanted) {
                return;
            }
            let distance = if edge.a == edge.b {
                point_to_edge(edge.a, from, to)
            } else {
                edge_to_edge(edge.a, edge.b, from, to)
            };
            if distance <= within && nearest.is_none_or(|n| distance < n) {
                nearest = Some(distance);
            }
        };
        let (west, east) = (
            square(from.x.min(to.x) - within),
            square(from.x.max(to.x) + within),
        );
        let (south, north) = (
            square(from.y.min(to.y) - within),
            square(from.y.max(to.y) + within),
        );
        let wide = (east - west).saturating_add(1);
        let high = (north - south).saturating_add(1);
        if wide.saturating_mul(high) > self.squares.len() as i64 {
            (0..self.edges.len()).for_each(&mut take);
        } else {
            for x in west..=east {
                for y in south..=north {
                    self.squares
                        .get(&(x, y))
                        .into_iter()
                        .flatten()
                        .for_each(|&place| take(place));
                }
            }
        }
        nearest
    }
}
