//! What the features of a store say of a place or an area (SPEC-0191). No file is read here.

#[cfg(test)]
mod tests;

use engine_api::{
    Angle, Area, ChartAttribute, ChartFeature, ChartFeatures, ChartPiece, ChartShape, ChartedDepth,
    DepthAnswer, DepthSource, Distance, Marks,
};
use geodesy::Position;

use crate::model::{Attribute, Class, Code, Header, Value};
use crate::pieces::{Piece, Point, Shape, covers};
use crate::record::Record;

/// A feature as the store gives it.
#[derive(Debug, Clone, Copy)]
pub struct Stored<'a> {
    /// The name of its cell.
    pub cell: &'a str,
    /// Where it is among the features of its cell, from 0.
    pub place: usize,
    /// What it is.
    pub class: Class,
    /// All but its geometry.
    pub record: &'a Record,
    /// Its pieces.
    pub pieces: &'a [Piece],
}

/// The classes whose features a depth query reads.
pub const DEPTH_CLASSES: [Class; 12] = [
    Class::DepthArea,
    Class::DredgedArea,
    Class::DepthContour,
    Class::Soundings,
    Class::UnderwaterRock,
    Class::Wreck,
    Class::Obstruction,
    Class::Land,
    Class::UnsurveyedArea,
    Class::Coverage,
    Class::DataQuality,
    Class::SoundingDatumArea,
];

/// The classes an area answer reads besides the ones asked for, to say what meets the area.
pub const AREA_CLASSES: [Class; 3] = [Class::Coverage, Class::UnsurveyedArea, Class::DataQuality];

/// Units of a stored position in a degree.
const UNITS: f64 = 1e7;

/// The radius of WGS84 and the square of its eccentricity.
const RADIUS: f64 = 6_378_137.0;
const ECCENTRICITY_SQUARED: f64 = 0.006_694_379_990_14;

/// An area that holds everything within `within` metres of the position, a little more where that
/// is not exact.
#[must_use]
pub fn search_box(position: Position, within: f64) -> Area {
    // A unit or two of the store, so that a distance of nothing still finds what is there.
    let margin = 2.0 / UNITS;
    // A degree is nowhere shorter than these.
    let high = within / 110_000.0 + margin;
    let latitude = position.latitude_degrees();
    let south = (latitude - high).max(-90.0);
    let north = (latitude + high).min(90.0);
    let cos = south.abs().max(north.abs()).to_radians().cos();
    let wide = within / (111_000.0 * cos) + margin;
    let longitude = position.longitude_degrees();
    let wrap = |degrees: f64| degrees - 360.0 * (degrees / 360.0).round();
    let (west, east) = if wide.is_finite() && wide < 180.0 && cos > 1e-6 {
        (wrap(longitude - wide), wrap(longitude + wide))
    } else {
        (-180.0, 180.0)
    };
    Area {
        south,
        north,
        west,
        east,
    }
}

/// Metres east and north of a place, near it.
struct Plane {
    longitude: f64,
    latitude: f64,
    east: f64,
    north: f64,
}

/// The same angle from -180 to 180 degrees.
fn turned(degrees: f64) -> f64 {
    degrees - 360.0 * (degrees / 360.0).round()
}

impl Plane {
    fn at(position: Position) -> Self {
        let (sin, cos) = position.latitude_radians().sin_cos();
        let under = 1.0 - ECCENTRICITY_SQUARED * sin * sin;
        let degree = std::f64::consts::PI / 180.0;
        Self {
            longitude: position.longitude_degrees(),
            latitude: position.latitude_degrees(),
            east: RADIUS / under.sqrt() * cos * degree,
            north: RADIUS * (1.0 - ECCENTRICITY_SQUARED) / (under * under.sqrt()) * degree,
        }
    }

    fn point(&self, at: Point) -> f64 {
        let (longitude, latitude) = at.degrees();
        (turned(longitude - self.longitude) * self.east)
            .hypot((latitude - self.latitude) * self.north)
    }

    /// The distance to the edge from `a` to `b`, which takes the shorter way round.
    fn edge(&self, a: Point, b: Point) -> f64 {
        let (a_longitude, a_latitude) = a.degrees();
        let (b_longitude, b_latitude) = b.degrees();
        let ax = turned(a_longitude - self.longitude);
        let bx = ax + turned(b_longitude - a_longitude);
        let (ax, ay) = (ax * self.east, (a_latitude - self.latitude) * self.north);
        let (bx, by) = (bx * self.east, (b_latitude - self.latitude) * self.north);
        let (dx, dy) = (bx - ax, by - ay);
        let length = dx * dx + dy * dy;
        let along = if length > 0.0 {
            (-(ax * dx + ay * dy) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (ax + along * dx).hypot(ay + along * dy)
    }

    /// The place itself as the store writes it, both ways at 180°.
    fn units(&self) -> impl Iterator<Item = Point> {
        let point = |longitude: f64| Point {
            longitude: (longitude * UNITS).round() as i32,
            latitude: (self.latitude * UNITS).round() as i32,
        };
        let other = (self.longitude.abs() >= 180.0).then(|| point(-self.longitude));
        std::iter::once(point(self.longitude)).chain(other)
    }

    fn holds(&self, rings: &[Vec<Point>]) -> bool {
        self.units().any(|at| covers(rings, at))
    }

    /// The distance to a shape; soundings are taken one by one, not here.
    fn shape(&self, shape: &Shape) -> f64 {
        let nearest =
            |distances: &mut dyn Iterator<Item = f64>| distances.fold(f64::INFINITY, f64::min);
        match shape {
            Shape::Point(at) => self.point(*at),
            Shape::Soundings(soundings) => {
                nearest(&mut soundings.iter().map(|(at, _)| self.point(*at)))
            }
            Shape::Line(line) if line.len() == 1 => self.point(line[0]),
            Shape::Line(line) => nearest(&mut line.windows(2).map(|w| self.edge(w[0], w[1]))),
            Shape::Area(rings) if self.holds(rings) => 0.0,
            Shape::Area(rings) => nearest(&mut rings.iter().flat_map(|ring| {
                ring.iter()
                    .zip(ring.iter().cycle().skip(1))
                    .map(|(&a, &b)| self.edge(a, b))
            })),
        }
    }
}

fn given<T: Copy>(value: &Value<T>) -> Option<T> {
    match value {
        Value::Given(given) => Some(*given),
        Value::Absent | Value::Unknown => None,
    }
}

/// How far a feature is, and the depth it gives there, if it is within reach.
fn counted(plane: &Plane, feature: &Stored<'_>, within: f64) -> Option<(f64, Option<f64>)> {
    let values = &feature.record.values;
    let depth = match feature.class {
        Class::DepthArea | Class::DredgedArea => given(&values.depth_from),
        Class::DepthContour => given(&values.contour_depth),
        Class::UnderwaterRock | Class::Wreck | Class::Obstruction => given(&values.sounding_depth),
        Class::Land | Class::UnsurveyedArea => None,
        Class::Soundings => {
            return feature
                .pieces
                .iter()
                .filter_map(|piece| match &piece.shape {
                    Shape::Soundings(soundings) => Some(soundings),
                    _ => None,
                })
                .flatten()
                .map(|&(at, depth)| (plane.point(at), depth))
                .filter(|&(distance, _)| distance <= within)
                .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)))
                .map(|(distance, depth)| (distance, Some(depth)));
        }
        _ => return None,
    };
    let distance = feature
        .pieces
        .iter()
        .map(|piece| plane.shape(&piece.shape))
        .fold(f64::INFINITY, f64::min);
    (distance <= within).then_some((distance, depth))
}

/// Whether the position is in an area of the feature.
fn holds(plane: &Plane, feature: &Stored<'_>) -> bool {
    feature.pieces.iter().any(|piece| match &piece.shape {
        Shape::Area(rings) => plane.holds(rings),
        _ => false,
    })
}

/// The accuracy stated for the positions of a feature, the worst of them.
fn accuracy(record: &Record) -> Option<f64> {
    record
        .qualities
        .iter()
        .filter_map(|quality| given(&quality.accuracy))
        .chain(given(&record.values.position_accuracy))
        .reduce(f64::max)
}

/// What the features say of the depth within `within` of the position. `features` are those of
/// [`DEPTH_CLASSES`] in [`search_box`], and `cells` the headers of their cells.
#[must_use]
pub fn depth(
    position: Position,
    within: Distance,
    features: &[Stored<'_>],
    cells: &[Header],
) -> DepthAnswer {
    let plane = Plane::at(position);
    let covering: Vec<&str> = cells
        .iter()
        .map(|cell| cell.name.as_str())
        .filter(|cell| {
            features.iter().any(|f| {
                f.cell == *cell
                    && f.class == Class::Coverage
                    && f.record.values.coverage_category == Value::Given(1)
                    && holds(&plane, f)
            })
        })
        .collect();

    let datum = |cell: &str| {
        features
            .iter()
            .find(|f| f.cell == cell && f.class == Class::SoundingDatumArea && holds(&plane, f))
            .map(|f| f.record.values.vertical_datum.clone())
            .or_else(|| {
                let header = cells.iter().find(|header| header.name == cell);
                header.map(|header| header.sounding_datum.clone())
            })
            .unwrap_or_default()
    };

    let mut sources = Vec::new();
    // Whether an area that says what is at the position holds it.
    let mut held = false;
    for feature in features {
        let Some((distance, depth)) = counted(&plane, feature, within.metres()) else {
            continue;
        };
        held |= matches!(
            feature.class,
            Class::DepthArea | Class::DredgedArea | Class::Land | Class::UnsurveyedArea
        ) && holds(&plane, feature);
        sources.push(DepthSource {
            cell: feature.cell.to_owned(),
            place: feature.place,
            class: feature.class,
            depth,
            distance: Distance::from_metres(distance),
            accuracy: accuracy(feature.record),
            datum: datum(feature.cell),
        });
    }

    let mut zones = Vec::new();
    let mut low_quality = false;
    for cell in &covering {
        let stated: Vec<Value<u8>> = features
            .iter()
            .filter(|f| f.cell == *cell && f.class == Class::DataQuality && holds(&plane, f))
            .map(|f| f.record.values.zone_of_confidence.clone())
            .collect();
        // The worst of them; one that says nothing is the worst there is.
        let zone = stated
            .iter()
            .find(|zone| given(zone).is_none())
            .or_else(|| stated.iter().max_by_key(|zone| given(zone)))
            .cloned()
            .unwrap_or_default();
        low_quality |= !matches!(zone, Value::Given(1..=3));
        zones.push(((*cell).to_owned(), zone));
    }

    let any = |class| sources.iter().any(|source| source.class == class);
    let shallowest = sources
        .iter()
        .filter_map(|source| source.depth)
        .reduce(f64::min);
    let unknown = sources.iter().any(|source| source.depth.is_none());
    let depth = if any(Class::Land) {
        ChartedDepth::Land
    } else if any(Class::UnsurveyedArea) {
        ChartedDepth::Unsurveyed
    } else if covering.is_empty() {
        ChartedDepth::NoCoverage
    } else {
        match shallowest {
            Some(depth) if held && !unknown => ChartedDepth::Charted(depth),
            _ => ChartedDepth::Unknown { shallowest },
        }
    };

    let used = cells
        .iter()
        .filter(|cell| {
            covering.contains(&cell.name.as_str()) || sources.iter().any(|s| s.cell == cell.name)
        })
        .cloned()
        .collect();
    DepthAnswer {
        depth,
        sources,
        cells: used,
        zones,
        low_quality,
    }
}

/// Whether the shape, an area, meets the box of units from `west` to `east` and `south` to `north`.
fn meets_box(rings: &[Vec<Point>], [west, east, south, north]: [i32; 4]) -> bool {
    let corners = [(west, south), (east, south), (east, north), (west, north)];
    let inside = corners.iter().any(|&(longitude, latitude)| {
        covers(
            rings,
            Point {
                longitude,
                latitude,
            },
        )
    });
    inside
        || rings.iter().any(|ring| {
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .any(|(&a, &b)| crosses(a, b, [west, east, south, north]))
        })
}

/// Whether the edge has a part in the box.
fn crosses(a: Point, b: Point, [west, east, south, north]: [i32; 4]) -> bool {
    // The part of the edge between `from` and `to` of its length that is in the box.
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for (start, end, low, high) in [
        (a.longitude, b.longitude, west, east),
        (a.latitude, b.latitude, south, north),
    ] {
        let start = f64::from(start);
        let step = f64::from(end) - start;
        let (low, high) = (f64::from(low), f64::from(high));
        if step == 0.0 {
            if start < low || start > high {
                return false;
            }
        } else {
            let (one, other) = ((low - start) / step, (high - start) / step);
            from = from.max(one.min(other));
            to = to.min(one.max(other));
        }
    }
    from <= to
}

/// Whether an area of the feature meets the area asked for.
fn meets(feature: &Stored<'_>, area: &Area) -> bool {
    let unit = |degrees: f64| (degrees * UNITS).round() as i32;
    let (south, north) = (unit(area.south), unit(area.north));
    let (west, east) = (unit(area.west), unit(area.east));
    let half = unit(180.0);
    let mut spans = if west <= east {
        vec![[west, east, south, north]]
    } else {
        vec![[west, half, south, north], [-half, east, south, north]]
    };
    // The meridian of 180° is one place, written two ways.
    if west == -half {
        spans.push([half, half, south, north]);
    }
    if east == half {
        spans.push([-half, -half, south, north]);
    }
    feature.pieces.iter().any(|piece| match &piece.shape {
        Shape::Area(rings) => spans.iter().any(|&span| meets_box(rings, span)),
        _ => false,
    })
}

/// The answer for an area. `features` are those of the classes asked for and of [`AREA_CLASSES`]
/// with a piece whose box meets the area, and `cells` the headers of their cells.
#[must_use]
pub fn area_answer(
    area: &Area,
    features: &[Stored<'_>],
    cells: &[Header],
    classes: Option<&[Class]>,
) -> ChartFeatures {
    let mut answer = ChartFeatures::default();
    let mut covering = Vec::new();
    // The cells that state a zone of confidence somewhere in the area.
    let mut stating = Vec::new();
    for feature in features {
        let values = &feature.record.values;
        match feature.class {
            Class::Coverage
                if values.coverage_category == Value::Given(1) && meets(feature, area) =>
            {
                covering.push(feature.cell);
            }
            Class::UnsurveyedArea => answer.unsurveyed |= meets(feature, area),
            Class::DataQuality if meets(feature, area) => {
                stating.push(feature.cell);
                answer.low_quality |= !matches!(values.zone_of_confidence, Value::Given(1..=3));
            }
            _ => {}
        }
        if classes.is_none_or(|wanted| wanted.contains(&feature.class)) {
            answer.features.push(chart_feature(feature));
        }
    }
    answer.charted = !covering.is_empty();
    answer.low_quality |= covering.iter().any(|cell| !stating.contains(cell));
    answer.cells = cells
        .iter()
        .filter(|cell| {
            covering.contains(&cell.name.as_str())
                || answer.features.iter().any(|f| f.cell == cell.name)
        })
        .cloned()
        .collect();
    answer
}

fn code(code: &Code) -> String {
    match code {
        Code::Number(number) => number.to_string(),
        Code::Name(name) => name.to_string(),
    }
}

fn position(at: Point) -> Option<Position> {
    let (longitude, latitude) = at.degrees();
    Position::from_degrees(latitude, longitude).ok()
}

fn positions(points: &[Point]) -> Vec<Position> {
    points.iter().copied().filter_map(position).collect()
}

fn chart_piece(piece: &Piece) -> Option<ChartPiece> {
    let shape = match &piece.shape {
        Shape::Point(at) => ChartShape::Point(position(*at)?),
        Shape::Soundings(soundings) => ChartShape::Soundings(
            soundings
                .iter()
                .filter_map(|&(at, depth)| Some((position(at)?, depth)))
                .collect(),
        ),
        Shape::Line(line) => ChartShape::Line(positions(line)),
        Shape::Area(rings) => ChartShape::Area(rings.iter().map(|r| positions(r)).collect()),
    };
    Some(ChartPiece {
        shape,
        quality: piece.quality.position.clone(),
        accuracy: piece.quality.accuracy.clone(),
    })
}

fn chart_feature(feature: &Stored<'_>) -> ChartFeature {
    let record = feature.record;
    ChartFeature {
        cell: feature.cell.to_owned(),
        place: feature.place,
        class: feature.class,
        source: code(&record.source),
        pieces: feature.pieces.iter().filter_map(chart_piece).collect(),
        values: record.values.clone(),
        attributes: record
            .attributes
            .iter()
            .map(|a| ChartAttribute {
                code: code(&a.code),
                text: a.text.clone(),
                national: a.national,
            })
            .collect(),
        marks: marks(&record.attributes),
    }
}

/// Metres in a nautical mile.
const NAUTICAL_MILE: f64 = 1_852.0;

/// The value of an attribute number: absent, or unknown when what is written is not one.
fn read<T>(attributes: &[Attribute], number: u16, of: impl FnOnce(&str) -> Option<T>) -> Value<T> {
    let mut all = attributes.iter().filter(|a| a.code == Code::Number(number));
    // The one that is not in the national language, when there are both.
    let first = all.clone().find(|a| !a.national).or_else(|| all.next());
    match first {
        None => Value::Absent,
        Some(a) if a.text.is_empty() => Value::Unknown,
        Some(a) => of(&a.text).map_or(Value::Unknown, Value::Given),
    }
}

fn text(written: &str) -> Option<String> {
    Some(written.to_owned())
}

fn one_code(written: &str) -> Option<u8> {
    written.parse().ok().filter(|&code| code > 0)
}

fn code_list(written: &str) -> Option<Vec<u8>> {
    written.split(',').map(one_code).collect()
}

fn number(written: &str) -> Option<f64> {
    written.parse().ok().filter(|n: &f64| n.is_finite())
}

fn not_negative(written: &str) -> Option<f64> {
    number(written).filter(|&n| n >= 0.0)
}

fn angle(written: &str) -> Option<Angle> {
    number(written)
        .filter(|degrees| (0.0..=360.0).contains(degrees))
        .map(Angle::from_degrees)
}

/// What a mark or light shows, from its attributes as written (the numbers of S-57 Appendix A).
#[must_use]
pub fn marks(attributes: &[Attribute]) -> Marks {
    Marks {
        name: read(attributes, 116, text),
        colours: read(attributes, 75, code_list),
        colour_pattern: read(attributes, 76, code_list),
        buoy_shape: read(attributes, 4, one_code),
        beacon_shape: read(attributes, 2, one_code),
        lateral: read(attributes, 36, one_code),
        cardinal: read(attributes, 13, one_code),
        light_category: read(attributes, 37, code_list),
        characteristic: read(attributes, 107, one_code),
        group: read(attributes, 141, text),
        period: read(attributes, 142, not_negative),
        visibility: read(attributes, 108, code_list),
        height: read(attributes, 95, number),
        range: read(attributes, 178, |w| {
            not_negative(w).map(|miles| Distance::from_metres(miles * NAUTICAL_MILE))
        }),
        sector_from: read(attributes, 136, angle),
        sector_to: read(attributes, 137, angle),
        orientation: read(attributes, 117, angle),
    }
}
