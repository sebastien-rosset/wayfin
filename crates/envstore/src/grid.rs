//! A regular latitude and longitude grid, and where a place falls on it.

use engine_api::Position;

/// A grid in degrees: rows from south to north, each row from west to east.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    /// Latitude of the southern row.
    pub south: f64,
    /// Longitude of the western column, from -180 up to 180.
    pub west: f64,
    /// From one row to the next.
    pub latitude_step: f64,
    /// From one column to the next, eastward.
    pub longitude_step: f64,
    /// Rows.
    pub rows: usize,
    /// Columns.
    pub columns: usize,
}

/// The points around a place and how much each counts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stencil {
    /// Row, column and weight of the four points; a point can occur twice, with a weight of 0.
    pub points: [(usize, usize, f64); 4],
    /// Which of them is nearest to the place.
    pub nearest: usize,
    /// The place is on a point of the grid.
    pub on_point: bool,
}

/// How near to a point, in steps, a place is on it.
const ON: f64 = 1e-6;

/// The first of the two points around a place `at` steps along a side of `count` points, the
/// second, and how far the place is from the first toward the second.
// Indexes are checked against the count before they are cast.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
fn pair(at: f64, count: usize, wraps: bool) -> Option<(usize, usize, f64)> {
    let at = if (at - at.round()).abs() <= ON {
        at.round()
    } else {
        at
    };
    let end = if wraps { count } else { count - 1 };
    if !(at >= 0.0 && at <= end as f64) {
        return None;
    }
    let mut first = (at.floor() as usize).min(count - 1);
    let part = at - at.floor();
    if wraps && at >= count as f64 {
        first = 0;
    }
    let second = if wraps {
        (first + 1) % count
    } else {
        first.saturating_add(1).min(count - 1)
    };
    Some((first, second, part))
}

impl Grid {
    /// Whether the grid covers every longitude.
    #[must_use]
    // A grid has far fewer columns than 2^52.
    #[allow(clippy::cast_precision_loss)]
    pub fn is_global(&self) -> bool {
        // Files give their ends rounded: NOAA's wave model says 359.750016 for 359.75.
        self.columns > 1
            && (self.columns as f64 * self.longitude_step - 360.0).abs()
                < self.longitude_step / 100.0
    }

    /// Whether this grid has all of another's area, no coarser.
    #[must_use]
    // A grid has far fewer points along a side than 2^52.
    #[allow(clippy::cast_precision_loss)]
    pub fn covers(&self, other: &Grid) -> bool {
        let span = |count: usize, step: f64| count.saturating_sub(1) as f64 * step;
        let fine = self.latitude_step <= other.latitude_step * 1.001
            && self.longitude_step <= other.longitude_step * 1.001;
        let top = |grid: &Grid| grid.south + span(grid.rows, grid.latitude_step);
        let latitudes = self.south <= other.south + ON && top(self) >= top(other) - ON;
        let mut east = (other.west - self.west).rem_euclid(360.0);
        if east > 360.0 - ON {
            east = 0.0;
        }
        let longitudes = self.is_global()
            || east + span(other.columns, other.longitude_step)
                <= span(self.columns, self.longitude_step) + ON;
        fine && latitudes && longitudes
    }

    /// The points around a place, or `None` outside the grid. A grid that covers every longitude
    /// has no edge between its last and first columns.
    #[must_use]
    pub fn stencil(&self, position: Position) -> Option<Stencil> {
        if self.rows == 0 || self.columns == 0 {
            return None;
        }
        // Steps from the first point; a side of one point has no step.
        let steps = |distance: f64, step: f64, count: usize| {
            if count > 1 {
                (step > 0.0).then_some(distance / step)
            } else {
                (distance.abs() <= ON).then_some(0.0)
            }
        };
        let north = position.latitude_degrees() - self.south;
        let mut east = (position.longitude_degrees() - self.west).rem_euclid(360.0);
        // A hair west of the first column is on it.
        if east > 360.0 - ON && !self.is_global() {
            east = 0.0;
        }
        let (row, above, up) = pair(
            steps(north, self.latitude_step, self.rows)?,
            self.rows,
            false,
        )?;
        let (column, beside, along) = pair(
            steps(east, self.longitude_step, self.columns)?,
            self.columns,
            self.is_global(),
        )?;
        Some(Stencil {
            points: [
                (row, column, (1.0 - up) * (1.0 - along)),
                (row, beside, (1.0 - up) * along),
                (above, column, up * (1.0 - along)),
                (above, beside, up * along),
            ],
            nearest: usize::from(up > 0.5) * 2 + usize::from(along > 0.5),
            on_point: up == 0.0 && along == 0.0,
        })
    }
}

#[cfg(test)]
mod tests;
