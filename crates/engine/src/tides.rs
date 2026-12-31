//! The tide stations of a data directory (SPEC-0256): fetched from NOAA, kept, and predicted.

use std::path::Path;
use std::time::Duration;

use engine_api::{
    Area, TideChange, TideError, TidePrediction, TideRead, TideStation, TidesDownloaded,
};

pub(crate) mod noaa;
#[cfg(test)]
mod tests;

/// Where stations are fetched from.
#[derive(Debug)]
pub(crate) struct Source {
    /// The address of NOAA's metadata service, without a slash at the end.
    pub address: String,
    pub https_only: bool,
    /// Between one request and the next.
    pub pause: Duration,
}

#[derive(Debug)]
pub(crate) struct Tides {
    source: Source,
}

impl Tides {
    pub(crate) fn open(_data: &Path) -> Result<Self, TideError> {
        Err(TideError::Failed("not made yet".to_owned()))
    }
}

impl TideRead for Tides {
    fn stations(&self, _area: Area) -> Result<Vec<TideStation>, TideError> {
        Err(TideError::Failed("not made yet".to_owned()))
    }

    fn predict(&self, _id: &str, _times: &[i64]) -> Result<TidePrediction, TideError> {
        Err(TideError::Failed("not made yet".to_owned()))
    }
}

impl TideChange for Tides {
    fn download(
        &mut self,
        _area: Area,
        _progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<TidesDownloaded, TideError> {
        Err(TideError::Failed("not made yet".to_owned()))
    }
}
