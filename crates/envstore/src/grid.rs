//! A regular latitude and longitude grid, and where a place falls on it.

use engine_api::Position;

/// A grid in degrees: rows from south to north, each row from west to east.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    /// Latitude of the southern row.
    pub south: f64,
    /// Longitude of the western column, from -180 up to 180.
    pub west: f64,
    /// From one row to the next.
    pub latitude_step: f64,
    /// From one column to the next, eastward.
    pub longitude_step: f64,
    /// Rows.
    pub rows: usize,
    /// Columns.
    pub columns: usize,
}

/// The points around a place and how much each counts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stencil {
    /// Row, column and weight of the four points; a point can occur twice, with a weight of 0.
    pub points: [(usize, usize, f64); 4],
    /// Which of them is nearest to the place.
    pub nearest: usize,
    /// The place is on a point of the grid.
    pub on_point: bool,
}

impl Grid {
    /// The points around a place, or `None` outside the grid. A grid that covers every longitude
    /// has no edge between its last and first columns.
    #[must_use]
    pub fn stencil(&self, position: Position) -> Option<Stencil> {
        let _ = position;
        None
    }
}

#[cfg(test)]
mod tests;
