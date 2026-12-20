//! Geodesics on WGS84: the shortest path between two positions (inverse and direct problems).
//!
//! Accuracy (SPEC-0004): distance within 0.1 mm and azimuths within 1e-9 rad of GeographicLib,
//! except that azimuths are not defined to that accuracy within 1 km of the antipodal point.

use geographiclib_rs::{DirectGeodesic, Geodesic, InverseGeodesic};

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
    if a.coincides_with(&b) {
        return GeodesicInverse {
            distance: Distance::ZERO,
            initial_azimuth: Angle::ZERO,
            final_azimuth: Angle::ZERO,
        };
    }
    let (s12, azi1, azi2, _arc): (f64, f64, f64, f64) = Geodesic::wgs84().inverse(
        a.latitude_degrees(),
        a.longitude_degrees(),
        b.latitude_degrees(),
        b.longitude_degrees(),
    );
    GeodesicInverse {
        distance: Distance::from_metres(s12),
        initial_azimuth: Angle::from_degrees(azi1),
        final_azimuth: Angle::from_degrees(azi2),
    }
}

/// End of the geodesic leaving `start` at `azimuth` after `distance` (negative goes backwards).
///
/// Returns [`DirectError::NotFinite`] for a NaN or infinite azimuth or distance, or an azimuth
/// too large to convert to degrees.
pub fn direct(
    start: Position,
    azimuth: Angle,
    distance: Distance,
) -> Result<GeodesicDirect, DirectError> {
    if !azimuth.degrees().is_finite() || !distance.metres().is_finite() {
        return Err(DirectError::NotFinite);
    }
    let (lat2, lon2, azi2): (f64, f64, f64) = Geodesic::wgs84().direct(
        start.latitude_degrees(),
        start.longitude_degrees(),
        azimuth.degrees(),
        distance.metres(),
    );
    // The library returns a latitude within ±90° and a finite longitude for finite input; a
    // failure here would mean a non-finite result, reported rather than hidden.
    let end = Position::from_degrees(lat2, lon2).map_err(|_| DirectError::NotFinite)?;
    Ok(GeodesicDirect {
        end,
        final_azimuth: Angle::from_degrees(azi2),
    })
}
