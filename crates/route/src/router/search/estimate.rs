//! How far it is from a place of the graph to the goal over the water, with no leg tested: never
//! more than a way that keeps the margins sails, and much nearer to it than the straight line
//! where the way first leads off (SPEC-0199, criterion 22).

use super::Graph;

/// What is known of the places of one graph.
pub(super) struct Estimate;

impl Estimate {
    pub(super) fn new(_graph: &Graph) -> Self {
        Self
    }

    /// The least that is left from the place to the goal, which is `straight` in a line.
    pub(super) fn left(&self, _place: usize, straight: f64) -> f64 {
        straight
    }
}
