//! Cutting areas, and whether a place is in one.

use super::Point;

/// Whether the place is in the area of the rings or on its edge.
#[must_use]
pub fn covers(_rings: &[Vec<Point>], _at: Point) -> bool {
    false
}

/// The area as parts that cover what it covers.
#[must_use]
pub fn cut_area(_rings: Vec<Vec<Point>>) -> Vec<Vec<Vec<Point>>> {
    Vec::new()
}
