//! The text of a request to Saildocs, which answers an email with a GRIB file (SPEC-0253).

use engine_api::{Download, EmailRequest, ForecastError};

#[cfg(test)]
mod tests;

pub(super) fn request(wanted: &Download, spacing: f64) -> Result<EmailRequest, ForecastError> {
    let _ = (wanted, spacing);
    Err(ForecastError::BadRequest("not yet".to_owned()))
}
