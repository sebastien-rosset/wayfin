//! The geometry of a feature as the chart store keeps it (SPEC-0187): pieces in integers of 1e-7
//! degrees, long lines and large areas cut so that each piece has a small box, and nothing across
//! the 180° meridian.

mod area;
pub(crate) mod bytes;
mod topology;

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use geodesy::Position;

use crate::model::{Cell, EdgeUse, Feature, Geometry, Quality, Value};

pub use area::{covers, cut_area};
pub use bytes::{decode, encode};
pub use topology::{
    EdgeRef, Runs, Topology, decode_runs, edge_line, edge_quality, encode_runs, runs,
};

/// The most positions of a piece of a line, and the most soundings of a piece.
pub const LINE_POSITIONS: usize = 64;
/// The most positions of a piece of an area, where it can be cut to that.
pub const AREA_POSITIONS: usize = 256;

/// The units in a degree.
const UNITS: f64 = 1e7;
/// 180 degrees.
pub(crate) const HALF_TURN: i32 = 1_800_000_000;
/// 90 degrees.
pub(crate) const QUARTER_TURN: i32 = 900_000_000;

/// A position in units of 1e-7 degrees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Point {
    /// East of Greenwich, -180 to 180 degrees.
    pub longitude: i32,
    /// North of the equator, -90 to 90 degrees.
    pub latitude: i32,
}

/// A box, its edges included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    /// Its western edge.
    pub west: i32,
    /// Its eastern edge, not less than the western.
    pub east: i32,
    /// Its southern edge.
    pub south: i32,
    /// Its northern edge.
    pub north: i32,
}

/// The positions of one piece.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// One position.
    Point(Point),
    /// Positions with their depths in metres.
    Soundings(Vec<(Point, f64)>),
    /// A run of a line.
    Line(Vec<Point>),
    /// Part of an area: its rings, none repeating its first position. A place is in it when it is
    /// inside an odd number of them.
    Area(Vec<Vec<Point>>),
}

/// Part of the geometry of a feature.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    /// Where it is.
    pub shape: Shape,
    /// How good the positions of a point, soundings or a line are; of an area, nothing: see
    /// [`qualities`].
    pub quality: Quality,
}

impl Point {
    /// The nearest unit to the position.
    #[must_use]
    pub fn new(position: Position) -> Self {
        let unit = |degrees: f64| (degrees * UNITS).round() as i32;
        Self {
            longitude: unit(position.longitude_degrees()),
            latitude: unit(position.latitude_degrees()),
        }
    }

    /// Its longitude and latitude in degrees.
    #[must_use]
    pub fn degrees(self) -> (f64, f64) {
        (
            f64::from(self.longitude) / UNITS,
            f64::from(self.latitude) / UNITS,
        )
    }
}

impl Shape {
    /// The box of the positions, if there is one.
    #[must_use]
    pub fn bounds(&self) -> Option<Bounds> {
        let mut bounds: Option<Bounds> = None;
        let mut take = |at: Point| {
            let b = bounds.get_or_insert(Bounds {
                west: at.longitude,
                east: at.longitude,
                south: at.latitude,
                north: at.latitude,
            });
            b.west = b.west.min(at.longitude);
            b.east = b.east.max(at.longitude);
            b.south = b.south.min(at.latitude);
            b.north = b.north.max(at.latitude);
        };
        match self {
            Self::Point(at) => take(*at),
            Self::Soundings(soundings) => soundings.iter().for_each(|s| take(s.0)),
            Self::Line(run) => run.iter().copied().for_each(take),
            Self::Area(rings) => rings.iter().flatten().copied().for_each(take),
        }
        bounds
    }
}

/// The line as runs of at most [`LINE_POSITIONS`], each starting with the last position of the
/// one before, and cut at the 180° meridian.
#[must_use]
pub fn cut_line(line: &[Point]) -> Vec<Vec<Point>> {
    let turn = 2 * i64::from(HALF_TURN);
    let mut runs = Vec::new();
    let mut run: Vec<Point> = Vec::new();
    for &next in line {
        if let Some(&last) = run.last() {
            let step = i64::from(next.longitude) - i64::from(last.longitude);
            if step.abs() > i64::from(HALF_TURN) {
                // The shorter way goes over the meridian, on the side of the last position.
                let side = if step < 0 { HALF_TURN } else { -HALF_TURN };
                let whole = step - turn * step.signum();
                let part = (i64::from(side) - i64::from(last.longitude)) as f64 / whole as f64;
                let rise = i64::from(next.latitude) - i64::from(last.latitude);
                let latitude = last.latitude + (part * rise as f64).round() as i32;
                let on = |longitude| Point {
                    longitude,
                    latitude,
                };
                if last != on(side) {
                    run.push(on(side));
                }
                runs.push(std::mem::take(&mut run));
                run.push(on(-side));
                if next == on(-side) {
                    continue;
                }
            }
        }
        run.push(next);
    }
    runs.push(run);
    let mut cut = Vec::new();
    for run in runs.iter().filter(|run| !run.is_empty()) {
        let firsts = (0..(run.len() - 1).max(1)).step_by(LINE_POSITIONS - 1);
        cut.extend(firsts.map(|first| {
            let last = (first + LINE_POSITIONS - 1).min(run.len() - 1);
            run[first..=last].to_vec()
        }));
    }
    cut
}

/// The pieces of a feature of the cell.
#[must_use]
pub fn pieces(cell: &Cell, feature: &Feature) -> Vec<Piece> {
    let plain = |shape| Piece {
        shape,
        quality: Quality::default(),
    };
    match &feature.geometry {
        Geometry::None => Vec::new(),
        Geometry::Point(node) => cell
            .nodes()
            .get(*node)
            .map(|node| Piece {
                shape: Shape::Point(Point::new(node.position)),
                quality: node.quality.clone(),
            })
            .into_iter()
            .collect(),
        Geometry::Soundings(groups) => groups
            .iter()
            .filter_map(|&group| cell.sounding_groups().get(group))
            .flat_map(|group| {
                group.soundings.chunks(LINE_POSITIONS).map(|some| Piece {
                    shape: Shape::Soundings(
                        some.iter()
                            .map(|s| (Point::new(s.position), s.depth))
                            .collect(),
                    ),
                    quality: group.quality.clone(),
                })
            })
            .collect(),
        Geometry::Lines(lines) => {
            let mut out = Vec::new();
            let quality = |used: &EdgeUse| cell.edges().get(used.edge).map(|e| &e.quality);
            for line in lines {
                for run in line.chunk_by(|a, b| quality(a) == quality(b)) {
                    let points: Vec<Point> =
                        cell.positions(run).into_iter().map(Point::new).collect();
                    let quality = run.first().and_then(quality).cloned().unwrap_or_default();
                    out.extend(cut_line(&points).into_iter().map(|run| Piece {
                        shape: Shape::Line(run),
                        quality: quality.clone(),
                    }));
                }
            }
            out
        }
        Geometry::Area { outer, holes } => {
            let rings = std::iter::once(outer)
                .chain(holes)
                .map(|ring| {
                    let mut points: Vec<Point> =
                        cell.positions(ring).into_iter().map(Point::new).collect();
                    // A ring ends where it starts.
                    points.pop();
                    points
                })
                .collect();
            cut_area(rings)
                .into_iter()
                .map(|rings| plain(Shape::Area(rings)))
                .collect()
        }
    }
}

/// Each distinct quality of the nodes, edges and soundings that make the feature, in the order
/// they are met.
#[must_use]
pub fn qualities(cell: &Cell, feature: &Feature) -> Vec<Quality> {
    let mut seen = HashSet::new();
    let mut found = Vec::new();
    let mut take = |quality: &Quality| {
        let accuracy = match quality.accuracy {
            Value::Absent => (0, 0),
            Value::Unknown => (1, 0),
            Value::Given(metres) => (2, metres.to_bits()),
        };
        let position = match quality.position {
            Value::Absent => (0, 0),
            Value::Unknown => (1, 0),
            Value::Given(code) => (2, code),
        };
        if seen.insert((position, accuracy)) {
            found.push(quality.clone());
        }
    };
    let edges = |used: &[EdgeUse], take: &mut dyn FnMut(&Quality)| {
        for edge in used.iter().filter_map(|u| cell.edges().get(u.edge)) {
            for node in [edge.start, edge.end] {
                if let Some(node) = cell.nodes().get(node) {
                    take(&node.quality);
                }
            }
            take(&edge.quality);
        }
    };
    match &feature.geometry {
        Geometry::None => {}
        Geometry::Point(node) => cell
            .nodes()
            .get(*node)
            .iter()
            .for_each(|n| take(&n.quality)),
        Geometry::Soundings(groups) => groups
            .iter()
            .filter_map(|&g| cell.sounding_groups().get(g))
            .for_each(|g| take(&g.quality)),
        Geometry::Lines(lines) => lines.iter().for_each(|line| edges(line, &mut take)),
        Geometry::Area { outer, holes } => std::iter::once(outer)
            .chain(holes)
            .for_each(|ring| edges(ring, &mut take)),
    }
    found
}
