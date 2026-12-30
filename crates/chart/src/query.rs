//! What the features of a store say of a place or an area (SPEC-0191). No file is read here.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use engine_api::{
    Angle, Area, ChartAttribute, ChartFeature, ChartFeatures, ChartPiece, ChartShape, ChartedDepth,
    DepthAnswer, DepthSource, Distance, LightSector, Marks,
};
use geodesy::Position;

use crate::cover::{Rings, holds_all};
use crate::model::{Attribute, Class, Code, Header, Value};
use crate::pieces::{Piece, Point, Shape, covers};
use crate::plane::{Plane, Xy, point_to_edge};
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

/// The classes that are structures in the water, which a boat keeps off.
pub const STRUCTURES: [Class; 16] = [
    Class::ShorelineConstruction,
    Class::Pontoon,
    Class::FloatingDock,
    Class::Hulk,
    Class::Pylon,
    Class::Dam,
    Class::Dyke,
    Class::Causeway,
    Class::Gate,
    Class::MooringFacility,
    Class::OffshorePlatform,
    Class::FishingFacility,
    Class::Pile,
    Class::MarineFarm,
    Class::OilBarrier,
    Class::LogPond,
];

/// The classes of floating and fixed marks, a light among them.
pub const MARKS: [Class; 13] = [
    Class::Light,
    Class::LightFloat,
    Class::LightVessel,
    Class::LateralBuoy,
    Class::CardinalBuoy,
    Class::IsolatedDangerBuoy,
    Class::SafeWaterBuoy,
    Class::SpecialBuoy,
    Class::LateralBeacon,
    Class::CardinalBeacon,
    Class::IsolatedDangerBeacon,
    Class::SafeWaterBeacon,
    Class::SpecialBeacon,
];

/// Units of a stored position in a degree.
const UNITS: f64 = 1e7;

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

/// The distance from the position, the origin of the plane, to a shape; soundings are taken one by
/// one, not here.
fn distance_to(plane: &Plane, shape: &Shape) -> f64 {
    let origin = Xy { x: 0.0, y: 0.0 };
    let point = |at: Point| {
        let at = plane.xy(at);
        at.x.hypot(at.y)
    };
    let edge = |a: Point, b: Point| {
        let (a, b) = plane.edge(a, b);
        point_to_edge(origin, a, b)
    };
    let nearest =
        |distances: &mut dyn Iterator<Item = f64>| distances.fold(f64::INFINITY, f64::min);
    match shape {
        Shape::Point(at) => point(*at),
        Shape::Soundings(soundings) => nearest(&mut soundings.iter().map(|(at, _)| point(*at))),
        Shape::Line(line) if line.len() == 1 => point(line[0]),
        Shape::Line(line) => nearest(&mut line.windows(2).map(|w| edge(w[0], w[1]))),
        Shape::Area(rings) if plane.holds(rings, origin) => 0.0,
        Shape::Area(rings) => nearest(&mut rings.iter().flat_map(|ring| {
            ring.iter()
                .zip(ring.iter().cycle().skip(1))
                .map(|(&a, &b)| edge(a, b))
        })),
    }
}

/// The lowest usage that decides the depth and the land within `within` of the leg from `from` to
/// `to`: the highest whose cells, with those above it, cover all of that. 0 when none does.
#[must_use]
pub fn deciding_usage(
    plane: &Plane,
    features: &[Stored<'_>],
    cells: &[Header],
    from: Xy,
    to: Xy,
    within: f64,
) -> u8 {
    let mut usages: Vec<u8> = cells.iter().filter_map(|cell| given(&cell.usage)).collect();
    usages.sort_unstable_by(|a, b| b.cmp(a));
    usages.dedup();
    usages
        .into_iter()
        .find(|&usage| {
            let areas: Vec<Rings<'_>> = features
                .iter()
                .filter(|f| {
                    f.class == Class::Coverage
                        && f.record.values.coverage_category == Value::Given(1)
                        && usage_of(cells, f.cell).is_some_and(|of| of >= usage)
                })
                .flat_map(|f| f.pieces)
                .filter_map(|piece| match &piece.shape {
                    Shape::Area(rings) => Some(rings.as_slice()),
                    _ => None,
                })
                .collect();
            holds_all(plane, &areas, from, to, within)
        })
        .unwrap_or(0)
}

/// The usage of the cell of the name, when it states one.
#[must_use]
pub fn usage_of(cells: &[Header], name: &str) -> Option<u8> {
    cells
        .iter()
        .find(|cell| cell.name == name)
        .and_then(|cell| given(&cell.usage))
}

fn given<T: Copy>(value: &Value<T>) -> Option<T> {
    match value {
        Value::Given(given) => Some(*given),
        Value::Absent | Value::Unknown => None,
    }
}

fn plane_distance(plane: &Plane, at: Point) -> f64 {
    let at = plane.xy(at);
    at.x.hypot(at.y)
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
                .map(|&(at, depth)| (plane_distance(plane, at), depth))
                .filter(|&(distance, _)| distance <= within)
                .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)))
                .map(|(distance, depth)| (distance, Some(depth)));
        }
        _ => return None,
    };
    let distance = feature
        .pieces
        .iter()
        .map(|piece| distance_to(plane, &piece.shape))
        .fold(f64::INFINITY, f64::min);
    (distance <= within).then_some((distance, depth))
}

/// Whether the position is in an area of the feature.
fn holds(plane: &Plane, feature: &Stored<'_>) -> bool {
    feature.pieces.iter().any(|piece| match &piece.shape {
        Shape::Area(rings) => plane.holds(rings, Xy { x: 0.0, y: 0.0 }),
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

    let origin = Xy { x: 0.0, y: 0.0 };
    let level = deciding_usage(&plane, features, cells, origin, origin, within.metres());
    // Whether the cell gives the depth and the land: a cell that states no usage always does.
    let decides = |cell: &str| usage_of(cells, cell).is_none_or(|usage| usage >= level);

    let mut sources = Vec::new();
    // Whether an area that says what is at the position holds it.
    let mut held = false;
    for feature in features {
        let danger = matches!(
            feature.class,
            Class::UnderwaterRock | Class::Wreck | Class::Obstruction
        );
        if !danger && !decides(feature.cell) {
            continue;
        }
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
        low_quality |= decides(cell) && !matches!(zone, Value::Given(1..=3));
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
        name: record.name.to_string(),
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
        marks: marks(record.told()),
    }
}

/// Metres in a nautical mile.
const NAUTICAL_MILE: f64 = 1_852.0;

/// The value of the attribute with the S-57 number or at the first of the S-101 paths that the
/// feature has: absent, or unknown
/// when what is written is not one.
fn read<T>(
    attributes: &[Attribute],
    number: u16,
    paths: &[&str],
    of: impl FnOnce(&str) -> Option<T>,
) -> Value<T> {
    let numbered = |a: &&Attribute| a.code == Code::Number(number);
    let first = std::iter::once(None)
        .chain(paths.iter().map(|&path| Some(path)))
        .find_map(|path| {
            let mut all = attributes.iter().filter(|a| match path {
                None => numbered(a),
                Some(path) => name(a) == Some(path),
            });
            // The one that is not in the national language, when there are both.
            all.clone().find(|a| !a.national).or_else(|| all.next())
        });
    match first {
        None => Value::Absent,
        Some(a) if a.text.is_empty() => Value::Unknown,
        Some(a) => of(&a.text).map_or(Value::Unknown, Value::Given),
    }
}

/// The path of the attribute under its S-101 name.
fn name(attribute: &Attribute) -> Option<&str> {
    match &attribute.code {
        Code::Name(name) => Some(name),
        Code::Number(_) => None,
    }
}

/// Whether the attribute is one of a list: the path, or the path with the index of a repeat.
fn listed(attribute: &Attribute, path: &str) -> bool {
    name(attribute)
        .and_then(|name| name.strip_prefix(path))
        .is_some_and(|rest| rest.is_empty() || (rest.starts_with('[') && !rest.contains('.')))
}

/// A list of codes, which S-101 writes once for each, from the first of the paths that has any.
fn list(attributes: &[Attribute], number: u16, paths: &[&str]) -> Value<Vec<u8>> {
    for path in std::iter::once(None).chain(paths.iter().map(|&path| Some(path))) {
        let mut all = attributes
            .iter()
            .filter(|a| match path {
                None => a.code == Code::Number(number),
                Some(path) => listed(a, path),
            })
            .peekable();
        if all.peek().is_some() {
            return all
                .map(|a| code_list(&a.text))
                .collect::<Option<Vec<_>>>()
                .map_or(Value::Unknown, |codes| Value::Given(codes.concat()));
        }
    }
    Value::Absent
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

/// The index of a part written as `part` or `part[index]`, and what follows it.
fn indexed<'a>(path: &'a str, part: &str) -> Option<(u32, &'a str)> {
    let rest = path.strip_prefix(part)?;
    if let Some(rest) = rest.strip_prefix('.') {
        return Some((1, rest));
    }
    let (index, rest) = rest.strip_prefix('[')?.split_once("].")?;
    Some((index.parse().ok()?, rest))
}

/// The sectors: of an S-101 light, each `lightSector` of each `sectorCharacteristics`; of an S-57
/// light, the one that its numbers write a bearing of.
fn sectors(attributes: &[Attribute]) -> Vec<LightSector> {
    if attributes
        .iter()
        .any(|a| matches!(a.code, Code::Number(136 | 137)))
    {
        return vec![sector(attributes, attributes)];
    }
    // What each group of characteristics and each of its sectors writes, under the rest of the
    // path.
    let mut groups: BTreeMap<u32, Vec<Attribute>> = BTreeMap::new();
    let mut parts: BTreeMap<(u32, u32), Vec<Attribute>> = BTreeMap::new();
    for attribute in attributes {
        let Some((group, rest)) =
            name(attribute).and_then(|path| indexed(path, "sectorCharacteristics"))
        else {
            continue;
        };
        let under = |path: &str| Attribute {
            code: Code::Name(path.into()),
            text: attribute.text.clone(),
            national: attribute.national,
        };
        match indexed(rest, "lightSector") {
            Some((part, rest)) => parts.entry((group, part)).or_default().push(under(rest)),
            None => groups.entry(group).or_default().push(under(rest)),
        }
    }
    parts
        .iter()
        .map(|(&(group, _), part)| sector(part, groups.get(&group).map_or(&[], Vec::as_slice)))
        .collect()
}

/// A sector of what it writes itself and what its group of characteristics writes.
fn sector(own: &[Attribute], group: &[Attribute]) -> LightSector {
    LightSector {
        from: read(
            own,
            136,
            &["sectorLimit.sectorLimitOne.sectorBearing"],
            angle,
        ),
        to: read(
            own,
            137,
            &["sectorLimit.sectorLimitTwo.sectorBearing"],
            angle,
        ),
        colours: list(own, 75, &["colour"]),
        visibility: list(own, 108, &["lightVisibility"]),
        range: read(own, 178, &["valueOfNominalRange"], miles),
        orientation: read(
            own,
            117,
            &["directionalCharacter.orientation.orientationValue"],
            angle,
        ),
        characteristic: read(group, 107, &["lightCharacteristic"], one_code),
        group: read(group, 141, &["signalGroup"], text),
        period: read(group, 142, &["signalPeriod"], not_negative),
    }
}

/// The category of water turbulence that the attributes state, as a `CATWAT` code.
#[must_use]
pub fn turbulence_category(attributes: &[Attribute]) -> Option<u8> {
    match read(attributes, 69, &["categoryOfWaterTurbulence"], one_code) {
        Value::Given(code) => Some(code),
        Value::Absent | Value::Unknown => None,
    }
}

/// A distance written in nautical miles.
fn miles(written: &str) -> Option<Distance> {
    not_negative(written).map(|miles| Distance::from_metres(miles * NAUTICAL_MILE))
}

fn angle(written: &str) -> Option<Angle> {
    number(written)
        .filter(|degrees| (0.0..=360.0).contains(degrees))
        .map(Angle::from_degrees)
}

/// What a mark or light shows, from the attributes of [`Record::told`]: S-57 numbers or S-101
/// names. Of a light with sectors, all but [`Marks::sectors`] tell of the first.
#[must_use]
pub fn marks(attributes: &[Attribute]) -> Marks {
    let one = |number, paths: &[&str]| read(attributes, number, paths, one_code);
    Marks {
        name: read(attributes, 116, &["featureName.name"], text),
        colours: list(
            attributes,
            75,
            &["colour", "sectorCharacteristics.lightSector.colour"],
        ),
        colour_pattern: list(attributes, 76, &["colourPattern"]),
        buoy_shape: one(4, &["buoyShape"]),
        beacon_shape: one(2, &["beaconShape"]),
        lateral: one(36, &["categoryOfLateralMark"]),
        cardinal: one(13, &["categoryOfCardinalMark"]),
        light_category: list(attributes, 37, &["categoryOfLight"]),
        characteristic: one(
            107,
            &[
                "rhythmOfLight.lightCharacteristic",
                "sectorCharacteristics.lightCharacteristic",
            ],
        ),
        group: read(
            attributes,
            141,
            &[
                "rhythmOfLight.signalGroup",
                "sectorCharacteristics.signalGroup",
                "signalGroup",
            ],
            text,
        ),
        period: read(
            attributes,
            142,
            &[
                "rhythmOfLight.signalPeriod",
                "sectorCharacteristics.signalPeriod",
                "signalPeriod",
            ],
            not_negative,
        ),
        visibility: list(
            attributes,
            108,
            &[
                "lightVisibility",
                "sectorCharacteristics.lightSector.lightVisibility",
            ],
        ),
        height: read(attributes, 95, &["height"], number),
        range: read(
            attributes,
            178,
            &[
                "valueOfNominalRange",
                "sectorCharacteristics.lightSector.valueOfNominalRange",
            ],
            miles,
        ),
        sectors: sectors(attributes),
        orientation: read(
            attributes,
            117,
            &[
                "orientation.orientationValue",
                "orientationValue",
                "sectorCharacteristics.lightSector.directionalCharacter.orientation.orientationValue",
            ],
            angle,
        ),
    }
}
