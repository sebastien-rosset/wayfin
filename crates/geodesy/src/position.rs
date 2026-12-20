//! Positions on the WGS84 ellipsoid.

/// Why a position could not be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionError {
    /// Latitude or longitude is NaN or infinite.
    NotFinite,
    /// Latitude is outside ±90°.
    LatitudeOutOfRange,
}

/// A geodetic latitude and longitude on WGS84.
///
/// Always valid: latitude in [−90°, 90°], longitude in (−180°, 180°]. At a pole the longitude
/// is kept as given; it fixes the meridian from which azimuths at the pole are measured, as in
/// GeographicLib.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Position {
    lat: f64,
    lon: f64,
}

impl Position {
    /// A position from latitude and longitude in degrees.
    ///
    /// Rejects NaN, infinities and latitudes outside ±90°; normalises the longitude into
    /// (−180°, 180°].
    pub fn from_degrees(latitude: f64, longitude: f64) -> Result<Self, PositionError> {
        // Placeholder until SPEC-0004 is implemented: no validation, no normalisation.
        Ok(Position {
            lat: latitude.to_radians(),
            lon: longitude.to_radians(),
        })
    }

    /// A position from latitude and longitude in radians.
    ///
    /// Rejects NaN, infinities and latitudes outside ±π/2; normalises the longitude into
    /// (−π, π].
    pub fn from_radians(latitude: f64, longitude: f64) -> Result<Self, PositionError> {
        // Placeholder until SPEC-0004 is implemented: no validation, no normalisation.
        Ok(Position {
            lat: latitude,
            lon: longitude,
        })
    }

    /// Latitude in degrees, in [−90, 90].
    pub fn latitude_degrees(&self) -> f64 {
        self.lat.to_degrees()
    }

    /// Longitude in degrees, in (−180, 180].
    pub fn longitude_degrees(&self) -> f64 {
        self.lon.to_degrees()
    }

    /// Latitude in radians, in [−π/2, π/2].
    pub fn latitude_radians(&self) -> f64 {
        self.lat
    }

    /// Longitude in radians, in (−π, π].
    pub fn longitude_radians(&self) -> f64 {
        self.lon
    }
}
