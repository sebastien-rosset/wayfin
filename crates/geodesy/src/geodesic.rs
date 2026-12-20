//! Geodesics on WGS84: the shortest path between two positions (inverse and direct problems).
//!
//! Accuracy (SPEC-0004): distance within 0.1 mm and azimuths within 1e-9 rad of GeographicLib,
//! except that azimuths are not defined to that accuracy within 1 km of the antipodal point.

use crate::{Angle, DirectError, Distance, Position};

/// Solution of the inverse problem.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeodesicInverse {
    /// Length of the shortest geodesic, in metres.
    pub distance: Distance,
    /// Azimuth at the first position, clockwise from true north.
    pub initial_azimuth: Angle,
    /// Azimuth at the second position (direction of travel there), clockwise from true north.
    pub final_azimuth: Angle,
}

/// Solution of the direct problem.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeodesicDirect {
    /// End position.
    pub end: Position,
    /// Azimuth at the end position (direction of travel there), clockwise from true north.
    pub final_azimuth: Angle,
}

/// Shortest geodesic from `a` to `b`.
///
/// Coincident positions (including one pole given with two longitudes) have a distance of
/// exactly 0 and, by convention, both azimuths 0 (true north).
pub fn inverse(a: Position, b: Position) -> GeodesicInverse {
    // Placeholder until SPEC-0004 is implemented.
    let _ = (a, b);
    GeodesicInverse {
        distance: Distance::ZERO,
        initial_azimuth: Angle::ZERO,
        final_azimuth: Angle::ZERO,
    }
}

/// End of the geodesic leaving `start` at `azimuth` after `distance` (negative goes backwards).
///
/// Returns [`DirectError::NotFinite`] for a NaN or infinite azimuth or distance.
pub fn direct(
    start: Position,
    azimuth: Angle,
    distance: Distance,
) -> Result<GeodesicDirect, DirectError> {
    // Placeholder until SPEC-0004 is implemented.
    let _ = distance;
    Ok(GeodesicDirect {
        end: start,
        final_azimuth: azimuth,
    })
}
