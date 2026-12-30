//! How close each target will come (SPEC-0108).

use crate::Monotonic;

/// Where a target is from the own vessel and how close the two will come, on straight lines at the
/// speeds and courses they have now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Approach {
    /// The distance to it at `at`, in metres.
    pub distance: f64,
    /// The distance at the closest point of approach, in metres.
    pub cpa: f64,
    /// Seconds from `at` to the closest point of approach, negative once it has passed. `None`
    /// when the two do not move relative to each other.
    pub tcpa: Option<f64>,
    /// When this was worked out.
    pub at: Monotonic,
}
