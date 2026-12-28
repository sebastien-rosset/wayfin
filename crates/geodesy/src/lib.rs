//! Geodesy on the WGS84 ellipsoid: positions, distances and bearings, great-circle and
//! rhumb-line legs and cross-track error. Map projections are a separate spec.
//!
//! Pure computation: no I/O, no UI, no GPU, no other workspace crate. Accuracy targets and test
//! references are defined per function in its spec; values are checked against GeographicLib.
//!
//! Spec: `specs/0004-geodesy.md`. Angles are radians and distances metres internally; the
//! [`Angle`] and [`Distance`] types make the unit explicit at every boundary. Azimuths and
//! courses are measured clockwise from true north.
//!
//! Geodesics (the inverse and direct problems) use `geographiclib-rs` behind this crate's own
//! types (ADR-0022). Rhumb lines, cross-track and along-track distance and the distance to a leg
//! segment are implemented here.

pub mod cpa;
pub mod geodesic;
mod leg;
pub mod magnetic;
mod position;
pub mod rhumb_line;
pub mod sun;
mod units;

pub use leg::{Leg, LegKind, Offsets, SegmentDistance};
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
