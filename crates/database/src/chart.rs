//! The chart store (SPEC-0187): the cells that `chart-compiler` writes, with the pieces of their
//! features under an R*-tree.

#[cfg(test)]
mod tests;

use std::path::Path;

use chart::model::{Behind, Cell, Class, Header};
use chart::pieces::Piece;
use chart::record::Record;
use engine_api::Area;
use rusqlite::Connection;

/// The store's file in the data directory.
pub const FILE: &str = "charts.db";

/// Why the chart store did not do what was asked.
#[derive(Debug)]
pub enum ChartError {
    /// The file, or a value in it, cannot be read. Nothing is written to such a file.
    Unreadable(String),
    /// The database failed.
    Failed(String),
    /// The stored cell of that name is another agency's.
    OtherAgency,
    /// The area asked for is not one.
    BadArea,
}

/// What [`Charts::add`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    /// There was no cell of that name.
    New,
    /// It took the place of the stored one.
    Replaced,
    /// The stored cell is newer and stays.
    Older {
        /// Whether it was marked behind for what the older one says.
        marked: bool,
    },
}

/// A feature from the store.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// The name of its cell.
    pub cell: String,
    /// Where it is among the features of its cell, from 0.
    pub place: usize,
    /// What it is.
    pub class: Class,
    /// All but its geometry.
    pub record: Record,
    /// Its pieces: those asked for, in the order of the feature.
    pub pieces: Vec<Piece>,
}

/// The chart store of one data directory.
#[derive(Debug)]
pub struct Charts {
    connection: Connection,
}

impl Charts {
    /// Opens the store of the data directory, making an empty one when there is none.
    pub fn open(_data: &Path) -> Result<Self, ChartError> {
        Err(ChartError::Failed(String::new()))
    }

    /// Adds the cell, or replaces the one of its name unless that is newer.
    pub fn add(&mut self, _cell: &Cell) -> Result<Added, ChartError> {
        Err(ChartError::Failed(String::new()))
    }

    /// Removes a cell and all of it; whether there was one.
    pub fn remove(&mut self, _name: &str) -> Result<bool, ChartError> {
        Err(ChartError::Failed(String::new()))
    }

    /// Marks a cell as lacking an update; whether there was one.
    pub fn mark_behind(&mut self, _name: &str, _behind: Behind) -> Result<bool, ChartError> {
        Err(ChartError::Failed(String::new()))
    }

    /// What the stored cell of the name says of itself.
    pub fn header(&self, _name: &str) -> Result<Option<Header>, ChartError> {
        Err(ChartError::Failed(String::new()))
    }

    /// Every cell, in the order of their names.
    pub fn cells(&self) -> Result<Vec<Header>, ChartError> {
        Err(ChartError::Failed(String::new()))
    }

    /// Each feature of the classes (or of any) with a piece whose box meets the area, with those
    /// pieces, in the order of cell name and place.
    pub fn find(&self, _area: &Area, _classes: Option<&[Class]>) -> Result<Vec<Found>, ChartError> {
        Err(ChartError::Failed(String::new()))
    }

    /// One feature with all its pieces.
    pub fn feature(&self, _cell: &str, _place: usize) -> Result<Option<Found>, ChartError> {
        Err(ChartError::Failed(String::new()))
    }
}
