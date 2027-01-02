//! The vector display tiles of a cell (ADR-0006, SPEC-0322): geometry only, Web Mercator, by
//! zoom, column and row.

mod bytes;
mod cut;

#[cfg(test)]
mod tests;

pub use bytes::{decode, encode};
pub use cut::{cut, levels};

/// The units to the side of a tile.
pub const EXTENT: i32 = 4096;
/// The units kept beyond each side of a tile, for areas and lines.
pub const MARGIN: i32 = 64;

/// Which tile: numbered from the north-west, as the raster tiles of ADR-0049.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Address {
    /// The level: the world is 2 to this power tiles across.
    pub zoom: u8,
    /// The column, from 180° west.
    pub x: u32,
    /// The row, from the north.
    pub y: u32,
}

/// A place in a tile: units from its western and northern sides.
pub type Place = [i16; 2];

/// The part of an area in a tile.
#[derive(Debug, Clone, PartialEq)]
pub struct Area {
    /// The place of its feature in the cell.
    pub feature: u32,
    /// The corners of its rings.
    pub corners: Vec<Place>,
    /// Three places among the corners for each triangle.
    pub triangles: Vec<u32>,
}

/// A run of an edge in a tile.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// The number of the edge in its cell.
    pub edge: u32,
    /// The distance along the edge to the first place, in units of this level.
    pub along: f32,
    /// Its places, two or more.
    pub places: Vec<Place>,
}

/// A point or a sounding.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    /// The place of its feature in the cell.
    pub feature: u32,
    /// Where it is.
    pub at: Place,
    /// The depth of a sounding, in metres.
    pub depth: Option<f32>,
}

/// What one tile of one cell holds, in the order of the features and of the edges.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tile {
    /// Its areas.
    pub areas: Vec<Area>,
    /// Its lines.
    pub lines: Vec<Line>,
    /// Its points and soundings.
    pub marks: Vec<Mark>,
}
