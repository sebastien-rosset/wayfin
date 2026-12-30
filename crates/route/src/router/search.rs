//! The way through the water: A* over places on the edges of the mesh, then pulled straight.

pub(super) mod estimate;
#[cfg(test)]
mod tests;

use estimate::Estimate;

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::collections::HashMap;

use chart::index::Triangle;
use engine_api::{CheckLimits, NoRoute};
use geodesy::{Position, rhumb_line};

use super::water::Water;
use super::{Halted, Problem, length, levels};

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

/// How much what is left to the goal is weighed where the wanted margins are kept.
const EAGER: f64 = 1.1;

/// How finely a place is moved, in halvings.
const HALVINGS: usize = 8;

/// What a metre below what is wanted counts for, and one below the minimum or in close quarters: each so much that the
/// way is long rather than lowered.
const BELOW_WANTED: f64 = 1_000.0;
const BELOW_MINIMUM: f64 = 1_000_000.0;

/// And what one in a berth counts for.
const BERTH: f64 = 1_000_000_000.0;

/// What a metre of a leg of the level counts for.
fn weight(level: u8) -> f64 {
    match level {
        0 => 1.0,
        1..=levels::MINIMUM => BELOW_WANTED,
        levels::CLOSE..=levels::LOWEST_AT_SEA => BELOW_MINIMUM,
        _ => BERTH,
    }
}

/// How eagerly the search makes for the goal with no leg below the level `lowest`.
///
/// What is left to the goal is weighed by this. At 1.1 a way is at most a tenth longer than the
/// shortest over the graph (SPEC-0199, criterion 20), and far fewer places are looked at. Where
/// margins are given up the cost is not a length, and the least is wanted. With a departure or an
/// arrival a longer way comes later to each place, maybe into the dark, so the shortest is wanted.
fn eagerness(lowest: u8, timed: bool) -> f64 {
    if lowest == 0 && !timed { EAGER } else { 1.0 }
}

/// The highest margins that a leg keeps, if any that are searched.
type Level<'a> = &'a dyn Fn(Position, Position, f64) -> Option<u8>;

/// The metres that a leg counts for beyond its length, being over shallow water beside dredged
/// channels. Few legs are, so it is asked only of those that would be the way there.
type Outside<'a> = &'a dyn Fn(Position, Position) -> f64;

/// The depth to spare beyond what the boat needs, in metres, below which the water beside a
/// dredged channel is marginal (SPEC-0204).
const TO_SPARE: f64 = 2.0;

/// What a way may count for above another and still take its place: the rounding of lengths.
const ROUNDING: f64 = 0.01;

/// A way to a place, to be looked at.
struct Open {
    /// The cost and what is left as the crow flies.
    total: f64,
    /// The distance sailed, each metre weighed by the margins kept there.
    cost: f64,
    sailed: f64,
    /// Whether the last leg has been looked at, and so `cost` is what it is.
    weighed: bool,
    /// Numbers of places, small because there are millions of them.
    node: u32,
    parent: u32,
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
    around: Vec<Vec<(u32, u8)>>,
    /// The triangles that hold each end.
    ends: [Vec<u32>; 2],
    /// The two triangles that each place after the ends borders. There are millions of places, and
    /// a list for each would take most of the memory of the search.
    borders: Vec<[u32; 2]>,
    /// For each place beside what is kept to or kept off, the others of them near it: the
    /// triangles of open water are too large to lead from one to the next.
    linked: HashMap<usize, Vec<usize>>,
}

/// The farthest apart that two such places are linked, in metres.
const LINKED: f64 = 500.0;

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
    fn new(
        water: &Water,
        problem: &Problem,
        ends: [Position; 2],
        lowest: u8,
        most: usize,
        halted: &Halted<'_>,
    ) -> Option<Self> {
        #[cfg(test)]
        BUILT.set(BUILT.get() + 1);
        let (floats, floor) = floating(problem, lowest);
        let triangles = water.triangles();
        let mut graph = Self {
            places: ends.to_vec(),
            around: vec![Vec::new(); triangles.len()],
            ends: Default::default(),
            borders: Vec::new(),
            linked: HashMap::new(),
        };
        for (number, triangle) in triangles.iter().enumerate() {
            // Asked here too: on a wide area the graph takes seconds.
            if number % 1024 == 0 && halted().is_some() {
                return None;
            }
            let own = u32::try_from(number).ok()?;
            for (node, end) in ends.iter().enumerate() {
                if holds(triangle, *end) {
                    if let Some(around) = graph.around.get_mut(number) {
                        around.push((u32::try_from(node).ok()?, 3));
                    }
                    if let Some(held) = graph.ends.get_mut(node) {
                        held.push(own);
                    }
                }
            }
            if !Water::navigable(triangle, &floats, floor) {
                continue;
            }
            for side in 0..3_u8 {
                let Some(&Some(next)) = triangle.neighbours.get(usize::from(side)) else {
                    continue;
                };
                let next = next as usize;
                // Each edge once.
                let Some(other) = triangles.get(next) else {
                    continue;
                };
                if next < number || !Water::navigable(other, &floats, floor) {
                    continue;
                }
                let corner = |i: u8| triangle.corners.get(usize::from(i % 3)).copied();
                let (Some(from), Some(to)) = (corner(side), corner(side + 1)) else {
                    continue;
                };
                let their = other
                    .neighbours
                    .iter()
                    .position(|&n| n == Some(own))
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
                    graph.borders.push([own, u32::try_from(next).ok()?]);
                    for (triangle, edge) in [(number, side), (next, their)] {
                        if let Some(around) = graph.around.get_mut(triangle) {
                            around.push((u32::try_from(node).ok()?, edge));
                        }
                    }
                }
            }
        }
        graph.keep_to_sides(water, &floats, floor, most)?;
        Some(graph)
    }

    /// Adds the places along the fairways that lie within water that floats the boat, each linked
    /// with the places of its triangle.
    fn keep_to_sides(
        &mut self,
        water: &Water,
        floats: &CheckLimits,
        floor: Option<f64>,
        most: usize,
    ) -> Option<()> {
        let mut waiting = water.side_places();
        if waiting.is_empty() {
            return Some(());
        }
        waiting.sort_by(|a, b| a.longitude_degrees().total_cmp(&b.longitude_degrees()));
        let first_added = self.places.len();
        for (number, triangle) in water.triangles().iter().enumerate() {
            if !Water::navigable(triangle, floats, floor) {
                continue;
            }
            let longitudes = triangle.corners.map(|corner| corner.longitude_degrees());
            let west = longitudes.into_iter().fold(f64::INFINITY, f64::min);
            let east = longitudes.into_iter().fold(f64::NEG_INFINITY, f64::max);
            let first = waiting.partition_point(|p| p.longitude_degrees() < west);
            let held = waiting
                .iter()
                .skip(first)
                .take_while(|p| p.longitude_degrees() <= east)
                .filter(|&&p| holds(triangle, p));
            let own = u32::try_from(number).ok()?;
            for &place in held {
                if self.places.len() >= most {
                    return None;
                }
                let node = u32::try_from(self.places.len()).ok()?;
                self.places.push(place);
                self.borders.push([own, own]);
                if let Some(around) = self.around.get_mut(number) {
                    // No edge of the triangle, so that it is linked with every other place of it.
                    let apart = 4 + u8::try_from(around.len() % 250).ok()?;
                    around.push((node, apart));
                }
            }
        }
        self.link(first_added);
        Some(())
    }

    /// Links the places from `first` on with those of them that are near.
    fn link(&mut self, first: usize) {
        let mut added: Vec<usize> = (first..self.places.len()).collect();
        let north = |node: usize| {
            let place = self.places.get(node);
            place.map_or(0.0, |place| place.latitude_degrees())
        };
        added.sort_by(|&a, &b| north(a).total_cmp(&north(b)));
        // A degree of latitude is at least 110 km.
        let reach = LINKED / 110_000.0;
        let mut pairs = Vec::new();
        for (number, &one) in added.iter().enumerate() {
            let Some(&from) = self.places.get(one) else {
                continue;
            };
            let near = added
                .iter()
                .skip(number + 1)
                .take_while(|&&other| north(other) - north(one) <= reach);
            for &other in near {
                if let Some(&to) = self.places.get(other)
                    && length(from, to) <= LINKED
                {
                    pairs.push((one, other));
                }
            }
        }
        for (one, other) in pairs {
            self.linked.entry(one).or_default().push(other);
            self.linked.entry(other).or_default().push(one);
        }
    }

    /// The places linked with this one.
    fn linked(&self, node: usize) -> impl Iterator<Item = usize> + '_ {
        self.linked.get(&node).into_iter().flatten().copied()
    }

    /// The triangles that the place borders.
    fn borders(&self, node: usize) -> &[u32] {
        match self.ends.get(node) {
            Some(held) => held,
            None => self
                .borders
                .get(node - self.ends.len())
                .map_or(&[], |pair| pair.as_slice()),
        }
    }

    /// The places on the edges of the triangle, each with its edge.
    fn around(&self, triangle: u32) -> impl Iterator<Item = (usize, u8)> + '_ {
        let list = usize::try_from(triangle)
            .ok()
            .and_then(|triangle| self.around.get(triangle));
        list.into_iter()
            .flatten()
            .map(|&(node, edge)| (node as usize, edge))
    }
}

/// The cheapest way over the graph from the first place to the second.
///
/// `eager` weighs what is left to the goal, see [`eagerness`].
///
/// Where there is none, the error is the place nearest the goal that was reached, with how far
/// was sailed there.
fn shortest(
    graph: &Graph,
    level: Level<'_>,
    outside: Outside<'_>,
    eager: f64,
    estimate: &Estimate,
) -> Result<Vec<Position>, Option<(Position, f64)>> {
    let Some(&goal) = graph.places.get(1) else {
        return Err(None);
    };
    let mut nearest: Option<(f64, Position, f64)> = None;
    let mut parents: Vec<Option<u32>> = vec![None; graph.places.len()];
    let mut costs = vec![0.0; graph.places.len()];
    let mut open = BinaryHeap::from([Open {
        total: 0.0,
        cost: 0.0,
        sailed: 0.0,
        weighed: true,
        node: 0,
        parent: 0,
    }]);
    while let Some(Open {
        mut cost,
        sailed,
        weighed,
        node,
        parent,
        ..
    }) = open.pop()
    {
        let (node, parent) = (node as usize, parent as usize);
        let (Some(None), Some(&at), Some(&from)) = (
            parents.get(node),
            graph.places.get(node),
            graph.places.get(parent),
        ) else {
            continue;
        };
        // A leg is looked at only when it would be the way there.
        if node != parent && !weighed {
            let metres = length(from, at);
            let Some(kept) = level(from, at, sailed - metres) else {
                continue;
            };
            let out = outside(from, at);
            if kept > 0 || out > 0.0 {
                // Dearer than it was taken to be: another way there may be cheaper.
                let more = (metres + out) * weight(kept) - metres;
                cost += more;
                open.push(Open {
                    total: cost + eager * estimate.left(node, length(at, goal)),
                    cost,
                    sailed,
                    weighed: true,
                    node: node as u32,
                    parent: parent as u32,
                });
                continue;
            }
        }
        if let (Some(reached), Some(dearness)) = (parents.get_mut(node), costs.get_mut(node)) {
            (*reached, *dearness) = (Some(parent as u32), cost);
        }
        let left = length(at, goal);
        if nearest.is_none_or(|(least, ..)| left.total_cmp(&least).is_lt()) {
            nearest = Some((left, at, sailed));
        }
        if node == 1 {
            let mut way = vec![at];
            let mut back = node;
            for _ in 0..parents.len() {
                if back == 0 {
                    break;
                }
                let Some(&Some(before)) = parents.get(back) else {
                    break;
                };
                back = before as usize;
                way.extend(graph.places.get(back).copied());
            }
            way.reverse();
            return Ok(way);
        }
        let mut reach = |next: usize| {
            if parents.get(next).is_none_or(Option::is_some) {
                return;
            }
            let Some(&place) = graph.places.get(next) else {
                return;
            };
            let metres = length(at, place);
            open.push(Open {
                total: cost + metres + eager * estimate.left(next, length(place, goal)),
                cost: cost + metres,
                sailed: sailed + metres,
                weighed: false,
                node: next as u32,
                parent: node as u32,
            });
        };
        if node == 0 {
            reach(1);
        }
        for &triangle in graph.borders(node) {
            let here = graph
                .around(triangle)
                .find(|&(n, _)| n == node)
                .map(|(_, e)| e);
            for (next, edge) in graph.around(triangle) {
                // Along one edge there is nothing to gain.
                if Some(edge) != here {
                    reach(next);
                }
            }
        }
        for next in graph.linked(node) {
            reach(next);
        }
    }
    Err(nearest.map(|(_, at, sailed)| (at, sailed)))
}

/// Whether no way from the end keeps the passage set: none reaches the other end, or gets
/// farther from this one than close quarters do (SPEC-0203, criterion 5). `level` says which
/// margins a leg keeps, asked without close quarters.
fn shut(graph: &Graph, end: usize, reach: f64, level: Level<'_>) -> bool {
    let Some(&centre) = graph.places.get(end) else {
        return true;
    };
    let other = 1 - end.min(1);
    let mut seen = vec![false; graph.places.len()];
    let mut open = vec![(end, 0.0)];
    if let Some(first) = seen.get_mut(end) {
        *first = true;
    }
    while let Some((node, sailed)) = open.pop() {
        let Some(&at) = graph.places.get(node) else {
            continue;
        };
        let next = graph
            .borders(node)
            .iter()
            .flat_map(|&triangle| graph.around(triangle))
            .map(|(next, _)| next)
            .chain(graph.linked(node))
            .chain((node == end).then_some(other));
        for next in next {
            let (Some(&false), Some(&place)) = (seen.get(next), graph.places.get(next)) else {
                continue;
            };
            let kept = level(at, place, sailed);
            if kept.is_none_or(|kept| kept > levels::MINIMUM) {
                continue;
            }
            if next == other || length(centre, place) > reach {
                return false;
            }
            if let Some(found) = seen.get_mut(next) {
                *found = true;
            }
            open.push((next, sailed + length(at, place)));
        }
    }
    true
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

/// Whether the leg keeps at least the margins of the level.
fn keeps(level: Level<'_>, from: Position, to: Position, so_far: f64, least: u8) -> bool {
    level(from, to, so_far).is_some_and(|kept| kept <= least)
}

/// Leaves out the places that the way does not need.
fn shortened(way: &[Position], level: Level<'_>, outside: Outside<'_>) -> Vec<Position> {
    let along = sailed(way);
    let legs: Vec<u8> = way
        .windows(2)
        .zip(&along)
        .map(|(pair, &so_far)| match pair {
            &[from, to] => level(from, to, so_far).unwrap_or(u8::MAX),
            _ => u8::MAX,
        })
        .collect();
    let beyond: Vec<f64> = way
        .windows(2)
        .map(|pair| match pair {
            &[from, to] => outside(from, to),
            _ => 0.0,
        })
        .collect();
    let mut kept: Vec<Position> = way.first().copied().into_iter().collect();
    let mut at = 0;
    for _ in 1..way.len() {
        if at + 1 >= way.len() {
            break;
        }
        let (Some(&from), Some(&before)) = (way.get(at), along.get(at)) else {
            break;
        };
        // A leg that takes the place of others keeps what the best of them kept.
        let reaches = |j: usize| {
            let replaced = legs.get(at..j).and_then(|legs| legs.iter().min());
            let replaced = replaced.copied().unwrap_or(u8::MAX);
            let (Some(&to), Some(&there)) = (way.get(j), along.get(j)) else {
                return false;
            };
            // Nor may it leave a channel that they stayed in.
            let now = outside(from, to);
            let had: f64 = beyond.get(at..j).into_iter().flatten().sum();
            (now <= 0.0 || length(from, to) + now <= there - before + had + ROUNDING)
                && keeps(level, from, to, before, replaced)
        };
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
fn pulled(way: &mut [Position], level: Level<'_>, outside: Outside<'_>) {
    for _ in 0..PULLS {
        let along = sailed(way);
        for k in 1..way.len().saturating_sub(1) {
            let (Some(&before), Some(&here), Some(&after), Some(&so_far)) =
                (way.get(k - 1), way.get(k), way.get(k + 1), along.get(k - 1))
            else {
                continue;
            };
            let first = length(before, here);
            let was = |from, to, so_far| level(from, to, so_far).unwrap_or(u8::MAX);
            let one = was(before, here, so_far);
            let other = was(here, after, so_far + first);
            let counted =
                first + length(here, after) + outside(before, here) + outside(here, after);
            let target = part(
                before,
                after,
                first / (first + length(here, after)).max(1.0),
            );
            let (mut good, mut bad) = (0.0, 1.0);
            for _ in 0..HALVINGS {
                let t = f64::midpoint(good, bad);
                let moved = part(here, target, t);
                let beyond = outside(before, moved) + outside(moved, after);
                let to_moved = length(before, moved);
                if (beyond <= 0.0 || to_moved + length(moved, after) + beyond <= counted + ROUNDING)
                    && keeps(level, before, moved, so_far, one)
                    && keeps(level, moved, after, so_far + length(before, moved), other)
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

/// Parts from a leg that keeps less than passage does what of it, at either end, passage keeps:
/// close quarters go to the first water from which the passage set holds (SPEC-0003, criterion
/// 27), which no place of the mesh need be at.
///
/// A part is taken off a leg on the side where the next leg keeps the passage set, and on the
/// side away from an end that is shut; never between a shut end and its way out.
fn parted(way: &[Position], shut: [bool; 2], level: Level<'_>) -> Vec<Position> {
    let holds =
        |from, to, so_far| level(from, to, so_far).is_some_and(|kept| kept <= levels::MINIMUM);
    // The most of the leg, as a part of it, for which `holds` says so, by halving; none if not
    // even a hundredth.
    let most = |holds: &dyn Fn(f64) -> bool| {
        let (mut good, mut bad) = (0.01, 1.0);
        holds(good).then(|| {
            for _ in 0..HALVINGS {
                let t = f64::midpoint(good, bad);
                if holds(t) {
                    good = t;
                } else {
                    bad = t;
                }
            }
            good
        })
    };
    let along = sailed(way);
    let mut out: Vec<Position> = way.first().copied().into_iter().collect();
    let kept: Vec<bool> = way
        .windows(2)
        .zip(&along)
        .map(|(pair, &so_far)| matches!(pair, &[from, to] if holds(from, to, so_far)))
        .collect();
    let [from_shut, to_shut] = shut;
    for (leg, (pair, &so_far)) in way.windows(2).zip(&along).enumerate() {
        let &[from, to] = pair else {
            continue;
        };
        if kept.get(leg) == Some(&false) {
            let metres = length(from, to);
            let held = |leg: Option<usize>| leg.and_then(|leg| kept.get(leg)) == Some(&true);
            let after_held = held(leg.checked_sub(1)) || to_shut;
            let before_held = held(Some(leg + 1)) || from_shut;
            let first = after_held
                .then(|| most(&|t| holds(from, part(from, to, t), so_far)))
                .flatten();
            let last = before_held
                .then(|| {
                    most(&|t| {
                        let at = part(from, to, 1.0 - t);
                        holds(at, to, so_far + metres * (1.0 - t))
                    })
                })
                .flatten();
            let (first, last) = (first.unwrap_or(0.0), 1.0 - last.unwrap_or(0.0));
            out.extend(
                [first, last]
                    .into_iter()
                    .filter(|&t| t > 0.0 && t < 1.0)
                    .map(|t| part(from, to, t)),
            );
        }
        out.push(to);
    }
    out
}

#[cfg(test)]
thread_local! {
    /// How many graphs this thread has built.
    pub(super) static BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The graph of the first search of an attempt and the estimate over it, for those made again.
/// They have the same ends and margins, and what the check blocked is no part of either.
#[derive(Default)]
pub(super) struct Drawn(Option<(Graph, Estimate)>);

impl Drawn {
    /// The two for the ends in the water, worked out the first time they are asked for; none when
    /// the graph has more places than are searched, or the solve is to end.
    fn graph(
        &mut self,
        water: &Water,
        problem: &Problem,
        ends: [Position; 2],
        lowest: u8,
        halted: &Halted<'_>,
    ) -> Option<&(Graph, Estimate)> {
        if self.0.is_none() {
            let graph = Graph::new(water, problem, ends, lowest, MOST_PLACES, halted)?;
            // One that was halted says only the straight line; the solve is then over.
            let estimate = Estimate::new(&graph, halted);
            self.0 = Some((graph, estimate));
        }
        self.0.as_ref()
    }
}

/// The margins and the floor of the water that the loosest margins of a search with no leg below
/// the level `lowest` float in.
fn floating(problem: &Problem, lowest: u8) -> (CheckLimits, Option<f64>) {
    let mut floats = levels::lowered(
        problem.day,
        &problem.minimum,
        &problem.close.margins,
        lowest,
    );
    if lowest >= levels::CLOSE {
        floats.under_keel = floats.under_keel.min(problem.close.margins.under_keel);
    }
    let floor = levels::floor(floats.draft, lowest);
    (floats, floor)
}

/// A way, and the margins that each of its legs keeps.
pub(super) struct Way {
    pub(super) places: Vec<Position>,
    pub(super) levels: Vec<u8>,
}

/// The way from the start to the goal with no leg below the level `lowest`, if one is found.
pub(super) fn way(
    problem: &Problem,
    water: &Water,
    lowest: u8,
    halted: &Halted<'_>,
    drawn: &mut Drawn,
) -> Result<Option<Way>, NoRoute> {
    // With an arrival the times are counted back from the goal, and so the search goes.
    let back = problem.clock().is_some_and(|(.., arriving)| arriving);
    let ends = if back {
        [problem.goal, problem.start]
    } else {
        [problem.start, problem.goal]
    };
    let (graph, estimate) = drawn
        .graph(water, problem, ends, lowest, halted)
        .ok_or(NoRoute::TooMuch)?;
    // The hull is in the channel, or the leg is outside it.
    let outside = |from: Position, to: Position| {
        let (first, second) = if back { (to, from) } else { (from, to) };
        water.outside(
            first,
            second,
            problem.day.beam / 2.0,
            problem.channel_preference,
            // Where the water beside a channel has less than this, the channel is preferred.
            problem.day.draft + problem.day.under_keel + TO_SPARE,
            // Of two ways as long, the one that leaves a lateral mark on its side; and the margin
            // that a fairway must hold on each side of its middle to have a side.
            (
                problem.day.lit_marks.max(problem.day.unlit_marks),
                problem.day.dangers,
            ),
        ) + water.rough(first, second, problem.day.turbulence_detour)
    };
    let of = |from: Position, to: Position, so_far: f64, close_by: [bool; 2]| {
        // With no leg taken the search soon ends; the caller then asks why.
        if halted().is_some() {
            return None;
        }
        let far = so_far + length(from, to);
        let (first, second) = if back { (to, from) } else { (from, to) };
        let clear = |kept: u8| {
            let one = problem.limits_at(from, so_far, kept);
            let other = problem.limits_at(to, far, kept);
            let floor = levels::floor(one.draft, kept);
            water.clear(first, second, &one, floor)
                && (one == other || water.clear(first, second, &other, floor))
        };
        // Close quarters are only near an end that is shut.
        let near = |(end, shut): (Position, bool)| {
            shut && [from, to]
                .into_iter()
                .all(|place| length(end, place) <= problem.close.length)
        };
        // Wanted, the minimum, close quarters, the lowest at sea, then a berth, each once.
        let minimum = lowest.min(levels::MINIMUM);
        let ending = ends.into_iter().zip(close_by).any(near);
        let at_sea = lowest.min(levels::LOWEST_AT_SEA);
        let tried = [
            Some(0),
            (minimum > 0).then_some(minimum),
            (ending && lowest >= levels::CLOSE).then_some(levels::CLOSE),
            (at_sea > levels::CLOSE).then_some(at_sea),
            (ending && lowest >= levels::BERTH).then_some(lowest),
        ];
        tried.into_iter().flatten().find(|&kept| clear(kept))
    };
    // Looked for only where the search may use close quarters at all.
    let passage = |from, to, so_far| of(from, to, so_far, [false; 2]);
    let close_by = [0, 1]
        .map(|end| lowest >= levels::CLOSE && shut(graph, end, problem.close.length, &passage));
    let level = |from, to, so_far| of(from, to, so_far, close_by);
    let way = match shortest(
        graph,
        &level,
        &outside,
        eagerness(lowest, problem.clock().is_some()),
        estimate,
    ) {
        Ok(way) => way,
        Err(reached) => {
            water
                .stopped
                .set(reached.map(|(at, sailed)| ([at, ends[1]], sailed)));
            return Ok(None);
        }
    };
    let mut places = shortened(&way, &level, &outside);
    pulled(&mut places, &level, &outside);
    let places = shortened(&places, &level, &outside);
    let mut places = parted(&places, close_by, &level);
    let along = sailed(&places);
    let mut kept: Vec<u8> = places
        .windows(2)
        .zip(along)
        .map(|(pair, so_far)| match pair {
            &[from, to] => level(from, to, so_far).unwrap_or(lowest),
            _ => lowest,
        })
        .collect();
    if back {
        places.reverse();
        kept.reverse();
    }
    Ok(Some(Way {
        places,
        levels: kept,
    }))
}
