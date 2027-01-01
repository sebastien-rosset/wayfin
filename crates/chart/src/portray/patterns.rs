//! The area patterns of the catalogue (SPEC-0284): a symbol that repeats on a lattice.

use std::cell::RefCell;

use super::canvas::At;
use super::catalogue::{attribute, walk};

/// The longest vector read, in millimetres.
const LONGEST: f64 = 1000.0;
/// The smallest area of one repeat, in square pixels: a finer lattice would not be seen.
const FINEST: f64 = 16.0;
/// The most repeats in a picture.
pub(super) const MOST_REPEATS: usize = 100_000;

/// A pattern: its symbol and the two vectors of its lattice, in millimetres, x right and y up.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Pattern {
    pub symbol: String,
    pub v1: At,
    pub v2: At,
}

/// Reads a symbol fill.
pub(super) fn read(xml: &str) -> Result<Pattern, String> {
    #[derive(Default)]
    struct Found {
        symbol: Option<String>,
        /// Which vector the walk is in.
        vector: Option<usize>,
        parts: [[Option<f64>; 2]; 2],
    }
    let found = RefCell::new(Found::default());
    walk(
        xml,
        |name, element| {
            let mut found = found.borrow_mut();
            match name {
                "symbol" => found.symbol = attribute(element, "reference")?,
                "v1" => found.vector = Some(0),
                "v2" => found.vector = Some(1),
                _ => {}
            }
            Ok(())
        },
        |name, content| {
            let mut found = found.borrow_mut();
            let axis = match name {
                "x" => 0,
                "y" => 1,
                _ => return,
            };
            let number = content.trim().parse::<f64>().ok();
            let number = number.filter(|number| number.abs() <= LONGEST);
            let Some(vector) = found.vector else {
                return;
            };
            if let Some(part) = found.parts.get_mut(vector).and_then(|v| v.get_mut(axis)) {
                *part = number;
            }
        },
    )?;
    let found = found.into_inner();
    let [[Some(a), Some(b)], [Some(c), Some(d)]] = found.parts else {
        return Err("a pattern without its lattice".to_owned());
    };
    Ok(Pattern {
        symbol: found.symbol.ok_or("a pattern without its symbol")?,
        v1: (a, b),
        v2: (c, d),
    })
}

/// The places of a lattice whose repeats can touch the box from `low` to `high`: every sum of
/// whole numbers of `v1` and `v2`, in pixels with y down, from the place `from`. None when the
/// lattice is too fine, or has more than `most` places there.
pub(super) fn places(
    from: At,
    (v1, v2): (At, At),
    (low, high): (At, At),
    most: usize,
) -> Option<Vec<At>> {
    let det = v1.0 * v2.1 - v1.1 * v2.0;
    if !(det.abs() >= FINEST && det.is_finite()) {
        return None;
    }
    // How many of each vector reach a place.
    let along = |(x, y): At| {
        let (x, y) = (x - from.0, y - from.1);
        ((x * v2.1 - y * v2.0) / det, (v1.0 * y - v1.1 * x) / det)
    };
    let corners = [low, (high.0, low.1), high, (low.0, high.1)].map(along);
    let range = |values: [f64; 4]| {
        let first = values.into_iter().fold(f64::INFINITY, f64::min).ceil();
        let last = values.into_iter().fold(f64::NEG_INFINITY, f64::max).floor();
        (first, last)
    };
    let (first_one, last_one) = range(corners.map(|c| c.0));
    let (first_two, last_two) = range(corners.map(|c| c.1));
    // Counted in whole numbers, so that no loop here can go on without end. The casts of what is
    // not a number give none, and of what is past them the largest.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let span = |first: f64, last: f64| (last - first + 1.0).max(0.0) as u64;
    let (ones, twos) = (span(first_one, last_one), span(first_two, last_two));
    // The box about the area in lattice numbers: at most a few times the places within it.
    let limit = (most as u64).saturating_mul(4).saturating_add(16);
    // A side that is empty counts as one, so that the other is bounded as well.
    if ones.max(1).saturating_mul(twos.max(1)) > limit {
        return None;
    }
    let found: Vec<At> = (0..ones)
        .flat_map(|one| (0..twos).map(move |two| (one, two)))
        // Bounded here too, whatever the count above lets through.
        .take(usize::try_from(limit).unwrap_or(usize::MAX))
        .map(|(one, two)| {
            #[allow(clippy::cast_precision_loss)]
            let (one, two) = (first_one + one as f64, first_two + two as f64);
            (
                from.0 + one * v1.0 + two * v2.0,
                from.1 + one * v1.1 + two * v2.1,
            )
        })
        .filter(|at| (low.0..=high.0).contains(&at.0) && (low.1..=high.1).contains(&at.1))
        .collect();
    (found.len() <= most).then_some(found)
}

#[cfg(test)]
mod tests;
