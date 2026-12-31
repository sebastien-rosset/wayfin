//! The router (SPEC-0199): a short way over the routing index that keeps the margins of the
//! boat's profile, checked as any route is. Pure.

mod kept;
pub(crate) mod levels;
mod search;
#[cfg(test)]
mod tests;
pub(crate) mod walls;
mod water;

use chart::model::Class;
use engine_api::{
    Area, Binding, ChartQueryError, CheckLimits, CheckPoint, CheckedLeg, Clearance, CloseQuarters,
    Finding, FindingKind, LegMethod, Limit, Margins, NightBegins, NoRoute, RouteCheck, RouteTiming,
};
use geodesy::{Distance, Position, rhumb_line, sun};

use crate::check::{Source, check_legs_within};
use crate::{sets, timing};
pub use kept::Kept;
use walls::Walls;
use water::Water;

/// The widest area that is looked at, in degrees, as the routing index takes.
const SPAN: f64 = 3.0;

/// The least that the area reaches beyond the start and the goal: 3 NM.
const LEAST_BEYOND: f64 = 5_556.0;

/// The most searches of one area, each ruling out what the check blocked in the one before.
const ROUNDS: usize = 20;

/// The longest piece that joins an end charted as land or on a structure to the water: the error
/// of a position fix and of the chart, and no way across a breakwater.
pub(crate) const JOIN_METRES: f64 = 50.0;

/// The circles and the directions on each that such water is looked for on: from 2 m, 16 circles
/// reach past [`JOIN_METRES`].
const CIRCLES: usize = 16;
const BEARINGS: u32 = 16;

/// Metres in a degree of latitude.
const DEGREE: f64 = 111_120.0;

/// What is to be solved.
#[derive(Debug, Clone, Copy)]
pub struct Problem {
    /// Where the route starts.
    pub start: Position,
    /// Where it goes.
    pub goal: Position,
    /// What the boat needs by day.
    pub day: CheckLimits,
    /// And in the dark.
    pub night: CheckLimits,
    /// What is not passed where a way keeps it, though less than `day` and `night` want.
    pub minimum: Margins,
    /// What applies near an end that no way leaves or reaches while keeping `minimum`.
    pub close: CloseQuarters,
    /// How much longer a way may be to stay in a dredged channel, as a part of its length.
    pub channel_preference: f64,
    /// When night begins and ends.
    pub night_begins: NightBegins,
    /// When it is sailed.
    pub timing: RouteTiming,
}

/// The answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Solved {
    /// A route. The check finds it clear, but for what `warnings` names in a berth.
    Route {
        /// From the start to the goal.
        points: Vec<CheckPoint>,
        /// How long it is.
        length: Distance,
        /// When each leg is sailed.
        legs: Vec<CheckedLeg>,
        /// What the check says, with the margins that each leg was searched under.
        check: RouteCheck,
        /// Where a wanted margin is not kept.
        warnings: Vec<Finding>,
        /// Whether the time limit ended the search for a route that keeps more of them.
        cut_short: bool,
    },
    /// None.
    NoRoute(NoRoute),
}

/// Why a solve is to end before it has its answer (SPEC-0206).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Halt {
    /// Its time limit is reached.
    OutOfTime,
    /// Its client wants it no more.
    Stopped,
}

/// Asked as a solve goes, and often: whether it is to end. Once it says so it goes on saying so.
pub type Halted<'a> = dyn Fn() -> Option<Halt> + 'a;

/// Ends a stopped solve with no answer, and one that is out of time with that.
fn go_on(halted: &Halted<'_>) -> Result<Result<(), NoRoute>, ChartQueryError> {
    match halted() {
        None => Ok(Ok(())),
        Some(Halt::OutOfTime) => Ok(Err(NoRoute::OutOfTime)),
        Some(Halt::Stopped) => Err(ChartQueryError::Stopped),
    }
}

/// The length of a rhumb line in metres.
pub(crate) fn length(from: Position, to: Position) -> f64 {
    rhumb_line::inverse(from, to).distance.metres()
}

impl Problem {
    /// The speed, and the time at the end that the timing states.
    fn clock(&self) -> Option<(f64, i64, bool)> {
        match self.timing {
            RouteTiming::Any => None,
            RouteTiming::Departing { at, speed } => Some((speed, at, false)),
            RouteTiming::Arriving { at, speed } => Some((speed, at, true)),
        }
    }

    /// The limits at a place that is `sailed` metres from the end whose time is stated, at a
    /// level of [`levels`].
    fn limits_at(&self, place: Position, sailed: f64, level: u8) -> CheckLimits {
        let wanted = self.limits(place, sailed);
        levels::lowered(wanted, &self.minimum, &self.close.margins, level)
    }

    /// The margins that the legs are judged by.
    pub(crate) const fn margins(&self) -> sets::Margined {
        sets::Margined {
            day: self.day,
            night: self.night,
            night_begins: self.night_begins,
            minimum: self.minimum,
            close: self.close,
        }
    }

    /// The wanted limits there.
    fn limits(&self, place: Position, sailed: f64) -> CheckLimits {
        let Some((speed, at, arriving)) = self.clock() else {
            return self.night;
        };
        let passed = (sailed / speed * 1000.0).round() as i64;
        let time = if arriving {
            at.saturating_sub(passed)
        } else {
            at.saturating_add(passed)
        };
        if sun::elevation(place, time).degrees() < self.night_begins.sun_elevation_degrees() {
            self.night
        } else {
            self.day
        }
    }
}

pub(crate) fn points_of(places: &[Position]) -> Vec<CheckPoint> {
    places
        .iter()
        .map(|&position| CheckPoint {
            position,
            method: LegMethod::Rhumb,
            set: None,
        })
        .collect()
}

/// Whether a finding is what a berth may give up (SPEC-0203, criterion 7): the charted depth of an
/// area, unknown depth, unsurveyed water and a chart too coarse. A rock, a wreck, land and all
/// else are never given.
fn given_up(finding: &Finding) -> bool {
    let of_an_area = !matches!(
        finding.class,
        Some(Class::UnderwaterRock | Class::Wreck | Class::Obstruction)
    );
    match finding.kind {
        FindingKind::Shallow { .. } | FindingKind::UnknownDepth => of_an_area,
        FindingKind::Unsurveyed | FindingKind::CoarseChart => true,
        _ => false,
    }
}

/// A line with its legs' times and what the check says of it.
struct Checked {
    points: Vec<CheckPoint>,
    check: RouteCheck,
}

/// The check of the line, each leg with the margins of its level.
fn checked(
    problem: &Problem,
    places: &[Position],
    levels: &[u8],
    source: &dyn Source,
) -> Result<Checked, ChartQueryError> {
    let points = points_of(places);
    let legs = timing::legs(&points, &problem.timing, problem.night_begins)
        .ok_or(ChartQueryError::BadRequest)?;
    let wanted = |leg: usize| {
        if legs.get(leg).is_none_or(|leg| leg.night) {
            problem.night
        } else {
            problem.day
        }
    };
    let used = |leg: usize| {
        let level = levels.get(leg).copied().unwrap_or(0);
        levels::lowered(wanted(leg), &problem.minimum, &problem.close.margins, level)
    };
    let check = check_legs_within(&points, &used, source)?;
    Ok(Checked { points, check })
}

/// The ends that chart as land or on a structure and are joined to water by a straight piece
/// (SPEC-0203, criterion 8): the start, then the goal, as they were asked for.
type Joins = [Option<Position>; 2];

/// Whether the piece to an end that charts as land or a structure may cross it.
fn on_it(finding: &Finding) -> bool {
    matches!(finding.kind, FindingKind::Land | FindingKind::Structure)
}

/// The water nearest to the place that a boat may be in, no farther than [`JOIN_METRES`]:
/// looked for on circles round the place, each a quarter wider than the one before.
fn water_near(
    problem: &Problem,
    place: Position,
    to: Position,
    sailed: f64,
    source: &dyn Source,
) -> Result<Option<Position>, ChartQueryError> {
    let mut radius = 2.0;
    // Counted, so that no length makes the loop run on.
    for _ in 0..CIRCLES {
        let metres = f64::min(radius, JOIN_METRES);
        for bearing in 0..BEARINGS {
            let course =
                geodesy::Angle::from_degrees(360.0 * f64::from(bearing) / f64::from(BEARINGS));
            let out = Distance::from_metres(metres);
            let Ok(at) = rhumb_line::direct(place, course, out) else {
                continue;
            };
            if at_end(problem, at, to, sailed, source)?.is_empty() {
                return Ok(Some(at));
            }
        }
        if radius >= JOIN_METRES {
            break;
        }
        radius *= 1.25;
    }
    Ok(None)
}

/// The route that the search finds in the water with no leg below the level, checked. The problem
/// is between places on the water; `joins` are the ends that the pieces to them go to.
fn attempt(
    problem: &Problem,
    joins: Joins,
    water: &mut Water,
    level: u8,
    source: &dyn Source,
    halted: &Halted<'_>,
) -> Result<Result<Option<Solved>, NoRoute>, ChartQueryError> {
    water.ruled_at(level);
    // Only what stops the search at this level is named.
    water.stopped.set(None);
    let mut drawn = search::Drawn::default();
    for _ in 0..ROUNDS {
        let searched = search::way(problem, water, level, halted, &mut drawn);
        // A search that was halted says nothing of what is there.
        if let Err(why) = go_on(halted)? {
            return Ok(Err(why));
        }
        let mut way = match searched {
            Ok(Some(way)) => way,
            Ok(None) => break,
            Err(why) => return Ok(Err(why)),
        };
        let [start, goal] = joins;
        if let Some(start) = start {
            way.places.insert(0, start);
            way.levels.insert(0, levels::LOWEST);
        }
        if let Some(goal) = goal {
            way.places.push(goal);
            way.levels.push(levels::LOWEST);
        }
        let found = checked(problem, &way.places, &way.levels, source)?;
        let piece = |leg: usize| {
            (leg == 0 && start.is_some()) || (leg + 2 == way.places.len() && goal.is_some())
        };
        // A leg in a berth may rest on what the check does not find clear; it is warned of.
        let barred: Vec<Finding> = found
            .check
            .findings
            .iter()
            .filter(|finding| {
                let level = way.levels.get(finding.leg).copied().unwrap_or(0);
                let allowed = level >= levels::BERTH && given_up(finding)
                    || piece(finding.leg) && on_it(finding);
                finding.kind.blocks() && !allowed
            })
            .cloned()
            .collect();
        if let Err(why) = go_on(halted)? {
            return Ok(Err(why));
        }
        if barred.is_empty() && !found.check.truncated {
            let total = way
                .places
                .windows(2)
                .filter_map(|pair| match pair {
                    &[from, to] => Some(length(from, to)),
                    _ => None,
                })
                .sum();
            // What a client is told is what a check of the same points tells it.
            let mut points = found.points;
            for (point, &level) in points.iter_mut().skip(1).zip(&way.levels) {
                point.set = Some(levels::set(level));
            }
            let judged = sets::judge(&points, &problem.margins(), &problem.timing, source)?;
            return Ok(Ok(Some(Solved::Route {
                points,
                length: Distance::from_metres(total),
                legs: judged.legs,
                check: judged.check,
                warnings: judged.warnings,
                cut_short: false,
            })));
        }
        if !water.rule_out(&barred, problem) {
            break;
        }
    }
    Ok(Ok(None))
}

/// The route with the fewest margins given up, when none keeps them all: the highest level at
/// which there is a way, found by halving.
fn lower(
    problem: &Problem,
    joins: Joins,
    water: &mut Water,
    source: &dyn Source,
    halted: &Halted<'_>,
) -> Result<Result<Option<Solved>, NoRoute>, ChartQueryError> {
    let (mut without, mut with) = (0, levels::LOWEST);
    let mut found = match attempt(problem, joins, water, with, source, halted)? {
        Ok(Some(found)) => found,
        other => return Ok(other),
    };
    while with - without > 1 {
        let level = u8::midpoint(without, with);
        match attempt(problem, joins, water, level, source, halted)? {
            Ok(Some(route)) => (found, with) = (route, level),
            Ok(None) => without = level,
            // What was found is checked, and is the best there was time for.
            Err(NoRoute::OutOfTime) => {
                if let Solved::Route { cut_short, .. } = &mut found {
                    *cut_short = true;
                }
                break;
            }
            Err(why) => return Ok(Err(why)),
        }
    }
    Ok(Ok(Some(found)))
}

/// What blocks a boat that is at the place, going towards `to`.
fn at_end(
    problem: &Problem,
    place: Position,
    to: Position,
    sailed: f64,
    source: &dyn Source,
) -> Result<Vec<Finding>, ChartQueryError> {
    // Which way the boat leaves or comes in is the route's to find, so what depends on the course
    // there is not asked.
    let course = rhumb_line::inverse(place, to).course;
    let next = rhumb_line::direct(place, course, Distance::from_metres(1.0)).unwrap_or(place);
    let found = |level| -> Result<Vec<Finding>, ChartQueryError> {
        let limits = problem.limits_at(place, sailed, level);
        let check = check_legs_within(&points_of(&[place, next]), &|_| limits, source)?;
        Ok(check
            .findings
            .into_iter()
            .filter(|f| f.kind.blocks() && f.kind != FindingKind::AgainstLane)
            .collect())
    };
    // The end may be in close quarters, where less is kept.
    let passage = found(levels::MINIMUM)?;
    if passage.is_empty() {
        return Ok(passage);
    }
    if found(levels::CLOSE)?.is_empty() {
        return Ok(Vec::new());
    }
    // Or in a berth that even they do not keep.
    let mut barred = found(levels::LOWEST)?;
    barred.retain(|finding| !given_up(finding));
    Ok(barred)
}

/// The box of the start and the goal, widened; none when they do not fit in [`SPAN`].
pub(crate) fn area(start: Position, goal: Position, times: f64) -> Option<Area> {
    area_within(start, goal, times, SPAN)
}

/// [`area`] for a box of up to `span` degrees each way.
pub(crate) fn area_within(start: Position, goal: Position, times: f64, span: f64) -> Option<Area> {
    let (one, other) = (start.latitude_degrees(), goal.latitude_degrees());
    let east = goal.longitude_degrees() - start.longitude_degrees();
    let east = east - 360.0 * (east / 360.0).round();
    let (south, north) = (one.min(other), one.max(other));
    let west = start.longitude_degrees() + east.min(0.0);
    let (high, wide) = (north - south, east.abs());
    if high > span || wide > span {
        return None;
    }
    let beyond = (length(start, goal) / 4.0).max(LEAST_BEYOND) * times / DEGREE;
    let across = beyond / f64::midpoint(south, north).to_radians().cos().max(0.1);
    // A hair less than the widest, so that rounding does not put the area over it.
    let widest = span - 1e-6;
    let up = beyond.min((widest - high) / 2.0).max(0.0);
    let out = across.min((widest - wide) / 2.0).max(0.0);
    let turned = |longitude: f64| longitude - 360.0 * (longitude / 360.0).round();
    Some(Area {
        south: (south - up).max(-89.9),
        north: (north + up).min(89.9),
        west: turned(west - out),
        east: turned(west + wide + out),
    })
}

/// `area` widened to hold `through` with [`LEAST_BEYOND`] about it, or as it is where that would
/// make it wider than [`SPAN`].
fn holding(area: Area, through: &[Position], times: f64) -> Area {
    let turned = |longitude: f64| longitude - 360.0 * (longitude / 360.0).round();
    let mut held = area;
    let mut wide = (area.east - area.west).rem_euclid(360.0);
    let up = LEAST_BEYOND * times / DEGREE;
    for place in through {
        let latitude = place.latitude_degrees();
        let across = up / latitude.to_radians().cos().max(0.1);
        held.south = held.south.min(latitude - up).max(-89.9);
        held.north = held.north.max(latitude + up).min(89.9);
        // East of the west side, going east.
        let east = turned(place.longitude_degrees() - held.west);
        let west_of = (across - east).max(0.0);
        let east_of = (east + across - wide).max(0.0);
        held.west = turned(held.west - west_of);
        wide += west_of + east_of;
        held.east = turned(held.west + wide);
    }
    if held.north - held.south > SPAN || wide > SPAN {
        return area;
    }
    held
}

/// Finds a route.
///
/// # Errors
///
/// The limits or the timing are not allowed, or the source cannot be read.
pub fn solve(
    problem: &Problem,
    source: &dyn Source,
    kept: &Kept,
    halted: &Halted<'_>,
) -> Result<Solved, ChartQueryError> {
    solve_walled(problem, &Walls::default(), source, kept, halted)
}

/// [`solve`], looking also where the way through `through` goes, which may be further out than
/// the two ends alone would have the router look (SPEC-0233).
pub(crate) fn solve_through(
    problem: &Problem,
    through: &[Position],
    source: &dyn Source,
    kept: &Kept,
    halted: &Halted<'_>,
) -> Result<Solved, ChartQueryError> {
    search(problem, through, &Walls::default(), source, kept, halted)
}

/// [`solve`] with no leg across what `walls` closes.
pub(crate) fn solve_walled(
    problem: &Problem,
    walls: &Walls,
    source: &dyn Source,
    kept: &Kept,
    halted: &Halted<'_>,
) -> Result<Solved, ChartQueryError> {
    search(problem, &[], walls, source, kept, halted)
}

fn search(
    problem: &Problem,
    through: &[Position],
    walls: &Walls,
    source: &dyn Source,
    kept: &Kept,
    halted: &Halted<'_>,
) -> Result<Solved, ChartQueryError> {
    let Problem { start, goal, .. } = *problem;
    let direct = length(start, goal);
    if area(start, goal, 1.0).is_none() {
        return Ok(Solved::NoRoute(NoRoute::TooFar));
    }
    // Whether the timing and the limits are allowed at all, before anything is built.
    let line = points_of(&[start, goal]);
    if timing::legs(&line, &problem.timing, problem.night_begins).is_none() {
        return Err(ChartQueryError::BadRequest);
    }
    let (from_start, from_goal) = match problem.clock() {
        Some((_, _, true)) => (direct, 0.0),
        _ => (0.0, direct),
    };
    if let Err(why) = go_on(halted)? {
        return Ok(Solved::NoRoute(why));
    }
    // An end that only land or a structure bars is joined to the water near it.
    let found = [
        at_end(problem, start, goal, from_start, source)?,
        at_end(problem, goal, start, from_goal, source)?,
    ];
    // As the ends were judged: with the margins given up.
    let at_start_limits = problem.limits_at(start, from_start, levels::LOWEST);
    let at_goal_limits = problem.limits_at(goal, from_goal, levels::LOWEST);
    let barred = |end: usize, found: Vec<Finding>| {
        let limits = if end == 0 {
            at_start_limits
        } else {
            at_goal_limits
        };
        let found = found.into_iter().map(|one| binding(one, &limits)).collect();
        Solved::NoRoute(match end {
            0 => NoRoute::StartNotClear(found),
            _ => NoRoute::GoalNotClear(found),
        })
    };
    for (end, found) in found.iter().enumerate() {
        if !found.iter().all(on_it) {
            return Ok(barred(end, found.clone()));
        }
    }
    let mut on_water = *problem;
    let mut joins: Joins = [None; 2];
    let [at_start, at_goal] = &found;
    if !at_start.is_empty() {
        match water_near(problem, start, goal, from_start, source)? {
            Some(at) => (on_water.start, joins[0]) = (at, Some(start)),
            None => return Ok(barred(0, at_start.clone())),
        }
    }
    if !at_goal.is_empty() {
        match water_near(problem, goal, start, from_goal, source)? {
            Some(at) => (on_water.goal, joins[1]) = (at, Some(goal)),
            None => return Ok(barred(1, at_goal.clone())),
        }
    }
    let mut searched = false;
    let mut largest = None;
    for times in [1.0, 2.0] {
        let Some(area) = area(start, goal, times) else {
            break;
        };
        let area = holding(area, through, times);
        // The same by day and at night: the profile states it once.
        let heeded = water::Heeded {
            traffic: on_water.night.traffic_rules,
            avoid_channels: on_water.night.avoid_ship_channels,
            scheme_distance: on_water.night.scheme_distance,
            turbulence: on_water.night.turbulence_detour > 0.0,
        };
        let read = Water::read(&area, source, kept, heeded, halted)?;
        if let Err(why) = go_on(halted)? {
            return Ok(Solved::NoRoute(why));
        }
        let mut water = match read {
            Ok(water) => water,
            // The smaller area was searched and held no way.
            Err(_) if searched => break,
            Err(why) => return Ok(Solved::NoRoute(why)),
        };
        water.walls = walls.clone();
        water.ends = [on_water.start, on_water.goal]
            .map(chart::pieces::Point::new)
            .to_vec();
        match attempt(&on_water, joins, &mut water, 0, source, halted)? {
            Ok(Some(found)) => return Ok(found),
            Ok(None) => {}
            Err(why @ NoRoute::OutOfTime) => return Ok(Solved::NoRoute(why)),
            Err(_) if searched => break,
            Err(why) => return Ok(Solved::NoRoute(why)),
        }
        (searched, largest) = (true, Some(water));
    }
    // No way keeps what is wanted, however long.
    let mut closing = Vec::new();
    if let Some(mut water) = largest {
        match lower(&on_water, joins, &mut water, source, halted)? {
            Ok(Some(found)) => return Ok(found),
            Ok(None) => {}
            Err(why) => return Ok(Solved::NoRoute(why)),
        }
        if let Some((leg, sailed)) = water.stopped.get() {
            closing = closed_by(&on_water, leg, sailed, source)?;
        }
    }
    Ok(Solved::NoRoute(NoRoute::NoWay(closing)))
}

/// The first thing that the straight leg comes to which not even a berth lets by, from the place
/// where a search stopped towards the end it looked for.
fn closed_by(
    problem: &Problem,
    [from, to]: [Position; 2],
    sailed: f64,
    source: &dyn Source,
) -> Result<Vec<Binding>, ChartQueryError> {
    // With an arrival the search goes back from the goal, and the boat sails the other way.
    let back = problem.clock().is_some_and(|(.., arriving)| arriving);
    let line = if back { [to, from] } else { [from, to] };
    let limits = problem.limits_at(from, sailed, levels::LOWEST);
    let mut found = check_legs_within(&points_of(&line), &|_| limits, source)?.findings;
    // The search keeps off separation zones and lines, which the check only notes.
    let zone = |finding: &Finding| finding.kind == FindingKind::TrafficZone;
    found.retain(|finding| finding.kind.blocks() || zone(finding));
    let out = |finding: &Finding| {
        let along = finding.along.metres();
        if back { -along } else { along }
    };
    // What a berth gives up is named only where there is nothing else.
    Ok(found
        .into_iter()
        .min_by(|a, b| {
            zone(a)
                .cmp(&zone(b))
                .then_with(|| given_up(a).cmp(&given_up(b)))
                .then_with(|| out(a).total_cmp(&out(b)))
        })
        .into_iter()
        .map(|found| binding(found, &limits))
        .collect())
}

/// The finding with the limit of `limits` that it is against.
fn binding(found: Finding, limits: &CheckLimits) -> Binding {
    let clearance = |from, metres| Limit::Clearance {
        from,
        metres,
        beam: limits.beam,
    };
    let limit = match found.kind {
        FindingKind::Shallow { .. } | FindingKind::UnknownDepth | FindingKind::Unsurveyed => {
            Some(Limit::Depth {
                draft: limits.draft,
                under_keel: limits.under_keel,
            })
        }
        FindingKind::OverheadTooLow { .. } => Some(Limit::Overhead {
            air_draft: limits.air_draft,
            overhead: limits.overhead,
        }),
        FindingKind::Land => Some(clearance(Clearance::Land, limits.land)),
        FindingKind::Structure => Some(clearance(Clearance::Structures, limits.structures)),
        FindingKind::Mark => Some(clearance(
            Clearance::Marks,
            limits.lit_marks.max(limits.unlit_marks),
        )),
        FindingKind::EntryProhibited => Some(Limit::Entry),
        FindingKind::AgainstLane => Some(Limit::Lane),
        FindingKind::TrafficZone => Some(Limit::Separation),
        _ => None,
    };
    Binding { found, limit }
}
