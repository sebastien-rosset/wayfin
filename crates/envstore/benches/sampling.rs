//! Sampling times at the reference load of `[timeline]` (SPEC-0220, criterion 12): a 7-day 0.25°
//! forecast over an ocean passage, held as the store holds it, in chunks.
//!
//! `cargo bench -p envstore --bench sampling`

#![allow(clippy::print_stdout, clippy::expect_used, clippy::disallowed_methods)]

use std::convert::Infallible;
use std::hint::black_box;
use std::time::Instant;

use engine_api::{Measure, Position};
use envstore::chunk::{Chunk, TILE};
use envstore::grid::Grid;
use envstore::sample::{Component, Step, Values, sample};

/// 40° of latitude by 60° of longitude.
const GRID: Grid = Grid {
    south: 10.0,
    west: -180.0,
    latitude_step: 0.25,
    longitude_step: 0.25,
    rows: 161,
    columns: 241,
};
/// Every 3 hours for 7 days.
const TIMES: i64 = 57;
const STEP: i64 = 3 * 3_600_000;

/// The tiles of each field.
struct Tiles(Vec<Vec<Chunk>>);

impl Values for Tiles {
    type Error = Infallible;

    fn value(&mut self, field: u64, row: usize, column: usize) -> Result<Option<f64>, Infallible> {
        let across = GRID.columns.div_ceil(TILE);
        let width = TILE.min(GRID.columns - column / TILE * TILE);
        let tile = usize::try_from(field).expect("field");
        let chunk = &self.0[tile][row / TILE * across + column / TILE];
        Ok(chunk.value(row % TILE * width + column % TILE))
    }
}

fn main() {
    let components = [
        Component::WindEastward,
        Component::WindNorthward,
        Component::Scalar(Measure::Gust),
        Component::Scalar(Measure::Pressure),
        Component::Scalar(Measure::WaveHeight),
        Component::Scalar(Measure::MeanWaveDirection),
        Component::Scalar(Measure::PeakWavePeriod),
    ];
    let mut steps = Vec::new();
    let mut fields = Vec::new();
    for component in components {
        for time in 0..TIMES {
            steps.push(Step {
                field: fields.len() as u64,
                component,
                valid: time * STEP,
                interval_start: None,
                grid: GRID,
            });
            let mut tiles = Vec::new();
            for top in (0..GRID.rows).step_by(TILE) {
                for left in (0..GRID.columns).step_by(TILE) {
                    let values: Vec<Option<f32>> = (top..GRID.rows.min(top + TILE))
                        .flat_map(|row| {
                            (left..GRID.columns.min(left + TILE))
                                .map(move |column| Some((row + column) as f32 * 0.1))
                        })
                        .collect();
                    tiles.push(Chunk::pack(&values));
                }
            }
            fields.push(tiles);
        }
    }
    let mut tiles = Tiles(fields);
    // Places and times spread over the whole load.
    let places: Vec<(Position, i64)> = (0..10_000_u32)
        .map(|i| {
            let part = |n: u32| f64::from(i.wrapping_mul(n) % 10_000) / 10_000.0;
            let position =
                Position::from_degrees(10.0 + 40.0 * part(7919), -180.0 + 60.0 * part(104_729))
                    .expect("position");
            (position, i64::from(i) * ((TIMES - 1) * STEP) / 10_000)
        })
        .collect();
    for count in [1, places.len()] {
        let rounds = 200_000 / (count * 10).max(1) + 5;
        let started = Instant::now();
        for _ in 0..rounds {
            for &(position, time) in &places[..count] {
                black_box(sample(&steps, &mut tiles, black_box(position), time).expect("sample"));
            }
        }
        let each = started.elapsed() / u32::try_from(rounds).expect("rounds");
        println!("{count} places and times: {each:?}");
    }
}
