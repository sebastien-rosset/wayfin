//! What lateral marks say of where the buoyed channel is (SPEC-0205).

use engine_api::ChartValue;

use crate::model::Attribute;
use crate::plane::Xy;
use crate::query::marks;

/// The farthest apart that two marks make a pair, in metres.
pub const GATE: f64 = 300.0;

/// Whether what a mark shows makes it a port-hand one (CATLAM 1 and 3) or a starboard-hand one
/// (2 and 4).
#[must_use]
pub fn port_hand(attributes: &[Attribute]) -> Option<bool> {
    match marks(attributes).lateral {
        ChartValue::Given(1 | 3) => Some(true),
        ChartValue::Given(2 | 4) => Some(false),
        _ => None,
    }
}

/// Whether the mark is of a preferred channel (CATLAM 3 and 4), where channels divide: it has one
/// on each side of it.
#[must_use]
pub fn junction(attributes: &[Attribute]) -> bool {
    matches!(marks(attributes).lateral, ChartValue::Given(3 | 4))
}

/// The pairs of a port-hand and a starboard-hand mark that are each the other's nearest of the
/// opposite hand, within [`GATE`]. Each mark is its hand, true for port, and its place; a pair is
/// the port-hand mark's number, then the other's.
#[must_use]
pub fn pairs(marks: &[(bool, Xy)]) -> Vec<(usize, usize)> {
    let nearest = |of: (bool, Xy)| {
        marks
            .iter()
            .enumerate()
            .filter(|(_, other)| other.0 != of.0)
            .map(|(i, other)| ((other.1.x - of.1.x).hypot(other.1.y - of.1.y), i))
            .filter(|&(distance, _)| distance <= GATE)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i)| i)
    };
    marks
        .iter()
        .enumerate()
        .filter(|(_, mark)| mark.0)
        .filter_map(|(port, &mark)| {
            let other = nearest(mark)?;
            (nearest(*marks.get(other)?) == Some(port)).then_some((port, other))
        })
        .collect()
}
