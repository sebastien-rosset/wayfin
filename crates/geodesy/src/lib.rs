//! Geodesy on the WGS84 ellipsoid: positions, distances and bearings, great-circle and
//! rhumb-line legs, cross-track error and map projections.
//!
//! Pure computation: no I/O, no UI, no GPU, no other workspace crate. Accuracy targets and test
//! references are defined per function in its spec; values are checked against GeographicLib.
//!
//! Spec: `specs/0004-geodesy.md`. Angles are radians and distances metres internally; the
//! [`Angle`] and [`Distance`] types make the unit explicit at every boundary. Azimuths and
//! courses are measured clockwise from true north.
//!
//! The acceptance tests were written first (`tests/reference.rs`, `tests/properties.rs`,
//! `tests/edge_cases.rs`); the functions below are placeholders until SPEC-0004 is implemented.

pub mod geodesic;
mod leg;
mod position;
pub mod rhumb_line;
mod units;

pub use leg::{Leg, LegKind, SegmentDistance};
pub use position::{Position, PositionError};
pub use units::{Angle, Distance};

/// Why a direct problem (start, azimuth or course, distance) has no valid end position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectError {
    /// The azimuth, course or distance is NaN or infinite.
    NotFinite,
    /// A rhumb line would pass beyond a pole, where it is not defined.
    BeyondPole,
}
