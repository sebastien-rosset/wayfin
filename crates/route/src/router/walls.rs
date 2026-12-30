//! What a race course closes to a search (SPEC-0231): barrier rays, the water about its
//! positions and keep-out areas.

use chart::pieces::Point;
use chart::plane::{Plane, Xy};
use geodesy::Position;

#[cfg(test)]
mod tests;

/// What is closed, and the places that let a search go round it.
#[derive(Debug, Clone, Default)]
pub(crate) struct Walls {
    /// Straight lines that no leg may touch.
    pub(crate) lines: Vec<[Position; 2]>,
    /// Areas, by their corners, that no leg may enter.
    pub(crate) areas: Vec<Vec<Position>>,
    /// Places for the search's graph.
    pub(crate) places: Vec<Position>,
}

impl Walls {
    /// Whether the leg touches a line, or enters or starts in an area.
    pub(crate) fn bars(&self, from: Position, to: Position) -> bool {
        if self.lines.is_empty() && self.areas.is_empty() {
            return false;
        }
        let plane = Plane::at(from);
        let xy = |position: Position| plane.xy(Point::new(position));
        let (a, b) = (Xy { x: 0.0, y: 0.0 }, xy(to));
        let line = |[c, d]: &[Position; 2]| touch(a, b, xy(*c), xy(*d));
        let area = |corners: &Vec<Position>| {
            let corners: Vec<Xy> = corners.iter().map(|&corner| xy(corner)).collect();
            inside(&corners, a) || edges(&corners).any(|(c, d)| touch(a, b, c, d))
        };
        self.lines.iter().any(line) || self.areas.iter().any(area)
    }
}

fn edges(corners: &[Xy]) -> impl Iterator<Item = (Xy, Xy)> + '_ {
    let next = corners.iter().cycle().skip(1);
    corners.iter().zip(next).map(|(&a, &b)| (a, b))
}

/// Whether the point is inside the polygon: a ray east from it crosses an odd number of edges.
fn inside(corners: &[Xy], at: Xy) -> bool {
    edges(corners)
        .filter(|(a, b)| {
            (a.y > at.y) != (b.y > at.y) && at.x < a.x + (at.y - a.y) / (b.y - a.y) * (b.x - a.x)
        })
        .count()
        % 2
        == 1
}

/// Which side of the line through `a` and `b` the point is on: positive to the left.
fn side(a: Xy, b: Xy, at: Xy) -> f64 {
    (b.x - a.x) * (at.y - a.y) - (b.y - a.y) * (at.x - a.x)
}

/// Whether the two segments cross or touch. Segments along one line are not told apart from ones
/// that only share its direction: they count as touching where their boxes do.
fn touch(a: Xy, b: Xy, c: Xy, d: Xy) -> bool {
    let boxes = a.x.min(b.x) <= c.x.max(d.x)
        && c.x.min(d.x) <= a.x.max(b.x)
        && a.y.min(b.y) <= c.y.max(d.y)
        && c.y.min(d.y) <= a.y.max(b.y);
    boxes && side(a, b, c) * side(a, b, d) <= 0.0 && side(c, d, a) * side(c, d, b) <= 0.0
}
