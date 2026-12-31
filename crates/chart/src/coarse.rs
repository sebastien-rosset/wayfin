//! A grid of squares that says only where a boat might float (SPEC-0233): for picking places on
//! the way of a passage that is too long to index whole. It errs to open: a square is open where
//! any part of it is charted deep enough.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use engine_api::{Area, ChartValue};
use geodesy::Position;

use crate::model::{Class, Header};
use crate::pieces::{Point, Shape};
use crate::query::{Stored, usage_of};

#[cfg(test)]
mod tests;

/// Metres in a degree of latitude.
const DEGREE: f64 = 111_120.0;

/// The most squares of a grid: 3° each way at about 130 m, 10° each way at about 450 m.
const MOST: usize = 6_000_000;

/// How far from an end an open square is looked for, in squares.
const SNAP: isize = 10;

/// What a metre beside a closed square counts for, so that a way stays off the edges where it can.
const BESIDE: f64 = 1.5;

/// The grid over an area.
#[derive(Debug, Clone)]
pub struct Coarse {
    south: f64,
    west: f64,
    north_step: f64,
    east_step: f64,
    columns: usize,
    rows: usize,
    /// Per square, the usage bands whose coverage touches it, a bit each.
    covered: Vec<u8>,
    /// Per square, the usage bands that chart water deep enough in it.
    deep: Vec<u8>,
    /// Squares that a piece found not to be a way.
    closed: Vec<bool>,
}

fn turned(degrees: f64) -> f64 {
    degrees - 360.0 * (degrees / 360.0).round()
}

impl Coarse {
    /// The side of the smallest squares, in metres, that a grid of the area may have.
    #[must_use]
    pub fn finest(area: &Area) -> f64 {
        let high = (area.north - area.south) * DEGREE;
        let wide = (area.east - area.west).rem_euclid(360.0) * DEGREE;
        let shrunk = f64::midpoint(area.south, area.north).to_radians().cos();
        // A little over, for the squares that an edge cuts.
        1.01 * (high * wide * shrunk.max(0.1) / MOST as f64).sqrt()
    }

    /// A grid of squares of about `square` metres, all closed; none where the area is not one or
    /// holds too many.
    #[must_use]
    pub fn new(area: &Area, square: f64) -> Option<Self> {
        let high = area.north - area.south;
        let wide = (area.east - area.west).rem_euclid(360.0);
        let north_step = square / DEGREE;
        let shrunk = f64::midpoint(area.south, area.north).to_radians().cos();
        let east_step = north_step / shrunk.max(0.1);
        let count = |span: f64, step: f64| {
            let count = (span / step).ceil();
            (count >= 1.0 && count <= MOST as f64).then_some(count as usize)
        };
        let (columns, rows) = (count(wide, east_step)?, count(high, north_step)?);
        let squares = columns.checked_mul(rows).filter(|&n| n <= MOST)?;
        Some(Self {
            south: area.south,
            west: area.west,
            north_step,
            east_step,
            columns,
            rows,
            covered: vec![0; squares],
            deep: vec![0; squares],
            closed: vec![false; squares],
        })
    }

    /// The place in squares east and north of the south-west corner.
    fn grid(&self, longitude: f64, latitude: f64) -> (f64, f64) {
        (
            turned(longitude - self.west) / self.east_step,
            (latitude - self.south) / self.north_step,
        )
    }

    fn square(&self, column: isize, row: isize) -> Option<usize> {
        let column = usize::try_from(column).ok().filter(|&c| c < self.columns)?;
        let row = usize::try_from(row).ok().filter(|&r| r < self.rows)?;
        Some(row * self.columns + column)
    }

    fn holding(&self, at: Position) -> (isize, isize) {
        let (x, y) = self.grid(at.longitude_degrees(), at.latitude_degrees());
        (x.floor() as isize, y.floor() as isize)
    }

    fn middle(&self, square: usize) -> Option<Position> {
        let column = (square % self.columns) as f64 + 0.5;
        let row = (square / self.columns) as f64 + 0.5;
        Position::from_degrees(
            self.south + row * self.north_step,
            turned(self.west + column * self.east_step),
        )
        .ok()
    }

    /// Adds what the features chart, for water at least `need` metres deep. A feature may be
    /// added any number of times, and in any order.
    pub fn add(&mut self, features: &[Stored<'_>], cells: &[Header], need: f64) {
        for feature in features {
            let values = &feature.record.values;
            let deep = match feature.class {
                Class::Coverage if values.coverage_category == ChartValue::Given(1) => false,
                Class::DepthArea | Class::DredgedArea
                    if values.area_depth().is_some_and(|depth| depth >= need) =>
                {
                    true
                }
                _ => continue,
            };
            let bit = 1u8 << usage_of(cells, feature.cell).unwrap_or(0).min(7);
            for piece in feature.pieces {
                if let Shape::Area(rings) = &piece.shape {
                    for square in self.drawn(rings) {
                        let squares = if deep {
                            &mut self.deep
                        } else {
                            &mut self.covered
                        };
                        if let Some(held) = squares.get_mut(square) {
                            *held |= bit;
                        }
                    }
                }
            }
        }
    }

    /// The squares that an area of these rings touches: those whose middle it holds, and those
    /// that an edge of it passes through.
    fn drawn(&self, rings: &[Vec<Point>]) -> Vec<usize> {
        let mut edges = Vec::new();
        for ring in rings {
            let ring: Vec<(f64, f64)> = ring
                .iter()
                .map(|point| {
                    let (longitude, latitude) = point.degrees();
                    self.grid(longitude, latitude)
                })
                .collect();
            let next = ring.iter().cycle().skip(1);
            edges.extend(ring.iter().zip(next).map(|(&a, &b)| (a, b)));
        }
        let mut touched = Vec::new();
        for &((ax, ay), (bx, by)) in &edges {
            // Far longer than any grid is wide, and no square of it.
            let steps = ((bx - ax).abs().max((by - ay).abs()) * 4.0).ceil();
            let steps = steps.clamp(1.0, 4.0 * MOST as f64) as u32;
            for step in 0..=steps {
                let part = f64::from(step) / f64::from(steps);
                let (x, y) = (ax + (bx - ax) * part, ay + (by - ay) * part);
                touched.extend(self.square(x.floor() as isize, y.floor() as isize));
            }
        }
        // Only the rows that the rings reach: a wide grid has thousands.
        let (low, high) = edges
            .iter()
            .flat_map(|&((_, ay), (_, by))| [ay, by])
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), y| {
                (low.min(y), high.max(y))
            });
        let first_row = (low - 0.5).floor().max(0.0) as usize;
        let beyond_row = (high + 0.5).ceil().clamp(0.0, self.rows as f64) as usize;
        for row in first_row..beyond_row {
            let y = row as f64 + 0.5;
            let mut crossed: Vec<f64> = edges
                .iter()
                .filter(|&&((_, ay), (_, by))| (ay > y) != (by > y))
                .map(|&((ax, ay), (bx, by))| ax + (y - ay) / (by - ay) * (bx - ax))
                .collect();
            crossed.sort_by(f64::total_cmp);
            for &[from, to] in crossed.as_chunks::<2>().0 {
                let first = (from - 0.5).ceil().max(0.0) as usize;
                let beyond = (to - 0.5).floor() + 1.0;
                let beyond = beyond.clamp(0.0, self.columns as f64) as usize;
                touched.extend((first..beyond).map(|column| row * self.columns + column));
            }
        }
        touched
    }

    /// Whether the square is open: the most detailed charts that cover it chart water deep
    /// enough in it, and no piece has closed it.
    fn is_open(&self, square: usize) -> bool {
        let covered = self.covered.get(square).copied().unwrap_or(0);
        let finest = covered.checked_ilog2().map_or(0, |band| 1u8 << band);
        self.deep.get(square).copied().unwrap_or(0) & finest != 0
            && !self.closed.get(square).copied().unwrap_or(true)
    }

    fn neighbours(&self, square: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
        let column = (square % self.columns) as isize;
        let row = (square / self.columns) as isize;
        (-1..=1)
            .flat_map(|north| (-1..=1).map(move |east| (east, north)))
            .filter(|&step| step != (0, 0))
            .filter_map(move |(east, north): (isize, isize)| {
                let square = self.square(column + east, row + north)?;
                Some((square, (east as f64).hypot(north as f64)))
            })
    }

    /// The open square nearest the place, within [`SNAP`] squares.
    fn open_near(&self, at: Position) -> Option<usize> {
        let (column, row) = self.holding(at);
        (-SNAP..=SNAP)
            .flat_map(|north| (-SNAP..=SNAP).map(move |east| (east, north)))
            .filter_map(|(east, north)| {
                let square = self.square(column + east, row + north)?;
                self.is_open(square)
                    .then_some((east * east + north * north, square))
            })
            .min()
            .map(|(_, square)| square)
    }

    /// The shortest way over open squares, as the middles of its squares, keeping off closed
    /// ones where that costs little; none where there is none.
    #[must_use]
    pub fn way(&self, from: Position, to: Position) -> Option<Vec<Position>> {
        let (from, to) = (self.open_near(from)?, self.open_near(to)?);
        // In thousandths of a square, so that the order is total.
        let mut cost = vec![u64::MAX; self.covered.len()];
        let mut came = vec![usize::MAX; self.covered.len()];
        let mut waiting = BinaryHeap::new();
        *cost.get_mut(from)? = 0;
        waiting.push(Reverse((0u64, from)));
        while let Some(Reverse((so_far, square))) = waiting.pop() {
            if square == to {
                break;
            }
            if cost.get(square).is_none_or(|&best| so_far > best) {
                continue;
            }
            for (next, length) in self.neighbours(square) {
                if !self.is_open(next) {
                    continue;
                }
                let edge = self.neighbours(next).any(|(s, _)| !self.is_open(s));
                let weight = if edge { BESIDE } else { 1.0 };
                let through = so_far + (length * weight * 1000.0).round() as u64;
                if let Some(best) = cost.get_mut(next).filter(|best| through < **best) {
                    *best = through;
                    if let Some(back) = came.get_mut(next) {
                        *back = square;
                    }
                    waiting.push(Reverse((through, next)));
                }
            }
        }
        if cost.get(to).is_none_or(|&best| best == u64::MAX) {
            return None;
        }
        let mut way = vec![to];
        let mut at = to;
        while at != from {
            at = *came.get(at)?;
            way.push(at);
        }
        way.reverse();
        way.into_iter().map(|square| self.middle(square)).collect()
    }

    /// How many of the squares about the place, two each way, are open.
    #[must_use]
    pub fn room(&self, at: Position) -> usize {
        let (column, row) = self.holding(at);
        (-2..=2)
            .flat_map(|north| (-2..=2).map(move |east| (east, north)))
            .filter_map(|(east, north)| self.square(column + east, row + north))
            .filter(|&square| self.is_open(square))
            .count()
    }

    /// Closes the squares within `around` squares of the place, which proved to be no way.
    pub fn close(&mut self, at: Position, around: isize) {
        let (column, row) = self.holding(at);
        for north in -around..=around {
            for east in -around..=around {
                let square = self.square(column + east, row + north);
                if let Some(closed) = square.and_then(|s| self.closed.get_mut(s)) {
                    *closed = true;
                }
            }
        }
    }
}
