//! What the features of a store say of a place or an area (SPEC-0191). No file is read here.

#[cfg(test)]
mod tests;

use engine_api::{Area, ChartFeatures, DepthAnswer, Distance, Marks};
use geodesy::Position;

use crate::model::{Attribute, Class, Header};
use crate::pieces::Piece;
use crate::record::Record;

/// A feature as the store gives it.
#[derive(Debug, Clone, Copy)]
pub struct Stored<'a> {
    /// The name of its cell.
    pub cell: &'a str,
    /// Where it is among the features of its cell, from 0.
    pub place: usize,
    /// What it is.
    pub class: Class,
    /// All but its geometry.
    pub record: &'a Record,
    /// Its pieces.
    pub pieces: &'a [Piece],
}
