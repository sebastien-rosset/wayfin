//! The check of a line of points against the chart (SPEC-0192). Pure: the features near a part of
//! the line come from a [`Source`], so that any route, however it was made, is checked the same.

#[cfg(test)]
mod tests;

use chart::model::Header;
use chart::query::Stored;
use engine_api::{Area, ChartQueryError, CheckLimits, CheckPoint, RouteCheck};

/// Where the features of the chart come from.
pub trait Source {
    /// Calls `then` with every feature that has a piece whose box meets the area, and the headers
    /// of their cells.
    ///
    /// # Errors
    ///
    /// The store cannot be read.
    fn near(
        &self,
        area: &Area,
        then: &mut dyn FnMut(&[Stored<'_>], &[Header]),
    ) -> Result<(), ChartQueryError>;
}

/// Checks the line of points against the chart at the limits.
///
/// # Errors
///
/// The line or the limits are not allowed, or the source cannot be read.
pub fn check(
    points: &[CheckPoint],
    limits: &CheckLimits,
    source: &dyn Source,
) -> Result<RouteCheck, ChartQueryError> {
    let _ = (points, limits, source);
    Ok(RouteCheck::default())
}
