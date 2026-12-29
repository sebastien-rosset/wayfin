//! What bars some boats, by where it is, so that a leg is tested only against what is near it.

#[cfg(test)]
mod tests;

use std::collections::HashMap;

use chart::pieces::Point;
use chart::plane::{Plane, Xy};

#[cfg(test)]
use super::Bar;
use super::{Barrier, Span};

/// The side of a square of the grid, in units of a stored position: 0.01°, about 1 km of latitude.
const SIDE: i32 = 100_000;

/// The most squares a thing is entered in. A wider one is given to every leg.
const MOST_SQUARES: i64 = 100;

/// Longitude 180° in units of a stored position.
const HALF_TURN: i32 = 1_800_000_000;

/// What is looked at beyond the reach, in metres: more than the rounding of a corner to a stored
/// position.
const SPARE: f64 = 0.05;

/// A thing in a square.
#[derive(Debug, Clone, Copy)]
struct Entry {
    thing: usize,
    /// The first square of the thing, east and north.
    first: (i32, i32),
}

/// What bars some boats in an area.
#[derive(Debug)]
pub(super) struct Bars {
    all: Vec<Barrier>,
    squares: HashMap<(i32, i32), Vec<Entry>>,
    /// The things too wide for the squares.
    wide: Vec<usize>,
}

/// The number of the square that holds a coordinate.
fn square(at: i32) -> i32 {
    at.div_euclid(SIDE)
}

/// How many squares there are from one square to another, both ends included.
fn count(from: (i32, i32), to: (i32, i32)) -> i64 {
    i64::from(to.0 - from.0 + 1) * i64::from(to.1 - from.1 + 1)
}

impl Bars {
    pub(super) fn new(all: Vec<Barrier>) -> Self {
        let mut squares: HashMap<(i32, i32), Vec<Entry>> = HashMap::new();
        let mut wide = Vec::new();
        for (thing, barrier) in all.iter().enumerate() {
            let [low, .., high] = barrier.bounds.0;
            let first = (square(low.longitude), square(low.latitude));
            let last = (square(high.longitude), square(high.latitude));
            if count(first, last) > MOST_SQUARES {
                wide.push(thing);
                continue;
            }
            for x in first.0..=last.0 {
                for y in first.1..=last.1 {
                    let entry = Entry { thing, first };
                    squares.entry((x, y)).or_default().push(entry);
                }
            }
        }
        Self { all, squares, wide }
    }

    /// How many of them are lanes, separation zones and lines.
    #[cfg(test)]
    pub(super) fn of_traffic(&self) -> usize {
        let of = |barrier: &&Barrier| matches!(barrier.bar, Bar::Lane(_) | Bar::Separation(_));
        self.all.iter().filter(of).count()
    }

    /// Whether `test` says so of any thing whose box may come within `reach` metres of the box of
    /// the leg. Every thing that does is given to `test`, once.
    pub(super) fn any(
        &self,
        plane: &Plane,
        leg: Span,
        reach: f64,
        mut test: impl FnMut(&Barrier) -> bool,
    ) -> bool {
        let Span(low, high) = leg;
        let corner = |x, y| plane.point(Xy { x, y });
        let reach = reach + SPARE;
        let low: Point = corner(low.x - reach, low.y - reach);
        let high: Point = corner(high.x + reach, high.y + reach);
        let (south, north) = (square(low.latitude), square(high.latitude));
        let (west, east) = (low.longitude, high.longitude);
        // Across the 180th meridian the box is in two parts.
        let spans = if west <= east {
            [Some((west, east)), None]
        } else {
            [Some((west, HALF_TURN)), Some((-HALF_TURN, east))]
        };
        let spans = spans.map(|span| span.map(|(west, east)| (square(west), square(east))));
        let looked: i64 = spans
            .iter()
            .flatten()
            .map(|&(west, east)| count((west, south), (east, north)))
            .sum();
        // For a long leg it is quicker to go through the things than through the squares.
        if usize::try_from(looked).map_or(true, |looked| looked > self.all.len()) {
            return self.all.iter().any(test);
        }
        let given = |thing: usize| self.all.get(thing).is_some_and(&mut test);
        let near = spans.iter().flatten().flat_map(|&(west, east)| {
            (west..=east).flat_map(move |x| {
                (south..=north).flat_map(move |y| {
                    self.squares
                        .get(&(x, y))
                        .into_iter()
                        .flatten()
                        // A thing is in many squares and taken from one: the first that is both
                        // its own and looked at.
                        .filter(move |entry| {
                            x == entry.first.0.max(west) && y == entry.first.1.max(south)
                        })
                        .map(|entry| entry.thing)
                })
            })
        });
        self.wide.iter().copied().chain(near).any(given)
    }
}
