//! The check of a line of points against the chart (SPEC-0193). Pure: the features near a part of
//! the line come from a [`Source`], so that any route, however it was made, is checked the same.

#[cfg(test)]
mod tests;

mod spans;

pub(crate) use spans::{open_beside_spans, spans_of};

use std::collections::HashMap;
use std::mem::discriminant;

use chart::cover::{Rings, holds_all};
use chart::model::{Class, Code, Header, Value, Values};
use chart::pieces::{Point, Shape};
use chart::plane::{Plane, Xy, along, between, crossing, point_to_edge};
use chart::query::turbulence_category;
use chart::query::{MARKS, STRUCTURES, Stored, deciding_usage, marks, search_box, usage_of};
use engine_api::{
    Area, ChartCell, ChartQueryError, ChartValue, CheckLimits, CheckPoint, Finding, FindingKind,
    LegMethod, LegWater, MAX_CHECK_METRES, MAX_CHECK_POINTS, MAX_FINDINGS, RouteCheck,
};
use geodesy::{Distance, Position, geodesic, rhumb_line};
use navcore::settings::{MAX_AIR_DRAFT, MAX_BEAM, MAX_DRAFT};

use crate::buoyage::sides;
use crate::fairway::{fairways, port_side};
use crate::keep_off::{keep_off, within};
use crate::settings::{
    CABLE_MARGIN, DANGERS, LAND, LANE_ANGLE, LIT_MARKS, OVERHEAD, STRUCTURES as STRUCTURE_MARGIN,
    UNDER_KEEL, UNLIT_MARKS, ZONE_MARGIN,
};
use crate::turbulence;
use crate::water::{self, Tides, Water};

/// A state of the features of a [`Source`]; only whether two are equal means anything.
pub type Revision = (i64, i64);

/// Where the features of the chart come from.
pub trait Source {
    /// What says whether the features are those of an earlier call: it is another once any of
    /// them has changed.
    ///
    /// # Errors
    ///
    /// The store cannot be read.
    fn revision(&self) -> Result<Revision, ChartQueryError>;

    /// Calls `then` with every feature that has a piece whose box meets the area, and the headers
    /// of their cells.
    ///
    /// # Errors
    ///
    /// The store cannot be read.
    fn near(
        &self,
        area: &Area,
        then: &mut dyn FnMut(&[Stored<'_>], &[Header]),
    ) -> Result<(), ChartQueryError>;
}

/// How much farther than the distance to keep a scheme is still noted, as a part of it.
const NOTED_BEYOND: f64 = 0.1;

/// The `VERDAT` code of mean high water.
const MEAN_HIGH_WATER: u8 = 16;
/// The `VERDAT` code of mean sea level.
const MEAN_SEA_LEVEL: u8 = 3;

/// The longest piece of a leg that is looked at in one box: 2 NM.
const PIECE: f64 = 3_704.0;

/// The shortest that a piece is split to where detailed coverage ends.
const SPLIT: f64 = 100.0;

/// The most times a piece is halved: 2 NM comes under [`SPLIT`] in six.
const HALVINGS: u8 = 6;

/// How near a hazard must be for a chart of too little detail to matter.
const NEAR_HAZARDS: f64 = 500.0;

/// The lowest usage that shows all of the hazards: approach.
const DETAILED: u8 = 4;

/// The widest margin of position that data quality adds.
const WIDEST: f64 = ZONE_MARGIN.limits.max;

#[cfg(test)]
thread_local! {
    /// The margins of position worked out on this thread.
    static ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The largest clearance that a limit may ask for.
const LARGEST_CLEARANCE: f64 = LAND.limits.max;

/// How far apart a light and its mark may be charted.
const SAME_PLACE: f64 = 1.0;

/// The zone of confidence of a cell that states none: unassessed.
const UNASSESSED: u8 = 6;

/// The attribute of restrictions (RESTRN).
const RESTRICTION: u16 = 131;

/// What the zone of confidence adds: metres of position, and of depth as a fixed part and a part
/// of the depth (S-57, CATZOC).
pub(crate) fn margins(zone: u8) -> (f64, f64, f64) {
    match zone {
        1 => (5.0, 0.5, 0.01),
        2 => (20.0, 1.0, 0.02),
        3 => (50.0, 1.0, 0.02),
        _ => (WIDEST, 2.0, 0.05),
    }
}

/// [`margins`] with the position margin of zones C, D and U that the limits state, which no better
/// zone exceeds. Limits that state
/// none ask no margin of any zone, of position or of depth, as the router's close quarters do.
pub(crate) fn zone_margins(zone: u8, limits: &CheckLimits) -> (f64, f64, f64) {
    if limits.zone_margin <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let (position, fixed, part) = margins(zone);
    // A better zone's margin shrinks with the stated one, once that is below it (#852).
    let position = if zone >= 4 {
        limits.zone_margin
    } else {
        position.min(limits.zone_margin)
    };
    (position, fixed, part)
}

fn given<T: Copy>(value: &Value<T>) -> Option<T> {
    match value {
        Value::Given(given) => Some(*given),
        Value::Absent | Value::Unknown => None,
    }
}

fn valid(limits: &CheckLimits) -> bool {
    let above = |value: f64, most: f64| value > 0.0 && value <= most;
    above(limits.draft, MAX_DRAFT)
        && above(limits.air_draft, MAX_AIR_DRAFT)
        && above(limits.beam, MAX_BEAM)
        && limits
            .cable_margin
            .is_none_or(|margin| CABLE_MARGIN.limits.holds(margin))
        && [
            (UNDER_KEEL, limits.under_keel),
            (OVERHEAD, limits.overhead),
            (LAND, limits.land),
            (DANGERS, limits.dangers),
            (LIT_MARKS, limits.lit_marks),
            (UNLIT_MARKS, limits.unlit_marks),
            (STRUCTURE_MARGIN, limits.structures),
            (ZONE_MARGIN, limits.zone_margin),
            (LANE_ANGLE, limits.lane_angle),
        ]
        .into_iter()
        .all(|(number, value)| number.limits.holds(value))
}

/// The length of a leg in metres and its course where it starts.
pub(crate) fn leg(from: Position, to: Position, method: LegMethod) -> (f64, geodesy::Angle) {
    match method {
        LegMethod::Rhumb => {
            let inverse = rhumb_line::inverse(from, to);
            (inverse.distance.metres(), inverse.course)
        }
        LegMethod::GreatCircle => {
            let inverse = geodesic::inverse(from, to);
            (inverse.distance.metres(), inverse.initial_azimuth)
        }
    }
}

/// The place `along` metres from the start of a leg.
pub(crate) fn on(
    from: Position,
    course: geodesy::Angle,
    method: LegMethod,
    along: f64,
) -> Option<Position> {
    let along = Distance::from_metres(along);
    match method {
        LegMethod::Rhumb => rhumb_line::direct(from, course, along).ok(),
        LegMethod::GreatCircle => geodesic::direct(from, course, along).ok().map(|d| d.end),
    }
}

/// The findings so far, one for each leg, kind and thing.
#[derive(Default)]
struct Found {
    findings: Vec<Finding>,
    known: HashMap<(usize, std::mem::Discriminant<FindingKind>, String, usize), usize>,
    cells: Vec<ChartCell>,
}

impl Found {
    /// Keeps the nearer of two findings of one thing, and one that data quality did not make.
    fn add(&mut self, finding: Finding) {
        let key = (
            finding.leg,
            discriminant(&finding.kind),
            finding.cell.clone().unwrap_or_default(),
            finding.place.unwrap_or(usize::MAX),
        );
        match self.known.get(&key) {
            None => {
                self.known.insert(key, self.findings.len());
                self.findings.push(finding);
            }
            Some(&at) => {
                if let Some(old) = self.findings.get_mut(at) {
                    let better = (finding.from_data_quality, finding.distance.metres())
                        < (old.from_data_quality, old.distance.metres());
                    if better {
                        *old = finding;
                    }
                }
            }
        }
    }

    fn cell(&mut self, cell: &ChartCell) {
        if !self.cells.iter().any(|known| known.name == cell.name) {
            self.cells.push(cell.clone());
        }
    }
}

/// A straight piece of a leg, on the plane at its start.
struct Piece {
    leg: usize,
    from: Position,
    to: Position,
    /// How far along the leg it starts, and how long it is.
    start: f64,
    length: f64,
    /// How many times it has been halved.
    halved: u8,
}

/// The nearest a shape comes to the segment from `a` to `b`: the distance, and the part of the
/// segment where it is.
pub(crate) fn nearest(plane: &Plane, shape: &Shape, a: Xy, b: Xy) -> (f64, f64) {
    let none = (f64::INFINITY, 0.0);
    let least = |one: (f64, f64), other: (f64, f64)| {
        // The first along the segment of those as near.
        if (other.0, other.1) < (one.0, one.1) {
            other
        } else {
            one
        }
    };
    let point = |at: Point| {
        let at = plane.xy(at);
        (point_to_edge(at, a, b), along(at, a, b))
    };
    let edge = |from: Point, to: Point| {
        let (from, to) = plane.edge(from, to);
        if let Some(t) = crossing(a, b, from, to) {
            return (0.0, t);
        }
        [
            (point_to_edge(a, from, to), 0.0),
            (point_to_edge(b, from, to), 1.0),
            (point_to_edge(from, a, b), along(from, a, b)),
            (point_to_edge(to, a, b), along(to, a, b)),
        ]
        .into_iter()
        .fold(none, least)
    };
    match shape {
        Shape::Point(at) => point(*at),
        Shape::Soundings(soundings) => soundings.iter().map(|&(at, _)| point(at)).fold(none, least),
        Shape::Line(line) if line.len() == 1 => line.first().map_or(none, |&at| point(at)),
        Shape::Line(line) => line
            .windows(2)
            .filter_map(|pair| match pair {
                &[from, to] => Some(edge(from, to)),
                _ => None,
            })
            .fold(none, least),
        Shape::Area(rings) => {
            if plane.holds(rings, a) {
                return (0.0, 0.0);
            }
            rings
                .iter()
                .flat_map(|ring| ring.iter().zip(ring.iter().cycle().skip(1)))
                .map(|(&from, &to)| edge(from, to))
                .fold(none, least)
        }
    }
}

fn areas<'a>(features: &[Stored<'a>], of: impl Fn(&Stored<'_>) -> bool) -> Vec<Rings<'a>> {
    features
        .iter()
        .filter(|f| of(f))
        .flat_map(|f| f.pieces)
        .filter_map(|piece| match &piece.shape {
            Shape::Area(rings) => Some(rings.as_slice()),
            _ => None,
        })
        .collect()
}

/// Whether the feature says where its chart has data.
fn is_coverage(feature: &Stored<'_>) -> bool {
    feature.class == Class::Coverage && feature.record.values.coverage_category == Value::Given(1)
}

/// The codes of a list, or none when one cannot be read.
fn codes(text: &str) -> Option<Vec<u8>> {
    text.split(',').map(|one| one.trim().parse().ok()).collect()
}

/// What is looked at around one piece.
struct Around<'a, 'b> {
    limits: &'a CheckLimits,
    plane: Plane,
    a: Xy,
    b: Xy,
    cells: &'a [Header],
    /// The areas that state the quality of data.
    quality: Vec<&'a Stored<'b>>,
    /// The usage that decides what is not a danger.
    level: u8,
    /// The predicted water here (SPEC-0283).
    water: Option<Water>,
    /// The cells with an area here that sounds from another datum than the heights'.
    sounded_otherwise: Vec<&'b str>,
    /// The cells with an area here that sounds from mean sea level.
    sounded_from_mean: Vec<&'b str>,
    /// The cells with an area here that measures height from something but mean high water.
    measured_otherwise: Vec<&'b str>,
    /// The zone of confidence of each cell near the piece.
    zones: HashMap<&'b str, u8>,
}

impl<'b> Around<'_, 'b> {
    /// Whether the cell gives more than its dangers.
    fn decides(&self, cell: &str) -> bool {
        usage_of(self.cells, cell).is_none_or(|usage| usage >= self.level)
    }

    /// The worst zone that the cell states beside the leg.
    fn zone(&self, cell: &str) -> u8 {
        self.zones.get(cell).copied().unwrap_or(UNASSESSED)
    }

    /// The worst zone that the thing's cell states beside the leg, or as near the leg as the thing
    /// is, which is `distance` away at the part `at`: unassessed where it states none in either.
    fn zone_of(&self, feature: &Stored<'_>, at: f64, distance: f64) -> u8 {
        let mut zone = self.zones.get(feature.cell).copied();
        if distance <= WIDEST + self.limits.beam / 2.0 + LARGEST_CLEARANCE {
            let here = between(self.a, self.b, at);
            for quality in &self.quality {
                if quality.cell == feature.cell
                    && quality.pieces.iter().any(|piece| {
                        nearest(&self.plane, &piece.shape, here, here).0 <= distance + 1.0
                    })
                {
                    let stated =
                        given(&quality.record.values.zone_of_confidence).unwrap_or(UNASSESSED);
                    zone = Some(zone.map_or(stated, |worst| worst.max(stated)));
                }
            }
        }
        zone.unwrap_or(UNASSESSED)
    }

    /// The nearest that the feature comes, over its pieces.
    fn distance(&self, feature: &Stored<'_>) -> (f64, f64) {
        feature
            .pieces
            .iter()
            .map(|piece| nearest(&self.plane, &piece.shape, self.a, self.b))
            .fold((f64::INFINITY, 0.0), |one, other| {
                if (other.0, other.1) < (one.0, one.1) {
                    other
                } else {
                    one
                }
            })
    }

    /// The margin of position for a thing `distance` from the leg at the part `at`: what it states,
    /// up to the widest margin, else what the worst zone of its cell that near does.
    fn position_margin(&self, feature: &Stored<'_>, at: f64, distance: f64) -> f64 {
        #[cfg(test)]
        ASKED.set(ASKED.get() + 1);
        let stated = feature
            .record
            .qualities
            .iter()
            .filter_map(|quality| given(&quality.accuracy))
            .chain(given(&feature.record.values.position_accuracy))
            .reduce(f64::max);
        // Limits that state no margin ask none, whatever the chart says of its accuracy.
        if self.limits.zone_margin <= 0.0 {
            return 0.0;
        }
        if let Some(stated) = stated {
            return stated.min(WIDEST);
        }
        let zone = self.zone_of(feature, at, distance);
        // ADR-0020: the zones worse than B have the margin that the limits say.
        match zone {
            1..=3 => margins(zone).0.min(self.limits.zone_margin),
            _ => self.limits.zone_margin,
        }
    }

    /// Whether the thing comes within `clear_by` of the leg and its margin of position. The margin
    /// is worked out only where it decides: none is wider than [`WIDEST`].
    fn within(&self, feature: &Stored<'_>, at: f64, distance: f64, clear_by: f64) -> bool {
        distance <= clear_by
            || (distance <= clear_by + WIDEST
                && distance <= clear_by + self.position_margin(feature, at, distance))
    }

    /// The level of the water to count for the depth of the cell: a fall always, a rise only
    /// where the cell sounds from the datum of the heights (SPEC-0283). Where it sounds from mean
    /// sea level, the fall is the one below that.
    fn water_level(&self, cell: &str) -> f64 {
        let Some(water) = self.water else {
            return 0.0;
        };
        let from_mean = self.sounded_from_mean.contains(&cell)
            || self.cells.iter().any(|header| {
                header.name == cell && header.sounding_datum == ChartValue::Given(MEAN_SEA_LEVEL)
            });
        if from_mean {
            return water.level.min(water.above_mean).min(0.0);
        }
        let sounded_from = water.datum.is_some_and(|datum| {
            self.cells.iter().any(|header| {
                header.name == cell && header.sounding_datum == ChartValue::Given(datum)
            })
        });
        if water.level <= 0.0 || (sounded_from && !self.sounded_otherwise.contains(&cell)) {
            water.level
        } else {
            0.0
        }
    }

    /// Whether the chart of the cell may sound from above the datum of the tide heights, and so
    /// how far below its datum the water could be (SPEC-0346). `None` where it cannot.
    fn hidden_level(&self, cell: &str) -> Option<f64> {
        /// Lower than every other low water datum in use.
        const LOWEST_ASTRONOMICAL_TIDE: u8 = 23;
        const MEAN_LOWER_LOW_WATER: u8 = 12;
        let water = self.water?;
        if self.sounded_from_mean.contains(&cell) {
            return None;
        }
        let charted = self.cells.iter().find(|header| header.name == cell)?;
        let charted = charted.sounding_datum.clone();
        // A cell that sounds from mean sea level already counts the whole fall.
        if charted == ChartValue::Given(MEAN_SEA_LEVEL) {
            return None;
        }
        let shared = water.datum.is_some_and(|datum| {
            let below = datum == MEAN_LOWER_LOW_WATER
                && charted == ChartValue::Given(LOWEST_ASTRONOMICAL_TIDE);
            (below || charted == ChartValue::Given(datum))
                && !self.sounded_otherwise.contains(&cell)
        });
        (!shared && water.above_mean < self.water_level(cell)).then_some(water.above_mean)
    }

    /// Whether the depth is too little only on a datum that may be higher than the tide's.
    fn shallow_on_datum(&self, cell: &str, depth: f64) -> bool {
        self.hidden_level(cell)
            .is_some_and(|level| depth < self.limits.draft + self.limits.under_keel - level)
    }

    /// Whether the depth is too little, and whether only the margin of depth makes it so.
    fn too_shallow(
        &self,
        feature: &Stored<'_>,
        depth: f64,
        (distance, at): (f64, f64),
    ) -> Option<bool> {
        let needed = self.limits.draft + self.limits.under_keel - self.water_level(feature.cell);
        if depth < needed {
            return Some(false);
        }
        let required = |zone| {
            let (_, fixed, part) = zone_margins(zone, self.limits);
            needed + fixed + part * needed.max(0.0)
        };
        // The zone is looked up only where it decides.
        (depth < required(UNASSESSED) && depth < required(self.zone_of(feature, at, distance)))
            .then_some(true)
    }
}

/// What a thing near the leg counts as.
struct Hazard {
    kind: FindingKind,
    /// The clearance it needs from the hull.
    clearance: f64,
    /// Whether only the depth margin makes it one.
    by_depth: bool,
    distance: f64,
    at: f64,
}

/// The hazard of a feature for the classes that are kept off by a clearance, if it is one.
fn hazard(around: &Around<'_, '_>, feature: &Stored<'_>, lit: &[Position]) -> Option<Hazard> {
    let limits = around.limits;
    let values = &feature.record.values;
    let depth = match feature.class {
        Class::DepthArea | Class::DredgedArea => Some(values.area_depth()),
        Class::DepthContour => Some(given(&values.contour_depth)),
        Class::UnderwaterRock | Class::Wreck | Class::Obstruction => {
            Some(given(&values.sounding_depth))
        }
        _ => None,
    };
    let (kind, clearance, by_depth, (distance, at)) = if let Some(depth) = depth {
        let nearest = around.distance(feature);
        let (kind, by_depth) = match depth {
            None => (FindingKind::UnknownDepth, false),
            Some(depth) => (
                FindingKind::Shallow { depth },
                around.too_shallow(feature, depth, nearest)?,
            ),
        };
        (kind, limits.dangers, by_depth, nearest)
    } else {
        match feature.class {
            Class::Soundings => {
                // The shallowest sounding within the clearance, and the nearest of those; else one
                // near enough to matter on a coarse chart.
                let clear_by = limits.beam / 2.0 + limits.dangers;
                let mut found: Option<(f64, f64, f64, bool, bool)> = None;
                for piece in feature.pieces {
                    let Shape::Soundings(soundings) = &piece.shape else {
                        continue;
                    };
                    for &(point, depth) in soundings {
                        let (distance, at) =
                            nearest(&around.plane, &Shape::Point(point), around.a, around.b);
                        let Some(by_depth) = around.too_shallow(feature, depth, (distance, at))
                        else {
                            continue;
                        };
                        let beyond = !around.within(feature, at, distance, clear_by);
                        let worse = found.is_none_or(|(d, _, far, by, out)| {
                            (beyond, by_depth, depth, distance) < (out, by, d, far)
                        });
                        if (!beyond || distance <= NEAR_HAZARDS) && worse {
                            found = Some((depth, at, distance, by_depth, beyond));
                        }
                    }
                }
                let (depth, at, distance, by_depth, _) = found?;
                (
                    FindingKind::Shallow { depth },
                    limits.dangers,
                    by_depth,
                    (distance, at),
                )
            }
            Class::Land | Class::Coastline => (
                FindingKind::Land,
                limits.land,
                false,
                around.distance(feature),
            ),
            Class::UnsurveyedArea => (
                FindingKind::Unsurveyed,
                limits.dangers,
                false,
                around.distance(feature),
            ),
            class if STRUCTURES.contains(&class) => (
                FindingKind::Structure,
                limits.structures,
                false,
                around.distance(feature),
            ),
            class if MARKS.contains(&class) => {
                let shows_light = matches!(feature.class, Class::Light)
                    || feature.pieces.iter().any(|piece| match &piece.shape {
                        Shape::Point(at) => lit.iter().any(|light| {
                            let at = around.plane.xy(*at);
                            let light = around.plane.xy(Point::new(*light));
                            (at.x - light.x).hypot(at.y - light.y) <= SAME_PLACE
                        }),
                        _ => false,
                    });
                let clearance = if shows_light {
                    limits.lit_marks
                } else {
                    limits.lit_marks.max(limits.unlit_marks)
                };
                (
                    FindingKind::Mark,
                    clearance,
                    false,
                    around.distance(feature),
                )
            }
            _ => return None,
        }
    };
    Some(Hazard {
        kind,
        clearance,
        by_depth,
        distance,
        at,
    })
}

/// The shallowest depth of the feature, within the clearance of dangers, that is too little
/// only on a datum above the tide's, and where (SPEC-0346); none where the feature has a depth
/// that is too little anyway, which is reported as that.
fn hidden(around: &Around<'_, '_>, feature: &Stored<'_>) -> Option<(f64, f64, f64)> {
    // Most checks have no tide to hide anything.
    around.hidden_level(feature.cell)?;
    let values = &feature.record.values;
    let depth = match feature.class {
        Class::DepthArea | Class::DredgedArea => values.area_depth(),
        Class::DepthContour => given(&values.contour_depth),
        Class::UnderwaterRock | Class::Wreck | Class::Obstruction => given(&values.sounding_depth),
        _ => None,
    };
    let places: Vec<(f64, (f64, f64))> = match depth {
        Some(depth) => vec![(depth, around.distance(feature))],
        None if feature.class == Class::Soundings => feature
            .pieces
            .iter()
            .filter_map(|piece| match &piece.shape {
                Shape::Soundings(soundings) => Some(soundings),
                _ => None,
            })
            .flatten()
            .map(|&(point, depth)| {
                let point = Shape::Point(point);
                (depth, nearest(&around.plane, &point, around.a, around.b))
            })
            .collect(),
        None => return None,
    };
    let clear_by = around.limits.beam / 2.0 + around.limits.dangers;
    let mut found: Option<(f64, f64, f64)> = None;
    for (depth, (distance, at)) in places {
        if !around.within(feature, at, distance, clear_by) {
            continue;
        }
        if around.too_shallow(feature, depth, (distance, at)).is_some() {
            return None;
        }
        if around.shallow_on_datum(feature.cell, depth)
            && found.is_none_or(|(least, ..)| depth < least)
        {
            found = Some((depth, distance, at));
        }
    }
    found
}

/// The charted clearance that says whether the boat passes under the feature, if it is a thing
/// passed under.
pub(crate) fn clearance_under(class: Class, values: &Values) -> Option<&Value<f64>> {
    match class {
        // An opening bridge is taken as closed.
        Class::Bridge => Some(match &values.closed_clearance {
            Value::Absent => &values.vertical_clearance,
            closed => closed,
        }),
        Class::OverheadCable | Class::OverheadPipe => Some(&values.safe_clearance),
        Class::Conveyor => Some(&values.vertical_clearance),
        _ => None,
    }
}

/// The clearance that a cable charts where it charts no safe one.
pub(crate) fn charted_cable(class: Class, values: &Values) -> Option<f64> {
    let unsafe_only = class == Class::OverheadCable && given(&values.safe_clearance).is_none();
    unsafe_only
        .then(|| given(&values.vertical_clearance))
        .flatten()
}

/// Whether a boat that opts in passes under a cable of the charted clearance.
pub(crate) fn passes_charted(charted: f64, margin: f64, limits: &CheckLimits) -> bool {
    charted - margin >= limits.air_draft + limits.overhead
}

/// The restrictions of a feature: whether entry is prohibited, and whether there is something to
/// note.
pub(crate) fn restrictions(feature: &Stored<'_>) -> (bool, bool) {
    let record = feature.record;
    // What an S-57 cell wrote is read too, so that no restriction is lost by converting: S-101
    // does not allow every code on every feature type.
    let converted = record.attributes.iter().filter(|a| {
        matches!(&a.code, Code::Name(name) if name.strip_prefix("restriction")
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('[')))
    });
    let written = record
        .written
        .iter()
        .filter(|a| a.code == Code::Number(RESTRICTION));
    let (mut prohibited, mut noted) = (false, false);
    for attribute in converted.chain(written) {
        match codes(&attribute.text) {
            Some(codes) => {
                prohibited |= codes.contains(&7);
                noted |= codes.contains(&8) || codes.contains(&14);
            }
            None => noted = true,
        }
    }
    (prohibited, noted)
}

/// The kind and whether it is found, of a thing that is passed under or through: within half the
/// beam of the track, and the margin of its position.
fn under(around: &Around<'_, '_>, feature: &Stored<'_>, course: f64) -> Option<FindingKind> {
    let limits = around.limits;
    let values = &feature.record.values;
    // The datum of the clearances: the feature's own, or else that of its cell.
    let datum = || match &values.vertical_datum {
        Value::Absent => around
            .cells
            .iter()
            .find(|cell| cell.name == feature.cell)
            .map_or(ChartValue::Absent, |cell| cell.vertical_datum.clone()),
        own => own.clone(),
    };
    // The water that rises takes from the height there is (SPEC-0283).
    let rise = around.water.map_or(0.0, |water| {
        if datum() == ChartValue::Given(MEAN_HIGH_WATER)
            && !around.measured_otherwise.contains(&feature.cell)
        {
            water.rise_above_high_water
        } else {
            water.rise
        }
    });
    let limits = &CheckLimits {
        overhead: limits.overhead + rise,
        ..*limits
    };
    let overhead = |clearance: &Value<f64>| {
        let needed = limits.air_draft + limits.overhead;
        match given(clearance) {
            Some(clearance) if clearance >= needed => FindingKind::PassUnder {
                clearance,
                datum: datum(),
            },
            clearance => FindingKind::OverheadTooLow { clearance },
        }
    };
    if let Some(clearance) = clearance_under(feature.class, values) {
        let charted = charted_cable(feature.class, values).zip(limits.cable_margin);
        return Some(match (overhead(clearance), charted) {
            (FindingKind::OverheadTooLow { clearance: None }, Some((charted, margin)))
                if passes_charted(charted, margin, limits) =>
            {
                FindingKind::PassUnderCharted {
                    clearance: charted,
                    datum: datum(),
                }
            }
            (kind, _) => kind,
        });
    }
    let (prohibited, noted) = restrictions(feature);
    if prohibited {
        return Some(FindingKind::EntryProhibited);
    }
    let by_class = match feature.class {
        Class::CautionArea | Class::MilitaryPracticeArea => Some(FindingKind::Restricted),
        // With the traffic rules off only one that is also restricted comes here, and the note
        // of that takes the place of this one.
        Class::TrafficSeparationZone | Class::TrafficSeparationLine => {
            Some(FindingKind::TrafficZone)
        }
        Class::TrafficLane if limits.traffic_rules => lane(feature, course, limits.lane_angle),
        Class::Fairway if limits.traffic_rules => Some(FindingKind::InFairway),
        _ => None,
    };
    // A note of a restriction never takes the place of what blocks.
    match by_class {
        Some(kind) if kind.blocks() || !noted => Some(kind),
        by_class => noted.then_some(FindingKind::Restricted).or(by_class),
    }
}

/// How far the course turns from the direction, in degrees from 0 to 180.
fn turn_from(direction: f64, course: f64) -> f64 {
    let turn = (course - direction).rem_euclid(360.0);
    turn.min(360.0 - turn)
}

/// Whether the feature is a lane, a separation zone, a separation line or a fairway, and says
/// nothing but that: with the traffic rules off such a thing is not looked at.
pub(crate) fn only_of_traffic(feature: &Stored<'_>) -> bool {
    let of_traffic = matches!(
        feature.class,
        Class::TrafficLane
            | Class::TrafficSeparationZone
            | Class::TrafficSeparationLine
            | Class::Fairway
    );
    of_traffic && restrictions(feature) == (false, false)
}

/// Whether the course makes any way against the direction of the lane: more than square to it.
pub(crate) fn against(feature: &Stored<'_>, course: f64) -> bool {
    let orientation = given(&marks(feature.record.told()).orientation);
    // A hair more, for a crossing that is exactly square after the conversion.
    orientation.is_some_and(|to| turn_from(to.degrees(), course) > 90.0 + 1e-6)
}

/// What taking a traffic lane on the course is.
pub(crate) fn lane(feature: &Stored<'_>, course: f64, angle: f64) -> Option<FindingKind> {
    // A hair more, so that a course exactly at the angle is within it after the conversion.
    let angle = angle.to_degrees() + 1e-9;
    let Some(orientation) = given(&marks(feature.record.told()).orientation) else {
        return Some(FindingKind::LaneAngle);
    };
    let turn = turn_from(orientation.degrees(), course);
    if turn >= 150.0 {
        Some(FindingKind::AgainstLane)
    } else if turn <= angle || (90.0 - angle..=90.0 + angle).contains(&turn) {
        None
    } else {
        Some(FindingKind::LaneAngle)
    }
}

/// Looks at one piece. Gives whether it should be split for a finer usage to decide part of it.
fn look(
    piece: &Piece,
    limits: &CheckLimits,
    features: &[Stored<'_>],
    cells: &[Header],
    water: Option<Water>,
    found: &mut Found,
) -> bool {
    let plane = Plane::at(piece.from);
    let a = Xy { x: 0.0, y: 0.0 };
    let b = plane.xy(Point::new(piece.to));
    let hull = limits.beam / 2.0;
    let widest = [
        limits.land,
        limits.dangers,
        limits.lit_marks,
        limits.unlit_marks,
        limits.structures,
    ]
    .into_iter()
    .fold(0.0, f64::max);
    let reach = hull + widest;

    let level = deciding_usage(&plane, features, cells, a, b, reach);
    if piece.length > SPLIT
        && [a, between(a, b, 0.5), b]
            .into_iter()
            .any(|at| deciding_usage(&plane, features, cells, at, at, reach) > level)
    {
        return true;
    }

    let mut zones: HashMap<&str, u8> = HashMap::new();
    for feature in features.iter().filter(|f| f.class == Class::DataQuality) {
        let near = feature
            .pieces
            .iter()
            .any(|p| nearest(&plane, &p.shape, a, b).0 <= reach);
        if near {
            let zone = given(&feature.record.values.zone_of_confidence).unwrap_or(UNASSESSED);
            zones
                .entry(feature.cell)
                .and_modify(|worst| *worst = (*worst).max(zone))
                .or_insert(zone);
        }
    }
    // An area states a datum of its own for its part of a cell.
    let otherwise = |class: Class, datum: Option<u8>| -> Vec<&str> {
        let Some(datum) = datum else {
            return Vec::new();
        };
        features
            .iter()
            .filter(|f| {
                f.class == class
                    && f.record.values.vertical_datum != Value::Given(datum)
                    && f.pieces
                        .iter()
                        .any(|p| nearest(&plane, &p.shape, a, b).0 <= reach + WIDEST)
            })
            .map(|f| f.cell)
            .collect()
    };
    let sounded_otherwise = otherwise(
        Class::SoundingDatumArea,
        water.and_then(|water| water.datum),
    );
    let sounded_from_mean = features
        .iter()
        .filter(|f| {
            f.class == Class::SoundingDatumArea
                && f.record.values.vertical_datum == Value::Given(MEAN_SEA_LEVEL)
                && f.pieces
                    .iter()
                    .any(|p| nearest(&plane, &p.shape, a, b).0 <= reach + WIDEST)
        })
        .map(|f| f.cell)
        .collect();
    let measured_otherwise = otherwise(Class::VerticalDatumArea, water.map(|_| MEAN_HIGH_WATER));
    let around = Around {
        limits,
        sounded_otherwise,
        measured_otherwise,
        sounded_from_mean,
        plane,
        a,
        b,
        cells,
        quality: features
            .iter()
            .filter(|f| f.class == Class::DataQuality)
            .collect(),
        level,
        water,
        zones,
    };
    let lit: Vec<Position> = features
        .iter()
        .filter(|f| f.class == Class::Light)
        .flat_map(|f| f.pieces)
        .filter_map(|p| match p.shape {
            Shape::Point(at) => {
                let (longitude, latitude) = at.degrees();
                Position::from_degrees(latitude, longitude).ok()
            }
            _ => None,
        })
        .collect();

    let place = |at: f64| {
        let point = plane.point(between(a, b, at));
        let (longitude, latitude) = point.degrees();
        Position::from_degrees(latitude, longitude).unwrap_or(piece.from)
    };
    let finding = |kind, at: f64, distance: f64, feature: Option<&Stored<'_>>, data| Finding {
        leg: piece.leg,
        kind,
        position: place(at),
        along: Distance::from_metres(piece.start + at * piece.length),
        distance: Distance::from_metres(distance),
        cell: feature.map(|f| f.cell.to_owned()),
        place: feature.map(|f| f.place),
        class: feature.map(|f| f.class),
        from_data_quality: data,
    };

    // A leg that crosses what it may not is not followed by the margin alone.
    let bearing = (b.x.atan2(b.y)).to_degrees().rem_euclid(360.0);
    // The nearest hazard, for a chart too coarse to show all of them.
    let mut coarse: Option<(f64, f64)> = None;
    // A thing of a less detailed cell is left out where the detailed coverage reaches it: always
    // within the widest clearance, which the deciding usage covers, and beyond it only when that
    // coverage holds all as far out as the thing is.
    let detailed = areas(features, |f| {
        is_coverage(f) && usage_of(cells, f.cell).is_some_and(|usage| usage >= level)
    });
    let superseded =
        |distance: f64| distance <= reach || holds_all(&plane, &detailed, a, b, distance);
    for feature in features {
        if !limits.traffic_rules && only_of_traffic(feature) {
            continue;
        }
        let danger = matches!(
            feature.class,
            Class::UnderwaterRock | Class::Wreck | Class::Obstruction
        );
        let less_detailed = !danger && !around.decides(feature.cell);
        // The depth of this area is not charted: a leg over it says what was taken (SPEC-0204).
        if feature.class == Class::DredgedArea
            && !less_detailed
            && given(&feature.record.values.depth_from).is_none()
            && let Some(depth) = given(&feature.record.values.depth_taken)
        {
            let (distance, at) = around.distance(feature);
            if distance <= hull {
                let kind = FindingKind::DredgedDepthTaken { depth };
                found.add(finding(kind, at, distance, Some(feature), false));
            }
        }
        // Said beside whatever else the feature counts as.
        if let Some((depth, distance, at)) = hidden(&around, feature)
            && !(less_detailed && superseded(distance))
        {
            if let Some(cell) = cells.iter().find(|c| c.name == feature.cell) {
                found.cell(cell);
            }
            let kind = FindingKind::ShallowOnDatum { depth };
            let data = distance > hull + around.limits.dangers;
            found.add(finding(kind, at, distance, Some(feature), data));
        }
        if let Some(hazard) = hazard(&around, feature, &lit) {
            let clear_by = hull + hazard.clearance;
            let hazardous = matches!(
                hazard.kind,
                FindingKind::Land
                    | FindingKind::Shallow { .. }
                    | FindingKind::UnknownDepth
                    | FindingKind::Unsurveyed
            );
            let near = hazardous && hazard.distance <= hull + NEAR_HAZARDS;
            let within = around.within(feature, hazard.at, hazard.distance, clear_by);
            if !(near || within) || (less_detailed && superseded(hazard.distance)) {
                continue;
            }
            if near && coarse.is_none_or(|(d, _)| hazard.distance < d) {
                coarse = Some((hazard.distance, hazard.at));
            }
            if within {
                let data = hazard.by_depth || hazard.distance > clear_by;
                if let Some(cell) = cells.iter().find(|c| c.name == feature.cell) {
                    found.cell(cell);
                }
                found.add(finding(
                    hazard.kind,
                    hazard.at,
                    hazard.distance,
                    Some(feature),
                    data,
                ));
            }
            continue;
        }
        let (distance, at) = around.distance(feature);
        let reached = around.within(feature, at, distance, hull);
        let spans = if reached {
            spans_of(feature, features)
        } else {
            Vec::new()
        };
        // The margin that the bridge was reached by is the one that its spans are to cover.
        let covered = !spans.is_empty() && {
            let wide = hull + around.position_margin(feature, at, distance);
            !feature
                .pieces
                .iter()
                .any(|piece| open_beside_spans(&plane, &piece.shape, &spans, a, b, wide))
        };
        if reached
            && !covered
            && !(less_detailed && superseded(distance))
            && let Some(kind) = under(&around, feature, bearing)
        {
            let data = distance > hull;
            // A note from the margin alone is noise, and so is a lane the track only comes near.
            if data && (!kind.blocks() || kind == FindingKind::AgainstLane) {
                continue;
            }
            if let Some(cell) = cells.iter().find(|c| c.name == feature.cell) {
                found.cell(cell);
            }
            found.add(finding(kind, at, distance, Some(feature), data));
        }
    }

    if limits.traffic_rules {
        for side in sides(features, &|f| around.decides(f.cell)) {
            let Some(at) = side.crossed(&around.plane, a, b) else {
                continue;
            };
            let Some(feature) = features.get(side.feature) else {
                continue;
            };
            let (distance, _) = around.distance(feature);
            if let Some(cell) = cells.iter().find(|c| c.name == feature.cell) {
                found.cell(cell);
            }
            let kind = FindingKind::OutsideChannel;
            found.add(finding(kind, at, distance, Some(feature), false));
        }
    }

    if limits.traffic_rules {
        let decided = fairways(features, &|f| around.decides(f.cell));
        let port = port_side(&decided, &around.plane, b, limits.beam, limits.dangers);
        if port.along {
            let kind = FindingKind::PortSideOfFairway;
            found.add(finding(kind, port.at, 0.0, None, false));
        }
    }

    if limits.traffic_rules && limits.scheme_distance.is_some() {
        let kept = keep_off(
            features,
            &|f| around.decides(f.cell),
            false,
            limits.scheme_distance,
        );
        // A tenth farther, as a leg that keeps clear runs at the distance itself.
        if let Some(at) = within(&kept, &around.plane, b, NOTED_BEYOND).at {
            found.add(finding(FindingKind::NearScheme, at, 0.0, None, false));
        }
    }

    if limits.turbulence_detour > 0.0 {
        for feature in features {
            if feature.class != Class::WaterTurbulence {
                continue;
            }
            let (distance, at) = around.distance(feature);
            if distance > turbulence::REACH {
                continue;
            }
            if let Some(cell) = cells.iter().find(|c| c.name == feature.cell) {
                found.cell(cell);
            }
            let category = turbulence_category(feature.record.told());
            let kind = FindingKind::Turbulence { category };
            found.add(finding(kind, at, distance, Some(feature), false));
        }
    }

    let covering = areas(features, is_coverage);
    if !holds_all(&plane, &covering, a, b, reach) {
        found.add(finding(FindingKind::NoCoverage, 0.0, 0.0, None, false));
    } else {
        let stated = areas(features, |f| {
            matches!(
                f.class,
                Class::DepthArea | Class::DredgedArea | Class::Land | Class::UnsurveyedArea
            ) && around.decides(f.cell)
        });
        if !holds_all(&plane, &stated, a, b, reach) {
            found.add(finding(FindingKind::UnknownDepth, 0.0, 0.0, None, false));
        }
    }
    if level < DETAILED
        && let Some((distance, at)) = coarse
    {
        found.add(finding(FindingKind::CoarseChart, at, distance, None, false));
    }
    // The covering cells near the leg that decide, and whether their data is good.
    for cell in cells {
        let near = features.iter().any(|f| {
            f.cell == cell.name
                && is_coverage(f)
                && f.pieces
                    .iter()
                    .any(|p| nearest(&plane, &p.shape, a, b).0 <= reach)
        });
        if near && around.decides(&cell.name) {
            found.cell(cell);
            if around.zone(&cell.name) >= 4 {
                let mut note = finding(FindingKind::LowQuality, 0.0, 0.0, None, false);
                note.cell = Some(cell.name.clone());
                found.add(note);
            }
        }
    }
    false
}

/// Whether what the check only notes, and a shortcut is not to take on anew (SPEC-0175).
const fn heeded(kind: &FindingKind) -> bool {
    matches!(
        kind,
        FindingKind::Restricted
            | FindingKind::LaneAngle
            | FindingKind::TrafficZone
            | FindingKind::OutsideChannel
            | FindingKind::InFairway
            | FindingKind::PortSideOfFairway
            | FindingKind::NearScheme
    )
}

/// Whether one leg from the first point of `replaced` to its last may take the place of its legs
/// (SPEC-0175): nothing on it blocks, and it says nothing of the rules about a thing that none of
/// them says of that thing.
///
/// # Errors
///
/// As [`check`].
pub fn may_replace(
    replaced: &[CheckPoint],
    limits: &CheckLimits,
    source: &dyn Source,
    tides: Option<&dyn Tides>,
) -> Result<bool, ChartQueryError> {
    // A saved route has no timing, so the water is the worst the stations can ever give, as for a
    // check with none (SPEC-0283).
    let check = |points: &[CheckPoint], limits: &CheckLimits, source: &dyn Source| {
        allowed(points, &|_| *limits)?;
        let mut sea = tides.map(|tides| Sea {
            tides,
            windows: vec![None; points.len() - 1],
            told: vec![None; points.len() - 1],
        });
        check_sea(points, &|_| *limits, source, sea.as_mut())
    };
    let (Some(&from), Some(&to)) = (replaced.first(), replaced.last()) else {
        return Err(ChartQueryError::BadRequest);
    };
    let new = check(&[from, to], limits, source)?;
    if !new.clear {
        return Ok(false);
    }
    // One area to take care in is not another, so the thing counts as well as the kind.
    let of = |finding: &Finding| {
        (
            discriminant(&finding.kind),
            finding.cell.clone(),
            finding.place,
        )
    };
    let noted: Vec<_> = new
        .findings
        .iter()
        .filter(|finding| heeded(&finding.kind))
        .map(of)
        .collect();
    if noted.is_empty() {
        return Ok(true);
    }
    let old = check(replaced, limits, source)?;
    Ok(noted
        .iter()
        .all(|noted| old.findings.iter().any(|f| of(f) == *noted)))
}

/// Checks the line of points against the chart at the limits.
///
/// # Errors
///
/// The line or the limits are not allowed, or the source cannot be read.
pub fn check(
    points: &[CheckPoint],
    limits: &CheckLimits,
    source: &dyn Source,
) -> Result<RouteCheck, ChartQueryError> {
    check_legs(points, &|_| *limits, source)
}

/// [`check`] with the limits of each leg, the one from point `leg` to the next (SPEC-0197).
///
/// # Errors
///
/// As [`check`].
pub fn check_legs(
    points: &[CheckPoint],
    limits_of: &dyn Fn(usize) -> CheckLimits,
    source: &dyn Source,
) -> Result<RouteCheck, ChartQueryError> {
    allowed(points, limits_of)?;
    check_legs_within(points, limits_of, source)
}

/// Refuses a line or limits that a client may not state.
pub(crate) fn allowed(
    points: &[CheckPoint],
    limits_of: &dyn Fn(usize) -> CheckLimits,
) -> Result<(), ChartQueryError> {
    if !(2..=MAX_CHECK_POINTS).contains(&points.len())
        || !(0..points.len() - 1).all(|leg| valid(&limits_of(leg)))
    {
        return Err(ChartQueryError::BadRequest);
    }
    Ok(())
}

/// [`check_legs`] with limits that the router has lowered below what a client may state, as to
/// nothing under the keel (SPEC-0203). The number of points is the caller's to keep.
pub(crate) fn check_legs_within(
    points: &[CheckPoint],
    limits_of: &dyn Fn(usize) -> CheckLimits,
    source: &dyn Source,
) -> Result<RouteCheck, ChartQueryError> {
    check_sea(points, limits_of, source, None)
}

/// The predicted water of a check: the tides, when each leg is sailed, and what each leg met.
pub(crate) struct Sea<'a> {
    pub(crate) tides: &'a dyn Tides,
    pub(crate) windows: Vec<Option<(i64, i64)>>,
    pub(crate) told: Vec<Option<LegWater>>,
}

impl Sea<'_> {
    fn piece(&mut self, leg: usize, from: Position, to: Position) -> Option<Water> {
        let window = self.windows.get(leg).copied().flatten();
        water::at(self.tides, window, from, to, self.told.get_mut(leg)?)
    }
}

/// [`check_legs_within`] with the predicted water (SPEC-0283).
pub(crate) fn check_sea(
    points: &[CheckPoint],
    limits_of: &dyn Fn(usize) -> CheckLimits,
    source: &dyn Source,
    mut sea: Option<&mut Sea<'_>>,
) -> Result<RouteCheck, ChartQueryError> {
    let legs: Vec<_> = points
        .windows(2)
        .filter_map(|pair| match pair {
            [from, to] => Some((
                from.position,
                to.position,
                to.method,
                leg(from.position, to.position, to.method),
            )),
            _ => None,
        })
        .collect();
    let total: f64 = legs.iter().map(|(.., (length, _))| length).sum();
    if total.is_nan() || total > MAX_CHECK_METRES {
        return Err(ChartQueryError::BadRequest);
    }

    let mut found = Found::default();
    for (index, &(from, to, method, (length, course))) in legs.iter().enumerate() {
        let limits = &limits_of(index);
        let hull = limits.beam / 2.0;
        let widest = [
            limits.land,
            limits.dangers,
            limits.lit_marks,
            limits.unlit_marks,
            limits.structures,
        ]
        .into_iter()
        .fold(0.0, f64::max);
        let scheme = limits
            .scheme_distance
            .map_or(0.0, |distance| distance * (1.0 + NOTED_BEYOND));
        let looked = hull + widest.max(NEAR_HAZARDS).max(scheme) + WIDEST;
        let count = (length / PIECE).ceil().max(1.0);
        let step = length / count;
        let mut at = from;
        for number in 1..=count as u32 {
            let next = if f64::from(number) >= count {
                to
            } else {
                on(from, course, method, step * f64::from(number)).unwrap_or(to)
            };
            // The piece, and the halves it is split into, deepest first.
            let mut waiting = vec![Piece {
                leg: index,
                from: at,
                to: next,
                start: step * f64::from(number - 1),
                length: step,
                halved: 0,
            }];
            while let Some(piece) = waiting.pop() {
                let water = sea
                    .as_mut()
                    .and_then(|sea| sea.piece(index, piece.from, piece.to));
                let area = around(piece.from, piece.to, looked);
                let mut split = false;
                source.near(&area, &mut |features, cells| {
                    split = look(&piece, limits, features, cells, water, &mut found);
                })?;
                if split && piece.halved < HALVINGS {
                    let half = piece.length / 2.0;
                    let (length, course) = leg(piece.from, piece.to, method);
                    let middle = on(piece.from, course, method, length / 2.0).unwrap_or(piece.to);
                    waiting.push(Piece {
                        leg: index,
                        from: middle,
                        to: piece.to,
                        start: piece.start + half,
                        length: half,
                        halved: piece.halved + 1,
                    });
                    waiting.push(Piece {
                        leg: index,
                        from: piece.from,
                        to: middle,
                        start: piece.start,
                        length: half,
                        halved: piece.halved + 1,
                    });
                }
            }
            at = next;
        }
    }

    let Found {
        mut findings,
        mut cells,
        ..
    } = found;
    findings.sort_by(|a, b| {
        (!a.kind.blocks(), a.leg, a.along.metres())
            .partial_cmp(&(!b.kind.blocks(), b.leg, b.along.metres()))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let clear = !findings.iter().any(|f| f.kind.blocks());
    let truncated = findings.len() > MAX_FINDINGS;
    findings.truncate(MAX_FINDINGS);
    cells.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(RouteCheck {
        findings,
        truncated,
        clear,
        cells,
    })
}

/// A box that holds everything within `within` metres of the piece.
fn around(from: Position, to: Position, within: f64) -> Area {
    let (one, other) = (search_box(from, within), search_box(to, within));
    // The shorter way round from the one to the other.
    let east = (to.longitude_degrees() - from.longitude_degrees()).rem_euclid(360.0) <= 180.0;
    let (west, eastern) = if east {
        (one.west, other.east)
    } else {
        (other.west, one.east)
    };
    Area {
        south: one.south.min(other.south),
        north: one.north.max(other.north),
        west,
        east: eastern,
    }
}
