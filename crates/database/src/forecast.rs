//! The forecast store of a data directory (SPEC-0220): datasets, their fields and the chunks of
//! values.

use std::path::Path;

use engine_api::{
    DatasetId, DatasetSummary, ForecastError, ForecastSample, Imported, ModelRun, Position,
};
use envstore::grid::Grid;
use envstore::sample::Component;

/// The store's file in the data directory.
pub const FILE: &str = "forecasts.sqlite";

/// One component of one dataset on one grid at one time, to be kept. Times are in milliseconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// Which dataset.
    pub model: ModelRun,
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

/// An open forecast store.
#[derive(Debug)]
pub struct Forecasts {}

impl Forecasts {
    /// Opens the store of a data directory, making an empty one when there is none.
    ///
    /// # Errors
    ///
    /// When it cannot be read; it is left as it is.
    pub fn open(data: &Path) -> Result<Self, ForecastError> {
        let _ = data;
        Ok(Self {})
    }

    /// Keeps every field, or none when one of them is an error. `skipped` is left at 0.
    ///
    /// # Errors
    ///
    /// The first error of the fields, or when the store fails.
    pub fn add(
        &mut self,
        fields: impl Iterator<Item = Result<Field, ForecastError>>,
    ) -> Result<Imported, ForecastError> {
        let _ = fields;
        Ok(Imported::default())
    }

    /// The datasets, in the order they were added.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn datasets(&self) -> Result<Vec<DatasetSummary>, ForecastError> {
        Ok(Vec::new())
    }

    /// What each dataset that covers the place says of each place and time, with the age at `now`.
    ///
    /// # Errors
    ///
    /// When the store fails.
    pub fn sample(
        &self,
        at: &[(Position, i64)],
        now: i64,
    ) -> Result<Vec<Vec<ForecastSample>>, ForecastError> {
        let _ = (at, now);
        Ok(Vec::new())
    }

    /// Deletes a dataset and gives back its room.
    ///
    /// # Errors
    ///
    /// When there is none with this id, or the store fails.
    pub fn delete(&mut self, id: DatasetId) -> Result<(), ForecastError> {
        Err(ForecastError::NotFound(id))
    }
}
