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

/// A box that holds nothing yet: west, east, south, north.
const EMPTY: [f64; 4] = [
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::INFINITY,
    f64::NEG_INFINITY,
];

fn west(edge: &(Xy, Xy)) -> f64 {
    edge.0.x.min(edge.1.x)
}

/// The box of an edge, grown by `by` to every side: west, east, south, north.
pub(crate) fn grown((a, b): (Xy, Xy), by: f64) -> [f64; 4] {
    [
        a.x.min(b.x) - by,
        a.x.max(b.x) + by,
        a.y.min(b.y) - by,
        a.y.max(b.y) + by,
    ]
}

/// Whether two boxes share a place.
pub(crate) fn overlap(one: [f64; 4], other: [f64; 4]) -> bool {
    one[0] <= other[1] && other[0] <= one[1] && one[2] <= other[3] && other[2] <= one[3]
}

/// The places of the edges whose boxes meet `of`. The edges are in order from west to east and
/// none is wider than `longest`, so only those that start near it are compared.
fn meeting(
    edges: &[(Xy, Xy)],
    longest: f64,
    of: [f64; 4],
) -> impl Iterator<Item = (usize, (Xy, Xy))> + '_ {
    let first = edges.partition_point(|edge| west(edge) < of[0] - longest);
    edges
        .iter()
        .copied()
        .enumerate()
        .skip(first)
        .take_while(move |(_, edge)| west(edge) <= of[1])
        .filter(move |&(_, edge)| overlap(grown(edge, 0.0), of))
}

/// The part of an edge of `length` metres from `low` to `high` of it, taken half a metre in from
/// each end, or to its middle when it is shorter than a metre. The two are never the wrong way
/// round, which rounding would make them when the part is halved.
fn inside(low: f64, high: f64, length: f64) -> (f64, f64) {
    let inward = (0.5 / length).min((high - low) / 2.0);
    let low = low + inward;
    (low, (high - inward).max(low))
}

/// Whether the areas together hold every place within `radius` metres of the leg from `from` to
/// `to`, which may be one place. A radius of 0 asks only for the two ends and the middle of it.
///
/// Every place is held when one is and no edge of the union comes near: each edge that does is
/// split where others cross or touch it, and both sides of every part must be held by some area.
#[must_use]
pub fn holds_all(plane: &Plane, areas: &[Rings<'_>], from: Xy, to: Xy, radius: f64) -> bool {
    // Each area with the box that holds it, so that a place is tested only against those near it.
    let boxed: Vec<([f64; 4], Rings<'_>)> = areas
        .iter()
        .map(|&rings| {
            let box_of = rings.iter().flatten().fold(EMPTY, |of, &at| {
                let at = plane.xy(at);
                [
                    of[0].min(at.x),
                    of[1].max(at.x),
                    of[2].min(at.y),
                    of[3].max(at.y),
                ]
            });
            (box_of, rings)
        })
        .collect();
    let held = |at: Xy| {
        let here = grown((at, at), BESIDE);
        boxed
            .iter()
            .any(|&(box_of, rings)| overlap(box_of, here) && plane.holds(rings, at))
    };
    if radius <= 0.0 {
        return [from, between(from, to, 0.5), to].into_iter().all(held);
    }
    if !held(from) {
        return false;
    }
    let mut edges: Vec<(Xy, Xy)> = areas
        .iter()
        .flat_map(|rings| rings.iter())
        .flat_map(|ring| {
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .map(|(&a, &b)| plane.edge(a, b))
        })
        .filter(|&(a, b)| edge_to_edge(a, b, from, to) <= radius + BESIDE)
        .collect();
    // From west to east, so that only those that overlap in that direction are compared.
    edges.sort_by(|one, other| west(one).total_cmp(&west(other)));
    let longest = edges
        .iter()
        .map(|&(a, b)| (b.x - a.x).abs())
        .fold(0.0, f64::max);
    edges.iter().enumerate().all(|(place, &(a, b))| {
        let length = (b.x - a.x).hypot(b.y - a.y);
        if length < SHORTEST {
            return true;
        }
        let mut cuts = vec![0.0, 1.0];
        for (other, (c, d)) in meeting(&edges, longest, grown((a, b), TOUCHES)) {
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
            let (low, high) = inside(low, high, length);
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
