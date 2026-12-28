//! The geometry of a feature as the chart store keeps it (SPEC-0187): pieces in integers of 1e-7
//! degrees, long lines and large areas cut so that each piece has a small box, and nothing across
//! the 180° meridian.

mod area;
mod bytes;

#[cfg(test)]
mod tests;

use geodesy::Position;

use crate::model::{Cell, Feature, Quality};

pub use area::{covers, cut_area};
pub use bytes::{decode, encode};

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
    /// Part of an area: an outer ring and its holes, none repeating its first position.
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

/// The line as runs of at most [`LINE_POSITIONS`], cut at the 180° meridian.
#[must_use]
pub fn cut_line(_line: &[Point]) -> Vec<Vec<Point>> {
    Vec::new()
}

/// The pieces of a feature of the cell.
#[must_use]
pub fn pieces(_cell: &Cell, _feature: &Feature) -> Vec<Piece> {
    Vec::new()
}

/// Each distinct quality of the nodes, edges and soundings that make the feature.
#[must_use]
pub fn qualities(_cell: &Cell, _feature: &Feature) -> Vec<Quality> {
    Vec::new()
}
