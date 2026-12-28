//! A flat map of an area whose distances are never more than the true ones.

use engine_api::Area;
use geodesy::Position;

use super::MAX_SPAN_DEGREES;
use crate::pieces::Point;

/// The radius of WGS84 and the square of its eccentricity.
const RADIUS: f64 = 6_378_137.0;
const ECCENTRICITY_SQUARED: f64 = 0.006_694_379_990_14;

/// How far outside the area, in degrees of latitude, the scales still hold.
const BEYOND: f64 = 0.1;

/// A place in metres east and north of the south-western corner.
pub(crate) use crate::plane::Xy;

/// The map: straight lines in latitude and longitude stay straight.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Flat {
    west: f64,
    south: f64,
    /// Metres in a degree of longitude, at the latitude farthest from the equator.
    east: f64,
    /// Metres in a degree of latitude, at the latitude nearest it.
    north: f64,
}

/// The position of a stored one.
pub(crate) fn position(at: Point) -> Option<Position> {
    let (longitude, latitude) = at.degrees();
    Position::from_degrees(latitude, longitude).ok()
}

impl Flat {
    /// The map of the area, when it is one of at most [`MAX_SPAN_DEGREES`].
    pub(crate) fn over(area: &Area) -> Option<Self> {
        let width = (area.east - area.west).rem_euclid(360.0);
        let valid = (-90.0..=90.0).contains(&area.south)
            && (-90.0..=90.0).contains(&area.north)
            && (-180.0..=180.0).contains(&area.west)
            && (-180.0..=180.0).contains(&area.east)
            && area.south <= area.north
            && area.north - area.south <= MAX_SPAN_DEGREES
            && width <= MAX_SPAN_DEGREES;
        if !valid {
            return None;
        }
        let far = (area.south.abs().max(area.north.abs()) + BEYOND).min(89.9);
        let near = if area.south <= 0.0 && area.north >= 0.0 {
            0.0
        } else {
            (area.south.abs().min(area.north.abs()) - BEYOND).max(0.0)
        };
        let degree = std::f64::consts::PI / 180.0;
        let under =
            |latitude: f64| 1.0 - ECCENTRICITY_SQUARED * latitude.to_radians().sin().powi(2);
        Some(Self {
            west: area.west,
            south: area.south,
            east: RADIUS / under(far).sqrt() * far.to_radians().cos() * degree,
            north: RADIUS * (1.0 - ECCENTRICITY_SQUARED) / (under(near) * under(near).sqrt())
                * degree,
        })
    }

    fn at(&self, longitude: f64, latitude: f64) -> Xy {
        let turned = longitude - self.west;
        let turned = turned - 360.0 * (turned / 360.0).round();
        Xy {
            x: turned * self.east,
            y: (latitude - self.south) * self.north,
        }
    }

    pub(crate) fn xy(&self, position: Position) -> Xy {
        self.at(position.longitude_degrees(), position.latitude_degrees())
    }

    pub(crate) fn edge(&self, a: Point, b: Point) -> (Xy, Xy) {
        (self.stored(a), self.stored(b))
    }

    pub(crate) fn stored(&self, at: Point) -> Xy {
        let (longitude, latitude) = at.degrees();
        self.at(longitude, latitude)
    }

    /// The position of a place of the map.
    pub(crate) fn back(&self, at: Xy) -> Option<Position> {
        let longitude = self.west + at.x / self.east;
        let longitude = longitude - 360.0 * (longitude / 360.0).round();
        Position::from_degrees(self.south + at.y / self.north, longitude).ok()
    }
}
