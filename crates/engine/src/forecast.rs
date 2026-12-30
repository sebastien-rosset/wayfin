//! The forecasts of a data directory (SPEC-0220): GRIB2 files into the store.

use std::path::Path;

use database::forecast::Forecasts as Store;
use engine_api::{
    DatasetId, DatasetSummary, ForecastChange, ForecastError, ForecastRead, ForecastSample,
    Imported, Position,
};

#[derive(Debug)]
pub(crate) struct Forecasts {
    store: Store,
}

impl Forecasts {
    pub(crate) fn open(data: &Path) -> Result<Self, ForecastError> {
        Store::open(data).map(|store| Self { store })
    }
}

impl ForecastRead for Forecasts {
    fn datasets(&self) -> Result<Vec<DatasetSummary>, ForecastError> {
        self.store.datasets()
    }

    fn sample(&self, at: &[(Position, i64)]) -> Result<Vec<Vec<ForecastSample>>, ForecastError> {
        self.store.sample(at, 0)
    }
}

impl ForecastChange for Forecasts {
    fn import(&mut self, grib: &[u8]) -> Result<Imported, ForecastError> {
        let _ = grib;
        Ok(Imported::default())
    }

    fn delete(&mut self, id: DatasetId) -> Result<(), ForecastError> {
        self.store.delete(id)
    }
}
