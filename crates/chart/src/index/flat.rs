//! A flat map of an area whose distances are never more than the true ones.

use engine_api::Area;
use geodesy::Position;

use super::MAX_SPAN_DEGREES;
use crate::pieces::Point;

/// The radius of WGS84 and the square of its eccentricity.
const RADIUS: f64 = 6_378_137.0;
const ECCENTRICITY_SQUARED: f64 = 0.006_694_379_990_14;

/// How far outside the area, in degrees, the scales still hold and hazards are kept.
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
    /// The north-eastern corner of the area.
    extent: (f64, f64),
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
            // All the way round would look like no width at all.
            && area.east - area.west < 360.0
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
        let degree = 1.0_f64.to_radians();
        let under =
            |latitude: f64| 1.0 - ECCENTRICITY_SQUARED * latitude.to_radians().sin().powi(2);
        let mut flat = Self {
            west: area.west,
            south: area.south,
            east: RADIUS / under(far).sqrt() * far.to_radians().cos() * degree,
            north: RADIUS * (1.0 - ECCENTRICITY_SQUARED) / (under(near) * under(near).sqrt())
                * degree,
            extent: (0.0, 0.0),
        };
        flat.extent = (width * flat.east, (area.north - area.south) * flat.north);
        Some(flat)
    }

    /// The box of the area: west, east, south, north.
    pub(crate) fn area(&self) -> [f64; 4] {
        [0.0, self.extent.0, 0.0, self.extent.1]
    }

    /// The box that hazards are kept in: the area and [`BEYOND`] around it.
    pub(crate) fn kept(&self) -> [f64; 4] {
        let (x, y) = (BEYOND * self.east, BEYOND * self.north);
        [-x, self.extent.0 + x, -y, self.extent.1 + y]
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

    /// The places of a line or ring, each the short way round from the one before, so that no
    /// edge goes round the back of the earth.
    pub(crate) fn line(&self, points: &[Point]) -> Vec<Xy> {
        let mut before: Option<(f64, f64)> = None;
        points
            .iter()
            .map(|at| {
                let (longitude, latitude) = at.degrees();
                let mut place = self.at(longitude, latitude);
                if let Some((last, x)) = before {
                    let step = longitude - last;
                    place.x = x + (step - 360.0 * (step / 360.0).round()) * self.east;
                }
                before = Some((longitude, place.x));
                place
            })
            .collect()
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

/// The part of the edge inside the box, if any.
pub(crate) fn clip(a: Xy, b: Xy, [west, east, south, north]: [f64; 4]) -> Option<(Xy, Xy)> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (mut low, mut high) = (0.0_f64, 1.0_f64);
    for (step, room) in [
        (-dx, a.x - west),
        (dx, east - a.x),
        (-dy, a.y - south),
        (dy, north - a.y),
    ] {
        if step == 0.0 {
            if room < 0.0 {
                return None;
            }
        } else if step < 0.0 {
            low = low.max(room / step);
        } else {
            high = high.min(room / step);
        }
    }
    (low <= high).then(|| {
        // Held to the box: rounding can put an end far off it, and what lists the edge by
        // the squares it covers counts on it staying inside.
        let at = |t: f64| Xy {
            x: (a.x + t * dx).max(west).min(east),
            y: (a.y + t * dy).max(south).min(north),
        };
        (at(low), at(high))
    })
}
