//! The shared edges of a cell (SPEC-0272): each line between two nodes once, and for each area or
//! line feature the edges it runs along. The pieces of a feature cannot say this, as an area is
//! cut into them.

use std::collections::HashMap;

use super::Point;
use super::bytes::{Reader, Writer};
use crate::model::{Cell, EdgeUse, Feature, Geometry, Value};

const REVERSED: u8 = 1;
const DATA_LIMIT: u8 = 2;
const MASKED: u8 = 4;

/// An edge as one feature uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EdgeRef {
    /// The number of the edge in its cell.
    pub edge: u32,
    /// Whether it runs from its end to its start.
    pub reversed: bool,
    /// Whether it lies on the limit of the data.
    pub data_limit: bool,
    /// Whether the producer masked it from being drawn.
    pub masked: bool,
}

/// The runs of edges of a feature: the lines of a line, or the rings of an area, the outer first.
pub type Runs = Vec<Vec<EdgeRef>>;

/// The edges of a cell and who runs along them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Topology {
    /// The positions of each edge that a feature uses, from its start, by its number.
    pub edges: HashMap<u32, Vec<Point>>,
    /// How good the positions of an edge are (`QUAPOS`), by its number, where the cell says.
    pub positions: HashMap<u32, u8>,
    /// The runs of each area or line feature, by its place in the cell.
    pub features: HashMap<usize, Runs>,
}

/// The runs of a feature, none for one that is no line or area.
#[must_use]
pub fn runs(feature: &Feature) -> Option<Runs> {
    let run = |used: &[EdgeUse]| {
        used.iter()
            .filter_map(|used| {
                Some(EdgeRef {
                    edge: u32::try_from(used.edge).ok()?,
                    reversed: used.reversed,
                    data_limit: used.data_limit,
                    masked: used.masked,
                })
            })
            .collect()
    };
    match &feature.geometry {
        Geometry::Lines(lines) => Some(lines.iter().map(|line| run(line)).collect()),
        Geometry::Area { outer, holes } => Some(
            std::iter::once(outer)
                .chain(holes)
                .map(|ring| run(ring))
                .collect(),
        ),
        Geometry::None | Geometry::Point(_) | Geometry::Soundings(_) => None,
    }
}

/// How good the positions of an edge of the cell are (`QUAPOS`), if it says.
#[must_use]
pub fn edge_quality(cell: &Cell, edge: u32) -> Option<u8> {
    match cell.edges().get(edge as usize)?.quality.position {
        Value::Given(code) => Some(code),
        Value::Absent | Value::Unknown => None,
    }
}

/// The positions of an edge of the cell, from its start.
#[must_use]
pub fn edge_line(cell: &Cell, edge: u32) -> Vec<Point> {
    let whole = EdgeUse {
        edge: edge as usize,
        reversed: false,
        data_limit: false,
        masked: false,
    };
    cell.positions(&[whole])
        .into_iter()
        .map(Point::new)
        .collect()
}

/// The runs as bytes.
#[must_use]
pub fn encode_runs(runs: &[Vec<EdgeRef>]) -> Vec<u8> {
    let mut to = Writer::new();
    to.length(runs.len());
    for run in runs {
        to.length(run.len());
        for used in run {
            to.number(used.edge);
            let flag = |set: bool, bit: u8| if set { bit } else { 0 };
            to.bytes.push(
                flag(used.reversed, REVERSED)
                    | flag(used.data_limit, DATA_LIMIT)
                    | flag(used.masked, MASKED),
            );
        }
    }
    to.bytes
}

/// The runs of the bytes, if they are some.
#[must_use]
pub fn decode_runs(bytes: &[u8]) -> Option<Runs> {
    let mut from = Reader::new(bytes);
    let count = from.length(1)?;
    let mut runs = Vec::new();
    for _ in 0..count {
        let uses = from.length(2)?;
        let one = |_| {
            let edge = from.number()?;
            let flags = from.byte()?;
            (flags <= REVERSED | DATA_LIMIT | MASKED).then_some(EdgeRef {
                edge,
                reversed: flags & REVERSED != 0,
                data_limit: flags & DATA_LIMIT != 0,
                masked: flags & MASKED != 0,
            })
        };
        runs.push((0..uses).map(one).collect::<Option<_>>()?);
    }
    from.rest.is_empty().then_some(runs)
}

#[cfg(test)]
mod tests;
