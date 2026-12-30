//! How far it is from a place of the graph to the goal over the water, with no leg tested: never
//! more than a way that keeps the margins sails, and much nearer to it than the straight line
//! where the way first leads off (SPEC-0199, criterion 22).

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use geodesy::Position;

use super::{Graph, Halted};

/// Metres in a degree of latitude, and of longitude at the equator, both a little short.
const NORTH: f64 = 110_500.0;
const EAST: f64 = 111_200.0;

/// What a distance is taken as, a little short: the flat measure here and the rounding of the
/// sums must never come out longer than the legs that they stand for.
const SHORT: f64 = 0.995;

/// The metres between two places near each other, or a little less.
pub(super) fn apart(from: Position, to: Position) -> f64 {
    let east = to.longitude_degrees() - from.longitude_degrees();
    let east = east - 360.0 * (east / 360.0).round();
    let north = to.latitude_degrees() - from.latitude_degrees();
    // The degree of longitude is shortest at the higher latitude of the two.
    let high = from
        .latitude_degrees()
        .abs()
        .max(to.latitude_degrees().abs());
    (east * EAST * high.to_radians().cos()).hypot(north * NORTH) * SHORT
}

#[cfg(test)]
thread_local! {
    /// How many estimates this thread has worked out.
    pub(in crate::router) static ESTIMATED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// What is known of the places of one graph.
pub(super) struct Estimate {
    /// The metres over the graph to the goal of each place that was come to; infinite elsewhere.
    over: Vec<f32>,
    /// And the least that it is from any other: where the looking stopped, at the start.
    beyond: f32,
}

impl Estimate {
    /// Goes through the graph from the goal until the start is come to.
    ///
    /// The straight leg from start to goal is left out: the search takes it from the start before
    /// anything else, and no other way passes the start again.
    pub(super) fn new(graph: &Graph, halted: &Halted<'_>) -> Self {
        #[cfg(test)]
        ESTIMATED.set(ESTIMATED.get() + 1);
        let mut over = vec![f32::INFINITY; graph.places.len()];
        let mut done = vec![false; graph.places.len()];
        let mut open = BinaryHeap::new();
        if let Some(goal) = over.get_mut(1) {
            *goal = 0.0;
            open.push((Reverse(0_u32), 1_usize));
        }
        let mut taken = 0_usize;
        while let Some((Reverse(bits), node)) = open.pop() {
            // Asked here too: on a wide area this takes a second.
            if taken.is_multiple_of(1024) && halted().is_some() {
                break;
            }
            taken += 1;
            let Some(seen) = done.get_mut(node) else {
                continue;
            };
            if std::mem::replace(seen, true) {
                continue;
            }
            let far = f32::from_bits(bits);
            if node == 0 {
                // What was not come to is at least as far.
                for (left, done) in over.iter_mut().zip(&done) {
                    if !done {
                        *left = f32::INFINITY;
                    }
                }
                return Self { over, beyond: far };
            }
            let Some(&at) = graph.places.get(node) else {
                continue;
            };
            for &triangle in graph.borders(node) {
                for (next, _) in graph.around(triangle) {
                    let (Some(&false), Some(&place)) = (done.get(next), graph.places.get(next))
                    else {
                        continue;
                    };
                    let through = far + apart(at, place) as f32;
                    if let Some(known) = over.get_mut(next)
                        && through < *known
                    {
                        *known = through;
                        // Not negative, so the bits are in the order of the numbers.
                        open.push((Reverse(through.to_bits()), next));
                    }
                }
            }
        }
        // The start is not reached: there is no way, and the search looks everywhere, nearest the
        // goal in a straight line first. Or the solve is to end.
        Self {
            over: Vec::new(),
            beyond: 0.0,
        }
    }

    /// The least that is left from the place to the goal, which is `straight` in a line.
    pub(super) fn left(&self, place: usize, straight: f64) -> f64 {
        let over = self.over.get(place).copied();
        let over = over.filter(|over| over.is_finite()).unwrap_or(self.beyond);
        f64::from(over).max(straight)
    }
}
