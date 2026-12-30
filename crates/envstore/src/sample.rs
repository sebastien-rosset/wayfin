//! What a dataset says of a place and time (SPEC-0220, "Interpolation").

use engine_api::{Measure, Position, Sampled};

use crate::grid::Grid;

/// What a stored field holds: a measure, or one component of the wind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Component {
    /// Wind towards the east, m/s.
    WindEastward,
    /// Wind towards the north, m/s.
    WindNorthward,
    /// Any measure but the wind. Directions are in radians.
    Scalar(Measure),
}

/// One time step of one component. Times are in milliseconds since 1970 UTC.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    /// What the store knows the field as.
    pub field: u64,
    /// What it holds.
    pub component: Component,
    /// The valid time; for an interval, its end.
    pub valid: i64,
    /// The start of the interval the value covers; `None` for a value at one time.
    pub interval_start: Option<i64>,
    /// Where its values are.
    pub grid: Grid,
}

/// Where the values of fields come from.
pub trait Values {
    /// Why reading fails.
    type Error;

    /// The value of one point, or `None` when the field has none there.
    ///
    /// # Errors
    ///
    /// When the store fails.
    fn value(&mut self, field: u64, row: usize, column: usize) -> Result<Option<f64>, Self::Error>;
}

/// What the steps of one dataset say of a place and time, in the order of [`Measure`]; empty when
/// none of its grids covers the place.
///
/// # Errors
///
/// When a value cannot be read.
pub fn sample<V: Values>(
    steps: &[Step],
    values: &mut V,
    position: Position,
    time: i64,
) -> Result<Vec<Sampled>, V::Error> {
    let _ = (steps, values, position, time);
    Ok(Vec::new())
}

#[cfg(test)]
mod tests;
