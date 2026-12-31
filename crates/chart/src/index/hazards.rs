//! The hazards of an area, in a grid, and the distance from a leg to the nearest.

use std::collections::HashMap;

use engine_api::ChartValue;

use super::flat::{Flat, Xy, clip};
use super::mesh::{Triangle, Water};
use crate::cover::{grown, overlap};
use crate::model::{Class, Header};
use crate::pieces::{Point, Shape};
use crate::plane::{along, between, crossing, edge_to_edge, point_to_edge};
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
    /// A rock, wreck or obstruction shallower than this many metres, or of no known depth. Such
    /// a thing is also [`Hazard::Shallow`].
    Danger {
        /// The depth that is needed.
        required: f64,
    },
    /// Such a thing that its own chart surveys poorly: it states there a zone of confidence worse
    /// than B, or none. It is also [`Hazard::Danger`].
    PoorDanger {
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
    /// A rock, wreck or obstruction, by its depth.
    Danger(f64),
    /// [`Kind::Danger`] that its own chart surveys poorly.
    PoorDanger(f64),
    Unsurveyed,
    Structure,
    LitMark,
    UnlitMark,
}

impl Kind {
    fn is(self, wanted: Hazard) -> bool {
        match (self, wanted) {
            (Self::Depth(depth), Hazard::Shallow { required })
            | (Self::Danger(depth), Hazard::Shallow { required } | Hazard::Danger { required })
            | (
                Self::PoorDanger(depth),
                Hazard::Shallow { required }
                | Hazard::Danger { required }
                | Hazard::PoorDanger { required },
            ) => depth < required,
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
        Self::of(rings.iter().map(|ring| flat.line(ring)).collect())
    }

    /// The ring of places of the map.
    fn of(rings: Vec<Vec<Xy>>) -> Self {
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

    /// Adds the parts of the way from `a` to `b` at which it crosses a ring.
    pub(crate) fn crossings(&self, a: Xy, b: Xy, out: &mut Vec<f64>) {
        if !overlap(self.bounds, grown((a, b), 0.0)) {
            return;
        }
        let (low, high) = (self.band(a.y.min(b.y)), self.band(a.y.max(b.y)));
        for band in self.bands.iter().take(high + 1).skip(low) {
            out.extend(band.iter().filter_map(|&(c, d)| crossing(a, b, c, d)));
        }
    }

    /// Whether the box of the ring meets that of the way from `a` to `b`, grown by `by`.
    pub(crate) fn meets(&self, a: Xy, b: Xy, by: f64) -> bool {
        overlap(self.bounds, grown((a, b), by))
    }

    /// Whether the place is inside an odd number of the rings.
    pub(crate) fn holds(&self, at: Xy) -> bool {
        if !overlap(self.bounds, grown((at, at), 0.0)) {
            return false;
        }
        let Some(band) = self.bands.get(self.band(at.y)) else {
            return false;
        };
        let crossings = band
            .iter()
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
        let mut coverage: Vec<(String, u8, Ring)> = features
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
        // The most detailed first, so that the first that holds a place decides its level.
        coverage.sort_by_key(|&(_, usage, _)| std::cmp::Reverse(usage));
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
            .find(|(_, _, ring)| ring.holds(at))
            .map(|&(_, usage, _)| usage)
    }

    /// Whether what the cell says of the place counts, apart from dangers.
    pub(crate) fn decides(&self, cell: &str, at: Xy) -> bool {
        match self.usages.get(cell).copied().flatten() {
            None => true,
            Some(usage) => usage >= self.level(at).unwrap_or(0),
        }
    }

    /// [`Self::decides`] for a place whose level is known.
    pub(crate) fn decides_at(&self, cell: &str, level: u8) -> bool {
        self.usages
            .get(cell)
            .copied()
            .flatten()
            .is_none_or(|usage| usage >= level)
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
    /// The edges in each square, by number: there are millions, and each number is kept small.
    squares: HashMap<(i64, i64), Vec<u32>>,
    /// The box that edges are kept in: west, east, south, north.
    kept: [f64; 4],
    /// The areas whose box meets each coarse square.
    holding: HashMap<(i64, i64), Vec<usize>>,
    detail: Detail,
}

fn square(value: f64) -> i64 {
    value.div_euclid(SQUARE) as i64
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
        Class::DepthArea | Class::DredgedArea => {
            let depth = values.area_depth().unwrap_or(f64::NEG_INFINITY);
            (Kind::Depth(depth), false)
        }
        // Each sounding has its own depth.
        Class::Soundings => (Kind::Depth(f64::NEG_INFINITY), false),
        Class::DepthContour => (Kind::Depth(given(&values.contour_depth)), false),
        Class::UnderwaterRock | Class::Wreck | Class::Obstruction => {
            (Kind::Danger(given(&values.sounding_depth)), true)
        }
        Class::Land | Class::Coastline => (Kind::Land, false),
        Class::UnsurveyedArea => (Kind::Unsurveyed, false),
        class if STRUCTURES.contains(&class) => (Kind::Structure, false),
        class if MARKS.contains(&class) && lit => (Kind::LitMark, false),
        class if MARKS.contains(&class) => (Kind::UnlitMark, false),
        _ => return None,
    })
}

/// The best zone of confidence that is worse than B.
const POOR: u8 = 4;

/// Whether the feature's own cell states no zone of confidence of B or better where it lies, as
/// the route check reads it: the worst that a quality area of the cell holding the thing states.
fn poorly_surveyed(flat: &Flat, features: &[Stored<'_>], feature: &Stored<'_>) -> bool {
    let Some(at) = feature.pieces.iter().find_map(|piece| match &piece.shape {
        Shape::Point(at) => Some(*at),
        Shape::Soundings(soundings) => soundings.first().map(|&(at, _)| at),
        Shape::Line(line) => line.first().copied(),
        Shape::Area(rings) => rings.first().and_then(|ring| ring.first()).copied(),
    }) else {
        return true;
    };
    let at = flat.stored(at);
    features
        .iter()
        .filter(|f| f.class == Class::DataQuality && f.cell == feature.cell)
        .filter(|f| {
            f.pieces.iter().any(|piece| match &piece.shape {
                Shape::Area(rings) => Ring::new(flat, rings).holds(at),
                _ => false,
            })
        })
        .map(|f| match f.record.values.zone_of_confidence {
            ChartValue::Given(zone) => zone,
            ChartValue::Absent | ChartValue::Unknown => u8::MAX,
        })
        .max()
        .is_none_or(|zone| zone >= POOR)
}

/// Answers whether a hazard is near, for one choice of kinds and distance.
pub(crate) struct Nearby<'a> {
    hazards: &'a Hazards,
    wanted: &'a [Hazard],
    within: f64,
    side: f64,
    squares: HashMap<(i64, i64), Vec<(Xy, Xy)>>,
    /// The edge that answered last: places are asked in turn, and it is often near the next.
    last: Option<(Xy, Xy)>,
}

impl Nearby<'_> {
    /// Whether any of the hazards is within the distance of the place.
    pub(crate) fn near(&mut self, at: Xy) -> bool {
        let within = self.within;
        let close = |&(a, b): &(Xy, Xy)| {
            let nearest = between(a, b, along(at, a, b));
            let (dx, dy) = (nearest.x - at.x, nearest.y - at.y);
            dx * dx + dy * dy <= within * within
        };
        if self.last.as_ref().is_some_and(close) {
            return true;
        }
        let square = |value: f64| value.div_euclid(self.side) as i64;
        let found = (square(at.x - within)..=square(at.x + within)).find_map(|x| {
            (square(at.y - within)..=square(at.y + within))
                .find_map(|y| self.squares.get(&(x, y))?.iter().find(|edge| close(edge)))
        });
        if let Some(&edge) = found {
            self.last = Some(edge);
            return true;
        }
        self.hazards.inside(at, self.wanted)
    }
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
            kept: flat.kept(),
            detail: detail.clone(),
        };
        // The boundaries of where charts have data, with the usage of each.
        let finer: Vec<(u8, Xy, Xy)> = features
            .iter()
            .filter(|f| {
                f.class == Class::Coverage
                    && f.record.values.coverage_category == ChartValue::Given(1)
            })
            .flat_map(|f| {
                let usage = detail.usages.get(f.cell).copied().flatten().unwrap_or(0);
                f.pieces
                    .iter()
                    .filter_map(|piece| match &piece.shape {
                        Shape::Area(rings) => Some(rings),
                        _ => None,
                    })
                    .flatten()
                    .flat_map(move |ring| {
                        let ring = flat.line(ring);
                        let next = ring.iter().cycle().skip(1);
                        let edges: Vec<_> = ring
                            .iter()
                            .zip(next)
                            .map(|(&a, &b)| (usage, a, b))
                            .collect();
                        edges
                    })
            })
            .collect();
        for feature in features {
            let lit = MARKS.contains(&feature.class) && shows_light(feature);
            let Some((mut kind, everywhere)) = kind_of(feature, lit) else {
                continue;
            };
            if let Kind::Danger(depth) = kind
                && poorly_surveyed(flat, features, feature)
            {
                kind = Kind::PoorDanger(depth);
            }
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
                        for pair in flat.line(line).windows(2) {
                            if let &[a, b] = pair {
                                built.edge(a, b, kind, cell, detail);
                            }
                        }
                    }
                    Shape::Area(rings) => {
                        let ring = Ring::new(flat, rings);
                        for one in rings {
                            let one = flat.line(one);
                            for (&a, &b) in one.iter().zip(one.iter().cycle().skip(1)) {
                                built.edge(a, b, kind, cell, detail);
                            }
                        }
                        if let Some(cell) = cell {
                            built.finer_edges(&ring, kind, cell, &finer, detail);
                        }
                        built.fill(ring, kind, cell);
                    }
                }
            }
        }
        built
    }

    /// Adds an area that edges have been added for.
    fn fill(&mut self, ring: Ring, kind: Kind, cell: Option<&str>) {
        let [west, east, south, north] = ring.bounds();
        let [kept_west, kept_east, kept_south, kept_north] = self.kept;
        let coarse = |value: f64| value.div_euclid(AREA_SQUARE) as i64;
        for x in coarse(west.max(kept_west))..=coarse(east.min(kept_east)) {
            for y in coarse(south.max(kept_south))..=coarse(north.min(kept_north)) {
                self.holding
                    .entry((x, y))
                    .or_default()
                    .push(self.areas.len());
            }
        }
        self.areas.push(Filled {
            ring,
            kind,
            cell: cell.map(str::to_owned),
        });
    }

    /// Where a finer chart takes over inside an area of a coarser one, the finer chart's
    /// boundary bounds what is left of the area.
    fn finer_edges(
        &mut self,
        ring: &Ring,
        kind: Kind,
        cell: &str,
        finer: &[(u8, Xy, Xy)],
        detail: &Detail,
    ) {
        let Some(usage) = detail.usages.get(cell).copied().flatten() else {
            return;
        };
        for &(of, a, b) in finer {
            if of <= usage || !overlap(grown((a, b), 0.0), ring.bounds()) {
                continue;
            }
            let Some((a, b)) = clip(a, b, self.kept) else {
                continue;
            };
            let length = (b.x - a.x).hypot(b.y - a.y);
            if length == 0.0 {
                continue;
            }
            // A metre to each side of the boundary.
            let (side_x, side_y) = ((a.y - b.y) / length, (b.x - a.x) / length);
            let parts = (length / BIT).ceil().clamp(1.0, BITS);
            for part in 0..parts as u32 {
                let from = between(a, b, f64::from(part) / parts);
                let to = between(a, b, f64::from(part + 1) / parts);
                let middle = between(from, to, 0.5);
                let left = [1.0, -1.0].into_iter().any(|side| {
                    let at = Xy {
                        x: middle.x + side * side_x,
                        y: middle.y + side * side_y,
                    };
                    ring.holds(at) && detail.decides(cell, at)
                });
                if left {
                    self.push(from, to, kind);
                }
            }
        }
    }

    /// Adds the water of the mesh that no depth is charted for, which is a hazard like a depth
    /// area that says it does not know.
    pub(crate) fn unknown_water(&mut self, flat: &Flat, triangles: &[Triangle]) {
        let unknown = |place: Option<usize>| {
            place
                .and_then(|place| triangles.get(place))
                .is_some_and(|t| t.water == Water::Unknown)
        };
        let kind = Kind::Depth(f64::NEG_INFINITY);
        for triangle in triangles.iter().filter(|t| t.water == Water::Unknown) {
            let corners = triangle.corners.map(|at| flat.xy(at));
            let next = corners.iter().cycle().skip(1);
            for ((&a, &b), neighbour) in corners.iter().zip(next).zip(triangle.neighbours) {
                if !unknown(neighbour.map(|n| n as usize)) {
                    self.push(a, b, kind);
                }
            }
            self.fill(Ring::of(vec![corners.to_vec()]), kind, None);
        }
    }

    /// Whether an area of one of the kinds, of a cell that decides there, holds the place.
    fn inside(&self, at: Xy, wanted: &[Hazard]) -> bool {
        let coarse = |value: f64| value.div_euclid(AREA_SQUARE) as i64;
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
        let Some((a, b)) = clip(a, b, self.kept) else {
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
        let Some((a, b)) = clip(a, b, self.kept) else {
            return;
        };
        // The index takes no more positions than this counts.
        let Ok(place) = u32::try_from(self.edges.len()) else {
            return;
        };
        self.edges.push(Edge { a, b, kind });
        for x in square(a.x.min(b.x))..=square(a.x.max(b.x)) {
            for y in square(a.y.min(b.y))..=square(a.y.max(b.y)) {
                self.squares.entry((x, y)).or_default().push(place);
            }
        }
    }

    /// For asking of many places whether a hazard of the kinds is within `within` metres. The
    /// edges of those kinds are listed once, so that no others are looked at for each place.
    pub(crate) fn nearby<'a>(&'a self, wanted: &'a [Hazard], within: f64) -> Nearby<'a> {
        let side = (within / 2.0).max(1.0);
        let square = |value: f64| value.div_euclid(side) as i64;
        let mut squares: HashMap<(i64, i64), Vec<(Xy, Xy)>> = HashMap::new();
        for edge in &self.edges {
            if !wanted.iter().any(|&wanted| edge.kind.is(wanted)) {
                continue;
            }
            let (a, b) = (edge.a, edge.b);
            for x in square(a.x.min(b.x))..=square(a.x.max(b.x)) {
                for y in square(a.y.min(b.y))..=square(a.y.max(b.y)) {
                    squares.entry((x, y)).or_default().push((a, b));
                }
            }
        }
        Nearby {
            hazards: self,
            wanted,
            within,
            side,
            squares,
            last: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn near(&self, at: Xy, wanted: &[Hazard], within: f64) -> bool {
        self.nearby(wanted, within).near(at)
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
        let wide = east.saturating_sub(west).saturating_add(1);
        let high = north.saturating_sub(south).saturating_add(1);
        if wide.saturating_mul(high) > self.squares.len() as i64 {
            (0..self.edges.len()).for_each(&mut take);
        } else {
            for x in west..=east {
                for y in south..=north {
                    self.squares
                        .get(&(x, y))
                        .into_iter()
                        .flatten()
                        .for_each(|&place| take(place as usize));
                }
            }
        }
        nearest
    }
}
