//! A decoded field on its way into the store.

use engine_api::Source;

use crate::grid::Grid;
use crate::sample::Component;

/// One component of one dataset on one grid at one time, to be kept. Times are in milliseconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// Which dataset.
    pub source: Source,
    /// What it holds.
    pub component: Component,
    /// The valid time; for an interval, its end.
    pub valid: i64,
    /// The start of the interval; `None` for a value at one time.
    pub interval_start: Option<i64>,
    /// Where the values are.
    pub grid: Grid,
    /// `rows * columns` values, row by row.
    pub values: Vec<Option<f32>>,
}
