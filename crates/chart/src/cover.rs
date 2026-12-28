//! Whether areas together hold everything near a leg: the coverage of charts, or of their depth.

use crate::pieces::Point;
use crate::plane::{Plane, Xy, along, between, crossing, edge_to_edge, point_to_edge};

#[cfg(test)]
mod tests;

/// An area as its rings.
pub type Rings<'a> = &'a [Vec<Point>];

/// How far to each side of an edge it is looked, so gaps narrower than twice this are not seen.
const BESIDE: f64 = 1.0;

/// How close an edge's end must be to another edge to split it.
const TOUCHES: f64 = 0.05;

/// The shortest part of an edge that is looked beside.
const SHORTEST: f64 = 0.001;

/// Whether the areas together hold every place within `radius` metres of the leg from `from` to
/// `to`, which may be one place. A radius of 0 asks only for the two ends and the middle of it.
///
/// Every place is held when one is and no edge of the union comes near: each edge that does is
/// split where others cross or touch it, and both sides of every part must be held by some area.
#[must_use]
pub fn holds_all(plane: &Plane, areas: &[Rings<'_>], from: Xy, to: Xy, radius: f64) -> bool {
    let held = |at: Xy| areas.iter().any(|rings| plane.holds(rings, at));
    if radius <= 0.0 {
        return [from, between(from, to, 0.5), to].into_iter().all(held);
    }
    if !held(from) {
        return false;
    }
    let edges: Vec<(Xy, Xy)> = areas
        .iter()
        .flat_map(|rings| rings.iter())
        .flat_map(|ring| {
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .map(|(&a, &b)| plane.edge(a, b))
        })
        .filter(|&(a, b)| edge_to_edge(a, b, from, to) <= radius + BESIDE)
        .collect();
    edges.iter().enumerate().all(|(place, &(a, b))| {
        let length = (b.x - a.x).hypot(b.y - a.y);
        if length < SHORTEST {
            return true;
        }
        let mut cuts = vec![0.0, 1.0];
        for (other, &(c, d)) in edges.iter().enumerate() {
            if other == place {
                continue;
            }
            cuts.extend(crossing(a, b, c, d));
            for end in [c, d] {
                if point_to_edge(end, a, b) <= TOUCHES {
                    cuts.push(along(end, a, b));
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        cuts.windows(2).all(|part| {
            let (low, high) = (part[0], part[1]);
            if (high - low) * length < SHORTEST {
                return true;
            }
            // The place of the part nearest the leg, a little in from its ends, where the sides
            // are those of the whole part.
            let inward = (0.5 / length).min((high - low) / 2.0);
            let (low, high) = (low + inward, high - inward);
            let candidates = [
                along(from, a, b),
                along(to, a, b),
                crossing(a, b, from, to).unwrap_or(low),
                low,
                high,
            ];
            let nearest = candidates
                .into_iter()
                .map(|t| between(a, b, t.clamp(low, high)))
                .map(|at| (point_to_edge(at, from, to), at))
                .min_by(|one, other| one.0.total_cmp(&other.0));
            let Some((distance, at)) = nearest else {
                return true;
            };
            if distance > radius {
                return true;
            }
            let (across_x, across_y) = (-(b.y - a.y) / length, (b.x - a.x) / length);
            [BESIDE, -BESIDE].into_iter().all(|side| {
                held(Xy {
                    x: at.x + side * across_x,
                    y: at.y + side * across_y,
                })
            })
        })
    })
}
