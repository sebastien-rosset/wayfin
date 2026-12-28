//! The way through the water: A* over places on the edges of the mesh, then pulled straight.

#[cfg(test)]
mod tests;

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use chart::index::Triangle;
use engine_api::NoRoute;
use geodesy::{Position, rhumb_line};

use super::water::Water;
use super::{Problem, length};

/// The nearest to the end of a mesh edge that a place is put, in metres. Each next place is twice
/// as far, so that one lies just outside a margin of any width.
const FIRST_OFF: f64 = 20.0;

/// The times that the places of a way are moved towards the straight line past them.
const PULLS: usize = 8;

/// The most times that [`FIRST_OFF`] is doubled: past any edge in an area of 3°. The loops here
/// are all counted, so that none can fill the memory.
const DOUBLINGS: u32 = 20;

/// The most places that are searched: two and a half times what 80 NM of coast takes, and under
/// 1 GB.
const MOST_PLACES: usize = 4_000_000;

/// How finely a place is moved, in halvings.
const HALVINGS: usize = 8;

/// A way to a place, to be looked at.
struct Open {
    /// The distance sailed and what is left as the crow flies.
    total: f64,
    sailed: f64,
    node: usize,
    parent: usize,
}

impl PartialEq for Open {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Open {}

impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Open {
    // The heap gives the greatest, and the shortest is wanted.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .total
            .total_cmp(&self.total)
            .then_with(|| other.node.cmp(&self.node))
            .then_with(|| other.parent.cmp(&self.parent))
    }
}

/// The places of the graph: the two ends, then those on the edges of the mesh.
struct Graph {
    places: Vec<Position>,
    /// The places that each triangle has on its edges, with the edge they are on.
    around: Vec<Vec<(usize, u8)>>,
    /// The triangles that each place borders.
    borders: Vec<Vec<usize>>,
}

/// The place a part `t` of the way from one to the other.
fn part(from: Position, to: Position, t: f64) -> Position {
    let inverse = rhumb_line::inverse(from, to);
    let along = geodesy::Distance::from_metres(inverse.distance.metres() * t);
    rhumb_line::direct(from, inverse.course, along).unwrap_or(from)
}

/// Whether the triangle holds the place.
fn holds(triangle: &Triangle, at: Position) -> bool {
    let turned = |other: Position| {
        let step = other.longitude_degrees() - at.longitude_degrees();
        (
            step - 360.0 * (step / 360.0).round(),
            other.latitude_degrees() - at.latitude_degrees(),
        )
    };
    let [a, b, c] = triangle.corners.map(turned);
    let side = |p: (f64, f64), q: (f64, f64)| p.0 * q.1 - p.1 * q.0;
    let sides = [side(a, b), side(b, c), side(c, a)];
    sides.iter().all(|&s| s >= -1e-15) || sides.iter().all(|&s| s <= 1e-15)
}

impl Graph {
    /// None when the water has more than `most` places.
    fn new(water: &Water, problem: &Problem, ends: [Position; 2], most: usize) -> Option<Self> {
        let triangles = water.triangles();
        let mut graph = Self {
            places: ends.to_vec(),
            around: vec![Vec::new(); triangles.len()],
            borders: vec![Vec::new(); 2],
        };
        for (number, triangle) in triangles.iter().enumerate() {
            for (node, end) in ends.iter().enumerate() {
                if holds(triangle, *end) {
                    if let Some(around) = graph.around.get_mut(number) {
                        around.push((node, 3));
                    }
                    if let Some(borders) = graph.borders.get_mut(node) {
                        borders.push(number);
                    }
                }
            }
            if !Water::navigable(triangle, &problem.day) {
                continue;
            }
            for side in 0..3_u8 {
                let Some(&Some(next)) = triangle.neighbours.get(usize::from(side)) else {
                    continue;
                };
                // Each edge once.
                let Some(other) = triangles.get(next) else {
                    continue;
                };
                if next < number || !Water::navigable(other, &problem.day) {
                    continue;
                }
                let corner = |i: u8| triangle.corners.get(usize::from(i % 3)).copied();
                let (Some(from), Some(to)) = (corner(side), corner(side + 1)) else {
                    continue;
                };
                let their = other
                    .neighbours
                    .iter()
                    .position(|&n| n == Some(number))
                    .unwrap_or(0) as u8;
                let metres = length(from, to);
                let mut parts = vec![0.5];
                parts.extend(
                    (0..DOUBLINGS)
                        .map(|doubling| FIRST_OFF * f64::from(1_u32 << doubling))
                        .take_while(|&off| off < metres / 2.0)
                        .flat_map(|off| [off / metres, 1.0 - off / metres]),
                );
                if graph.places.len() + parts.len() > most {
                    return None;
                }
                for t in parts {
                    let node = graph.places.len();
                    graph.places.push(part(from, to, t));
                    graph.borders.push(vec![number, next]);
                    for (triangle, edge) in [(number, side), (next, their)] {
                        if let Some(around) = graph.around.get_mut(triangle) {
                            around.push((node, edge));
                        }
                    }
                }
            }
        }
        Some(graph)
    }
}

/// The shortest way over the graph from the first place to the second.
fn shortest(
    graph: &Graph,
    clear: &dyn Fn(Position, Position, f64) -> bool,
) -> Option<Vec<Position>> {
    let goal = *graph.places.get(1)?;
    let mut parents: Vec<Option<usize>> = vec![None; graph.places.len()];
    let mut open = BinaryHeap::from([Open {
        total: 0.0,
        sailed: 0.0,
        node: 0,
        parent: 0,
    }]);
    while let Some(Open {
        sailed,
        node,
        parent,
        ..
    }) = open.pop()
    {
        if parents.get(node)?.is_some() {
            continue;
        }
        let at = *graph.places.get(node)?;
        let from = *graph.places.get(parent)?;
        // A leg is looked at only when it would be the way there.
        if node != parent && !clear(from, at, sailed - length(from, at)) {
            continue;
        }
        *parents.get_mut(node)? = Some(parent);
        if node == 1 {
            let mut way = vec![at];
            let mut back = node;
            for _ in 0..parents.len() {
                if back == 0 {
                    break;
                }
                back = (*parents.get(back)?)?;
                way.push(*graph.places.get(back)?);
            }
            way.reverse();
            return Some(way);
        }
        let mut reach = |next: usize| {
            if parents.get(next).is_none_or(Option::is_some) {
                return;
            }
            let Some(&place) = graph.places.get(next) else {
                return;
            };
            let sailed = sailed + length(at, place);
            open.push(Open {
                total: sailed + length(place, goal),
                sailed,
                node: next,
                parent: node,
            });
        };
        if node == 0 {
            reach(1);
        }
        for &triangle in graph.borders.get(node)? {
            let around = graph.around.get(triangle)?;
            let here = around.iter().find(|(n, _)| *n == node).map(|&(_, e)| e);
            for &(next, edge) in around {
                // Along one edge there is nothing to gain.
                if Some(edge) != here {
                    reach(next);
                }
            }
        }
    }
    None
}

/// The distance along the way to each of its places.
fn sailed(way: &[Position]) -> Vec<f64> {
    let mut total = 0.0;
    let mut out = vec![0.0];
    out.extend(way.windows(2).map(|pair| {
        if let &[from, to] = pair {
            total += length(from, to);
        }
        total
    }));
    out
}

/// Leaves out the places that the way does not need.
fn shortened(way: &[Position], clear: &dyn Fn(Position, Position, f64) -> bool) -> Vec<Position> {
    let along = sailed(way);
    let mut kept: Vec<Position> = way.first().copied().into_iter().collect();
    let mut at = 0;
    for _ in 1..way.len() {
        if at + 1 >= way.len() {
            break;
        }
        let (Some(&from), Some(&before)) = (way.get(at), along.get(at)) else {
            break;
        };
        let reaches = |j: usize| way.get(j).is_some_and(|&to| clear(from, to, before));
        // Ever farther, then halving: trying every place from the far end takes the square.
        let (mut next, mut step) = (at + 1, 1);
        let mut beyond = way.len();
        // Each turn moves one of the two on, so there are no more turns than places.
        for _ in 0..way.len() {
            if next + 1 >= beyond {
                break;
            }
            let j = (next + step).min(beyond - 1);
            if reaches(j) {
                next = j;
                step *= 2;
            } else {
                beyond = j;
                step = 1;
            }
        }
        kept.extend(way.get(next));
        at = next;
    }
    kept
}

/// Moves each place towards the straight line past it, as far as both its legs stay clear.
fn pulled(way: &mut [Position], clear: &dyn Fn(Position, Position, f64) -> bool) {
    for _ in 0..PULLS {
        let along = sailed(way);
        for k in 1..way.len().saturating_sub(1) {
            let (Some(&before), Some(&here), Some(&after), Some(&so_far)) =
                (way.get(k - 1), way.get(k), way.get(k + 1), along.get(k - 1))
            else {
                continue;
            };
            let first = length(before, here);
            let target = part(
                before,
                after,
                first / (first + length(here, after)).max(1.0),
            );
            let (mut good, mut bad) = (0.0, 1.0);
            for _ in 0..HALVINGS {
                let t = f64::midpoint(good, bad);
                let moved = part(here, target, t);
                if clear(before, moved, so_far)
                    && clear(moved, after, so_far + length(before, moved))
                {
                    good = t;
                } else {
                    bad = t;
                }
            }
            if let Some(place) = way.get_mut(k) {
                *place = part(here, target, good);
            }
        }
    }
}

/// The way from the start to the goal, if one is found.
pub(super) fn way(problem: &Problem, water: &Water) -> Result<Option<Vec<Position>>, NoRoute> {
    // With an arrival the times are counted back from the goal, and so the search goes.
    let back = problem.clock().is_some_and(|(.., arriving)| arriving);
    let ends = if back {
        [problem.goal, problem.start]
    } else {
        [problem.start, problem.goal]
    };
    let clear = |from: Position, to: Position, so_far: f64| {
        let far = so_far + length(from, to);
        let one = problem.limits(from, so_far);
        let other = problem.limits(to, far);
        let (first, second) = if back { (to, from) } else { (from, to) };
        water.clear(first, second, &one) && (one == other || water.clear(first, second, &other))
    };
    let graph = Graph::new(water, problem, ends, MOST_PLACES).ok_or(NoRoute::TooMuch)?;
    let Some(way) = shortest(&graph, &clear) else {
        return Ok(None);
    };
    let mut way = shortened(&way, &clear);
    pulled(&mut way, &clear);
    let mut way = shortened(&way, &clear);
    if back {
        way.reverse();
    }
    Ok(Some(way))
}
