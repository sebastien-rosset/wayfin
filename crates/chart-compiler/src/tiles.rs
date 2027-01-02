//! The vector tiles of a cell (ADR-0006, SPEC-0322): `chart` cuts them, and the triangles of
//! their areas are made here.

use chart::model::Cell;
use chart::tiles::{Place, cut};
use database::chart::CellTiles;

#[cfg(test)]
mod tests;

/// The tiles of a cell.
#[must_use]
pub fn of(cell: &Cell) -> CellTiles {
    let mut earcut = earcut::Earcut::new();
    let earcut = std::cell::RefCell::new(&mut earcut);
    cut(cell, |corners, holes| {
        triangles(&mut earcut.borrow_mut(), corners, holes)
    })
}

/// Three corners for each triangle of an area's rings, the outer first and each hole starting at a
/// place of `holes`.
fn triangles(earcut: &mut earcut::Earcut<f64>, corners: &[Place], holes: &[usize]) -> Vec<u32> {
    let holes: Vec<u32> = holes
        .iter()
        .filter_map(|&at| u32::try_from(at).ok())
        .collect();
    let mut found: Vec<u32> = Vec::new();
    let places = corners.iter().map(|&[x, y]| [f64::from(x), f64::from(y)]);
    earcut.earcut(places, &holes, &mut found);
    found
}
