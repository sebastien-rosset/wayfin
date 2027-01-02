//! A compiled cell as geometry that a renderer keeps on its graphics device (ADR-0006,
//! SPEC-0323), and a view of it. Places on the world are Web Mercator, one unit across, east of
//! 180° west and south of its northern edge.

use std::collections::BTreeMap;

use crate::{
    Area, ChartPictureError, ChartPictureRequest, MAX_PICTURE_PIXELS, TextAcross, TextDown,
    TextFace,
};

/// The units to the side of a tile, which the places of a level are in.
pub const TILE_UNITS: f64 = 4096.0;
/// The most patterns of a mesh, which a renderer holds as shader inputs.
pub const MOST_PATTERNS: usize = 64;
/// The largest size a level is drawn at: so many times that of 256 pixels a tile.
const MOST_ENLARGED: f64 = 4.0;

/// A corner of an area's triangles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartMeshCorner {
    /// Units of its level from the level's origin.
    pub at: [f32; 2],
    /// A place in [`ChartMesh::colours`].
    pub colour: u16,
    /// Where it comes in the order of drawing: higher lies over lower.
    pub rank: u16,
    /// It is drawn only in a view of at least so many pixels across the world; zero is every
    /// view (SPEC-0353).
    pub from_pixels: f32,
}

/// A straight part of a line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartMeshLine {
    /// Its start, as [`ChartMeshCorner::at`].
    pub from: [f32; 2],
    /// Its end.
    pub to: [f32; 2],
    /// The distance along its edge to its start, in units of the level.
    pub along: f32,
    /// Its width, in pixels.
    pub width: f32,
    /// The length of a dash and of a dash with its gap, in pixels; zeros for a solid line.
    pub dash: [f32; 2],
    /// A place in [`ChartMesh::colours`].
    pub colour: u16,
    /// As [`ChartMeshCorner::rank`].
    pub rank: u16,
    /// As [`ChartMeshCorner::from_pixels`].
    pub from_pixels: f32,
}

/// One shape of a symbol, in pixels from its pivot, y down.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartMeshShape {
    /// Its runs of places. Those of a fill close on themselves, and the places inside an odd
    /// number of them are filled.
    pub runs: Vec<Vec<[f32; 2]>>,
    /// The width of the stroke along the runs; zero for a fill.
    pub width: f32,
    /// A place in [`ChartMesh::colours`].
    pub colour: u16,
}

/// A line of text about its pivot (SPEC-0351).
#[derive(Debug, Clone, PartialEq)]
pub struct ChartMeshText {
    /// What it says.
    pub text: String,
    /// The size of its font, in pixels.
    pub size: f32,
    /// A place in [`ChartMesh::colours`].
    pub colour: u16,
    /// How it lies across its pivot.
    pub across: TextAcross,
    /// How it lies down from its pivot.
    pub down: TextDown,
    /// Its face.
    pub face: TextFace,
}

/// A symbol or a text as it is drawn upright.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChartMeshSymbol {
    /// The shapes of a symbol, in the order they are drawn.
    pub shapes: Vec<ChartMeshShape>,
    /// A text, drawn over the shapes.
    pub text: Option<ChartMeshText>,
}

/// One place of a symbol.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartMeshStamp {
    /// The place on the world, from [`ChartMesh::stamp_origin`].
    pub at: [f32; 2],
    /// How far from there its pivot is, in pixels, y down.
    pub offset: [f32; 2],
    /// How far it is turned about its pivot, in degrees clockwise.
    pub turn: f32,
    /// A place in [`ChartMesh::symbols`].
    pub symbol: u32,
    /// As [`ChartMeshCorner::rank`].
    pub rank: u16,
    /// As [`ChartMeshCorner::from_pixels`].
    pub from_pixels: f32,
}

/// A symbol repeated over areas (SPEC-0352).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartMeshPattern {
    /// A place in [`ChartMesh::symbols`].
    pub symbol: u32,
    /// From one repeat to the next of its row, in pixels, y down.
    pub v1: [f32; 2],
    /// From one row to the next.
    pub v2: [f32; 2],
}

/// The geometry of one level.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChartMeshLevel {
    /// The level: the world is 2 to this power tiles across.
    pub zoom: u8,
    /// The place on the world that the level's places are from.
    pub origin: [f64; 2],
    /// The corners of the areas.
    pub corners: Vec<ChartMeshCorner>,
    /// Three corners for each triangle of the areas that hide what is under them.
    pub opaque: Vec<u32>,
    /// Those of the areas that do not, in the order they are drawn.
    pub translucent: Vec<u32>,
    /// The lines, in the order they are drawn.
    pub lines: Vec<ChartMeshLine>,
    /// Three corners for each triangle of the areas that have a pattern, in the order they are
    /// drawn; [`ChartMeshCorner::colour`] is a place in [`ChartMesh::patterns`].
    pub patterned: Vec<ChartMeshCorner>,
    /// The symbols along the line styles, which are spaced for this level; as
    /// [`ChartMesh::stamps`].
    pub stamps: Vec<ChartMeshStamp>,
}

/// One cell, ready for a renderer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChartMesh {
    /// The colour where nothing is charted.
    pub background: [u8; 3],
    /// Red, green, blue and how much covers what is under. Another palette is other colours in
    /// the same places.
    pub colours: Vec<[u8; 4]>,
    /// The levels, the finest first.
    pub levels: Vec<ChartMeshLevel>,
    /// The symbols that are stamped.
    pub symbols: Vec<ChartMeshSymbol>,
    /// The patterns, no more than [`MOST_PATTERNS`].
    pub patterns: Vec<ChartMeshPattern>,
    /// The stamps, in the order they are drawn. They are the same at every level.
    pub stamps: Vec<ChartMeshStamp>,
    /// The place on the world that the stamps' places are from.
    pub stamp_origin: [f64; 2],
    /// The west, north, east and south of what it holds, on the world.
    pub bounds: [f64; 4],
    /// What the rules ask for and this does not hold, by name.
    pub left_out: BTreeMap<String, usize>,
}

/// A part of the world on a screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChartView {
    /// The place on the world at its north-west corner.
    pub origin: [f64; 2],
    /// The pixels across the whole world.
    pub pixels: f64,
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
}

impl ChartMesh {
    /// The level that a view of so many pixels across the world is drawn from: the coarsest that
    /// is shown at no more than four times its size, or the finest.
    #[must_use]
    pub fn level_for(&self, pixels: f64) -> Option<&ChartMeshLevel> {
        let enough = |level: &&ChartMeshLevel| {
            256.0 * MOST_ENLARGED * f64::from(1_u32 << level.zoom.min(30)) >= pixels
        };
        self.levels
            .iter()
            .rev()
            .find(enough)
            .or_else(|| self.levels.first())
    }

    /// The view that shows all of it, `width` pixels wide and no higher than `height` allows.
    #[must_use]
    pub fn whole(&self, width: u32, most_height: u32) -> ChartView {
        let [west, north, east, south] = self.bounds;
        let across = (east - west).max(f64::MIN_POSITIVE);
        let down = (south - north).max(f64::MIN_POSITIVE);
        let pixels = (f64::from(width) / across).min(f64::from(most_height) / down);
        let height = (down * pixels).round().clamp(1.0, f64::from(most_height));
        ChartView {
            origin: [west, north],
            pixels,
            width,
            height: height as u32,
        }
    }
}

impl ChartView {
    /// The view of an area, north up, `width` pixels wide.
    #[must_use]
    pub fn of(area: &Area, width: u32) -> Self {
        let east_of = |longitude: f64| (longitude + 180.0) / 360.0;
        let south_of = |latitude: f64| {
            let latitude = latitude.clamp(-85.05, 85.05).to_radians();
            (1.0 - latitude.tan().asinh() / std::f64::consts::PI) / 2.0
        };
        // An area across the 180° meridian has its east below its west.
        let mut across = east_of(area.east) - east_of(area.west);
        if across < 0.0 {
            across += 1.0;
        }
        let pixels = f64::from(width) / across.max(f64::MIN_POSITIVE);
        let height = ((south_of(area.south) - south_of(area.north)) * pixels).round();
        Self {
            origin: [east_of(area.west), south_of(area.north)],
            pixels,
            width,
            height: height.clamp(0.0, f64::from(MAX_PICTURE_PIXELS) + 1.0) as u32,
        }
    }
}

/// Reading compiled cells for drawing.
pub trait ChartMeshes {
    /// One installed cell as the geometry of its tiles, filled and lined as the rules say with
    /// the settings of the request. Nothing is saved.
    ///
    /// # Errors
    ///
    /// See [`ChartPictureError`]; a request of more or fewer cells than one has the wrong size.
    fn chart_mesh(&self, request: &ChartPictureRequest) -> Result<ChartMesh, ChartPictureError>;
}

#[cfg(test)]
mod tests;
