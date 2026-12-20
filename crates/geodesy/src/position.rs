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
    // Each coordinate is kept in both units: exactly as given in the unit it was built from, and
    // converted in the other. Passing the original degrees to the geodesic solver avoids a
    // degrees-to-radians-to-degrees round trip, which would move a position by up to a few
    // 1e-10 m and spoil the azimuth of a centimetre-long leg.
    lat: f64,
    lon: f64,
    lat_deg: f64,
    lon_deg: f64,
}

impl Position {
    /// A position from latitude and longitude in degrees.
    ///
    /// Rejects NaN, infinities and latitudes outside ±90°; normalises the longitude into
    /// (−180°, 180°].
    pub fn from_degrees(latitude: f64, longitude: f64) -> Result<Self, PositionError> {
        if !latitude.is_finite() || !longitude.is_finite() {
            return Err(PositionError::NotFinite);
        }
        if latitude.abs() > 90.0 {
            return Err(PositionError::LatitudeOutOfRange);
        }
        // `%` is exact, so a longitude already in range is returned unchanged.
        let mut lon = longitude % 360.0;
        if lon > 180.0 {
            lon -= 360.0;
        } else if lon <= -180.0 {
            lon += 360.0;
        }
        Ok(Position {
            lat: latitude.to_radians(),
            lon: if lon == 180.0 {
                core::f64::consts::PI
            } else {
                lon.to_radians()
            },
            lat_deg: latitude,
            lon_deg: lon,
        })
    }

    /// A position from latitude and longitude in radians.
    ///
    /// Rejects NaN, infinities and latitudes outside ±π/2; normalises the longitude into
    /// (−π, π].
    pub fn from_radians(latitude: f64, longitude: f64) -> Result<Self, PositionError> {
        use core::f64::consts::{FRAC_PI_2, PI, TAU};
        if !latitude.is_finite() || !longitude.is_finite() {
            return Err(PositionError::NotFinite);
        }
        if latitude.abs() > FRAC_PI_2 {
            return Err(PositionError::LatitudeOutOfRange);
        }
        let mut lon = longitude % TAU;
        if lon > PI {
            lon -= TAU;
        } else if lon <= -PI {
            lon += TAU;
        }
        Ok(Position {
            lat: latitude,
            lon,
            lat_deg: if latitude.abs() == FRAC_PI_2 {
                90.0_f64.copysign(latitude)
            } else {
                latitude.to_degrees()
            },
            lon_deg: if lon == PI { 180.0 } else { lon.to_degrees() },
        })
    }

    /// True when both positions are the same place: equal latitude and longitude, or the same
    /// pole whatever longitude it was given with.
    pub(crate) fn coincides_with(&self, other: &Position) -> bool {
        self.lat == other.lat
            && (self.lon == other.lon || self.lat.abs() == core::f64::consts::FRAC_PI_2)
    }

    /// Latitude in degrees, in [−90, 90].
    pub fn latitude_degrees(&self) -> f64 {
        self.lat_deg
    }

    /// Longitude in degrees, in (−180, 180].
    pub fn longitude_degrees(&self) -> f64 {
        self.lon_deg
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
