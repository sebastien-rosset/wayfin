//! GFS and GFS-Wave from NOAA's GRIB filter, on request (SPEC-0221, ADR-0038).

use std::time::Duration;

use engine_api::{Download, Downloaded, ForecastError};

use super::Forecasts;

#[cfg(test)]
mod tests;

/// Where the answers come from.
#[derive(Debug, Clone)]
pub(super) struct Source {
    /// The address of the filter's programs, without a slash at the end.
    pub address: String,
    pub https_only: bool,
    /// Between one request and the next.
    pub pause: Duration,
    /// Milliseconds since 1970 UTC.
    pub now: fn() -> i64,
}

impl Default for Source {
    fn default() -> Self {
        Self {
            address: "https://nomads.ncep.noaa.gov/cgi-bin".to_owned(),
            https_only: true,
            pause: Duration::from_secs(1),
            now: crate::inputs::computer_clock,
        }
    }
}

pub(super) fn download(
    _forecasts: &mut Forecasts,
    _source: &Source,
    _request: &Download,
    _progress: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<Downloaded, ForecastError> {
    Err(ForecastError::Failed("not written yet".to_owned()))
}
