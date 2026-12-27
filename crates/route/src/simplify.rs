//! Fewer points in tracks and routes, keeping their shape (SPEC-0172).

use engine_api::LegMethod;
use geodesy::Position;

/// The most points of the line that one new leg of [`simplify`] replaces.
pub const MAX_SPAN: usize = 1000;

/// A point of a line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Where.
    pub position: Position,
    /// When, in milliseconds since 1970-01-01 UTC, if time is to count.
    pub time: Option<i64>,
}

/// Points in order with the legs that join them.
#[derive(Debug, Clone, Copy)]
pub struct Line<'a> {
    /// The points.
    pub points: &'a [Point],
    /// For a route, the method of the leg from each point to the next; `None` for a track, whose
    /// legs are straight.
    pub legs: Option<&'a [LegMethod]>,
}

/// For each point, the tolerance in metres below which it is needed; infinite for a kept one.
pub fn rank(line: &Line<'_>, keep: &[usize]) -> Vec<f64> {
    let _ = keep;
    vec![0.0; line.points.len()]
}

/// The indexes of the fewest points that stay within `tolerance` metres of the line, keeping the
/// points of `keep`, passing `marks` on the same side and using no new leg that `allowed` refuses.
pub fn simplify(
    line: &Line<'_>,
    tolerance: f64,
    keep: &[usize],
    marks: &[Position],
    allowed: &mut dyn FnMut(usize, usize) -> bool,
) -> Vec<usize> {
    let _ = (tolerance, keep, marks, allowed);
    (0..line.points.len()).collect()
}

/// The points of the smallest tolerance found that gives at most `count` of them, with that
/// tolerance; `None` when it cannot be done.
pub fn limit(
    line: &Line<'_>,
    count: usize,
    keep: &[usize],
    marks: &[Position],
    allowed: &mut dyn FnMut(usize, usize) -> bool,
) -> Option<(Vec<usize>, f64)> {
    let _ = (line, count, keep, marks, allowed);
    None
}

#[cfg(test)]
mod tests;
