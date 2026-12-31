//! A race course sailed as a chain of searches (SPEC-0231): each element becomes places that the
//! route goes through, with barriers that keep it to the required side.

use chart::pieces::Point;
use chart::plane::{Plane, Xy};
use engine_api::{
    ChartQueryError, CheckPoint, CourseElement, LegSet, NoRoute, RaceCourse, RoundingSide,
    RouteTiming,
};
use geodesy::{Distance, Position};

use crate::check::Source;
use crate::long::solve_long;
use crate::router::walls::Walls;
use crate::router::{Halted, Kept, Problem, Solved, length, solve_walled};
use crate::sets;

#[cfg(test)]
mod tests;

/// The most elements and areas of a course, and corners of an area.
const MOST: usize = 100;

/// A position of the course is kept off by an area this much wider than the clearance: the
/// corners of the sixteen-sided area about a circle of the clearance.
const AROUND: f64 = 1.02;

/// The places of a rounding are this far from the mark, as a part of the clearance: a straight
/// leg between two places an eighth of a turn apart stays outside the area about the mark.
const ROUNDING: f64 = 1.2;

/// The most turned through between two places of a rounding, in degrees.
const STEP: f64 = 45.0;

/// The most turned through towards the required side that is a rounding; more is a mark passed
/// while turning the other way.
const ROUNDED: f64 = 225.0;

/// The part of the way to the places before and after that a mark's barrier ray reaches.
const RAY: f64 = 0.9;

/// How far off a corner of a keep-out area a place to go round it is, in metres.
const OFF_CORNER: f64 = 20.0;

/// Where an element was, for the elements before and after it.
fn middle(element: &CourseElement) -> Position {
    match element {
        CourseElement::Mark { at, .. } => *at,
        CourseElement::Line { ends: [a, b], .. } => {
            let plane = Plane::at(*a);
            let to = plane.xy(Point::new(*b));
            placed(&plane, to.x / 2.0, to.y / 2.0).unwrap_or(*a)
        }
    }
}

fn xy(plane: &Plane, at: Position) -> Xy {
    plane.xy(Point::new(at))
}

fn placed(plane: &Plane, x: f64, y: f64) -> Option<Position> {
    let (longitude, latitude) = plane.point(Xy { x, y }).degrees();
    Position::from_degrees(latitude, longitude).ok()
}

/// The place at a distance and a true bearing in degrees.
fn towards(from: Position, bearing: f64, metres: f64) -> Position {
    let (east, north) = bearing.to_radians().sin_cos();
    placed(&Plane::at(from), metres * east, metres * north).unwrap_or(from)
}

/// The true bearing in degrees from one place to another near it.
fn bearing(from: Position, to: Position) -> f64 {
    let to = xy(&Plane::at(from), to);
    to.x.atan2(to.y).to_degrees()
}

/// The turn from one bearing to another, in (-180, 180].
fn turn(from: f64, to: f64) -> f64 {
    let turned = (to - from).rem_euclid(360.0);
    if turned > 180.0 {
        turned - 360.0
    } else {
        turned
    }
}

/// The part of the route that sails one element: its places, what is closed while it is next,
/// and what is checked of it.
struct Element {
    /// The places to go through, in order.
    places: Vec<Position>,
    /// What is closed on the way to each of them and on the way from the last.
    rays: Vec<[Position; 2]>,
    /// The line itself, closed on the way to the first place and from the last.
    line: Option<[Position; 2]>,
}

/// The places and barriers of a mark, coming from `before` and going on to `after`.
fn mark(
    at: Position,
    leave: RoundingSide,
    before: Position,
    after: Position,
    clearance: f64,
) -> Element {
    // Anticlockwise, seen from above, is a falling bearing.
    let sign = match leave {
        RoundingSide::Port => 1.0,
        RoundingSide::Starboard => -1.0,
    };
    let into = bearing(before, at);
    let out = bearing(at, after);
    let sweep = (sign * (into - out)).rem_euclid(360.0);
    let (first, sweep) = if sweep <= ROUNDED {
        (into + sign * 90.0, sweep)
    } else {
        (into + turn(into, out) / 2.0 + sign * 90.0, 0.0)
    };
    let steps = (sweep / STEP).ceil() as u32;
    let places = (0..=steps)
        .map(|step| {
            let turned = if steps == 0 {
                0.0
            } else {
                sweep * f64::from(step) / f64::from(steps)
            };
            towards(at, first - sign * turned, ROUNDING * clearance)
        })
        .collect();
    let barred = first - sign * sweep / 2.0 + 180.0;
    let reach = RAY * length(before, at).min(length(at, after));
    Element {
        places,
        // Turned through more than half, the leg in and the leg out cross, and a ray between
        // them would close one. `swept` then tells the side.
        rays: (sweep <= 180.0)
            .then(|| [at, towards(at, barred, reach)])
            .into_iter()
            .collect(),
        line: None,
    }
}

/// The places and barriers of a line.
fn line(
    ends: [Position; 2],
    toward: Option<f64>,
    before: Position,
    after: Position,
    clearance: f64,
) -> Result<Element, ChartQueryError> {
    let [a, b] = ends;
    let plane = Plane::at(a);
    let (b_xy, from, to) = (xy(&plane, b), xy(&plane, before), xy(&plane, after));
    let wide = b_xy.x.hypot(b_xy.y);
    if wide < 1.0 {
        return Err(ChartQueryError::BadRequest);
    }
    let along = Xy {
        x: b_xy.x / wide,
        y: b_xy.y / wide,
    };
    let normal = Xy {
        x: -along.y,
        y: along.x,
    };
    let dot = |one: Xy, other: Xy| one.x * other.x + one.y * other.y;
    // Which way it is crossed: as told, or away from where it is come to.
    let sense = match toward {
        Some(toward) => {
            let (east, north) = toward.sin_cos();
            let with = dot(normal, Xy { x: east, y: north });
            if !toward.is_finite() || with.abs() < 0.1 {
                return Err(ChartQueryError::BadRequest);
            }
            with.signum()
        }
        None => -dot(normal, from).signum(),
    };
    // Where the straight way from before to after comes to the line, kept off its ends.
    let (near, far) = (dot(normal, from), dot(normal, to));
    let part = if (near - far).abs() > f64::EPSILON {
        (near / (near - far)).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let crossing = dot(along, from) + (dot(along, to) - dot(along, from)) * part;
    let margin = ROUNDING * clearance;
    let crossing = if wide > 2.0 * margin {
        crossing.clamp(margin, wide - margin)
    } else {
        wide / 2.0
    };
    let on_side = |side: f64| {
        let step = side * sense * margin;
        placed(
            &plane,
            along.x * crossing + normal.x * step,
            along.y * crossing + normal.y * step,
        )
        .ok_or(ChartQueryError::BadRequest)
    };
    Ok(Element {
        places: vec![on_side(-1.0)?, on_side(1.0)?],
        rays: Vec::new(),
        line: Some(ends),
    })
}

/// The positions of the course that are kept off.
fn positions(course: &RaceCourse) -> impl Iterator<Item = Position> + '_ {
    course.elements.iter().flat_map(|element| match element {
        CourseElement::Mark { at, .. } => vec![*at],
        CourseElement::Line { ends, .. } => ends.to_vec(),
    })
}

/// What is closed to every search of the course, and the places that go round it.
fn standing(course: &RaceCourse, clearance: f64) -> Walls {
    let mut walls = Walls::default();
    for at in positions(course) {
        let around = |radius: f64| {
            (0..16u32).map(move |corner| towards(at, 22.5 * f64::from(corner), radius))
        };
        walls.areas.push(around(AROUND * clearance).collect());
        walls.places.extend(around(ROUNDING * clearance));
    }
    for area in &course.keep_out {
        let count = area.len();
        for (index, &corner) in area.iter().enumerate() {
            let before = area.get((index + count - 1) % count).copied();
            let after = area.get((index + 1) % count).copied();
            // Off the corner, away from between its two sides; in a hollow this is inside and
            // is not used by any leg.
            let from_before = bearing(before.unwrap_or(corner), corner);
            let from_after = bearing(after.unwrap_or(corner), corner);
            let away = from_before + turn(from_before, from_after) / 2.0;
            walls.places.push(towards(corner, away, OFF_CORNER));
        }
        walls.areas.push(area.clone());
    }
    walls
}

/// One search of the chain.
struct Stretch {
    from: Position,
    to: Position,
    /// What is closed to it beyond what is closed to all.
    closed: Vec<[Position; 2]>,
}

/// The searches that sail the course, and for each mark the places of the chain that its
/// rounding is measured between.
struct Chain {
    stretches: Vec<Stretch>,
    rounded: Vec<Rounded>,
}

/// A mark, its side, and the first and last stretches that its rounding is measured over.
type Rounded = (Position, RoundingSide, [usize; 2]);

fn chain(problem: &Problem, course: &RaceCourse, clearance: f64) -> Result<Chain, ChartQueryError> {
    let elements = &course.elements;
    let mut at = problem.start;
    // What is closed on the way on from the last element.
    let mut leaving: Vec<[Position; 2]> = Vec::new();
    let mut stretches: Vec<Stretch> = Vec::new();
    let mut rounded = Vec::new();
    for (index, element) in elements.iter().enumerate() {
        let here = middle(element);
        let after = elements
            .iter()
            .skip(index + 1)
            .map(middle)
            .find(|&next| length(here, next) > 1.0)
            .unwrap_or(problem.goal);
        let sailed = match *element {
            CourseElement::Mark { at: mark_at, leave } => {
                mark(mark_at, leave, at, after, clearance)
            }
            CourseElement::Line { ends, toward } => line(ends, toward, at, after, clearance)?,
        };
        let first = stretches.len();
        let line_last = sailed.places.len() - 1;
        for (number, &to) in sailed.places.iter().enumerate() {
            let mut closed = sailed.rays.clone();
            if number == 0 {
                closed.append(&mut leaving);
                closed.extend(sailed.line);
            }
            stretches.push(Stretch {
                from: at,
                to,
                closed,
            });
            at = to;
            if number == line_last {
                leaving = sailed.rays.clone();
                leaving.extend(sailed.line);
            }
        }
        if let CourseElement::Mark { at: mark_at, leave } = *element {
            // From where it is come from to where the next search ends.
            rounded.push((mark_at, leave, [first, stretches.len()]));
        }
    }
    stretches.push(Stretch {
        from: at,
        to: problem.goal,
        closed: leaving,
    });
    Ok(Chain { stretches, rounded })
}

/// Whether the line goes round the mark on the required side: the angle that it sweeps about the
/// mark turns that way.
fn swept(line: &[Position], mark: Position, leave: RoundingSide) -> bool {
    let turned: f64 = line
        .windows(2)
        .filter_map(|pair| match pair {
            &[from, to] => Some(turn(bearing(mark, from), bearing(mark, to))),
            _ => None,
        })
        .sum();
    match leave {
        RoundingSide::Port => turned < -0.1,
        RoundingSide::Starboard => turned > 0.1,
    }
}

fn check_course(course: &RaceCourse) -> Result<(), ChartQueryError> {
    let too_many = course.elements.len() + course.keep_out.len() > MOST;
    let wrong = |area: &Vec<Position>| !(3..=MOST).contains(&area.len());
    if too_many || course.keep_out.iter().any(wrong) {
        return Err(ChartQueryError::BadRequest);
    }
    Ok(())
}

fn no_way() -> Solved {
    Solved::NoRoute(NoRoute::NoWay(Vec::new()))
}

/// [`solve_long`], with the race course sailed on the way, keeping `clearance` metres from its
/// positions.
///
/// # Errors
///
/// As [`solve_long`], and a course that cannot be one: see SPEC-0231.
pub fn solve_course(
    problem: &Problem,
    course: &RaceCourse,
    clearance: f64,
    source: &dyn Source,
    kept: &Kept,
    halted: &Halted<'_>,
) -> Result<Solved, ChartQueryError> {
    check_course(course)?;
    if course.elements.is_empty() && course.keep_out.is_empty() {
        return solve_long(problem, source, kept, halted);
    }
    let Chain {
        mut stretches,
        rounded,
    } = chain(problem, course, clearance)?;
    let walls = standing(course, clearance);
    // With an arrival the last stretch is the one whose time is known.
    let back = matches!(problem.timing, RouteTiming::Arriving { .. });
    if back {
        stretches.reverse();
    }
    let mut parts = Vec::with_capacity(stretches.len());
    let mut sailed = 0.0;
    let mut cut_short = false;
    for stretch in &stretches {
        let timing = timed(problem.timing, sailed);
        let wanted = Problem {
            start: stretch.from,
            goal: stretch.to,
            timing,
            ..*problem
        };
        let mut closed = walls.clone();
        closed.lines.extend_from_slice(&stretch.closed);
        match solve_walled(&wanted, &closed, source, kept, halted)? {
            Solved::NoRoute(why) => return Ok(Solved::NoRoute(why)),
            Solved::Route {
                points,
                length,
                cut_short: short,
                ..
            } => {
                sailed += length.metres();
                cut_short |= short;
                parts.push(points);
            }
        }
    }
    if back {
        parts.reverse();
    }
    joined(problem, &parts, &rounded, &walls, cut_short, source)
}

/// The timing of a stretch that is `sailed` metres from the end whose time is stated.
pub(crate) fn timed(timing: RouteTiming, sailed: f64) -> RouteTiming {
    let later = |speed: f64| (sailed / speed * 1000.0).round() as i64;
    match timing {
        RouteTiming::Any => RouteTiming::Any,
        RouteTiming::Departing { at, speed } => RouteTiming::Departing {
            at: at.saturating_add(later(speed)),
            speed,
        },
        RouteTiming::Arriving { at, speed } => RouteTiming::Arriving {
            at: at.saturating_sub(later(speed)),
            speed,
        },
    }
}

/// Whether the route, whose parts begin at `joins` in it, stays out of the areas and rounds each
/// mark on its side.
fn keeps_course(line: &[Position], joins: &[usize], rounded: &[Rounded], areas: &Walls) -> bool {
    let entered = line.windows(2).any(|pair| match pair {
        &[from, to] => areas.bars(from, to),
        _ => false,
    });
    let rounds = |&(mark, leave, [first, last]): &Rounded| {
        let ends = joins.get(first).zip(joins.get(last + 1));
        ends.and_then(|(&first, &last)| line.get(first..=last))
            .is_some_and(|part| swept(part, mark, leave))
    };
    !entered && rounded.iter().all(rounds)
}

/// Whether a leg is in close quarters farther than `reach` from the route's ends.
pub(crate) fn close_away(points: &[CheckPoint], ends: [Position; 2], reach: f64) -> bool {
    let near = |position: Position| ends.iter().any(|&end| length(end, position) <= reach);
    points.windows(2).any(|pair| match pair {
        [from, to] => {
            to.set == Some(LegSet::CloseQuarters) && !(near(from.position) && near(to.position))
        }
        _ => false,
    })
}

/// The parts as one route, judged as one line; none where it does not keep the course, or keeps
/// less at a place of the course than it may only at the ends.
fn joined(
    problem: &Problem,
    parts: &[Vec<CheckPoint>],
    rounded: &[Rounded],
    walls: &Walls,
    cut_short: bool,
    source: &dyn Source,
) -> Result<Solved, ChartQueryError> {
    let mut points: Vec<CheckPoint> = Vec::new();
    // Where in `points` each part begins, and where the last ends.
    let mut joins = vec![0];
    for part in parts {
        let skipped = usize::from(!points.is_empty());
        points.extend(part.iter().skip(skipped).copied());
        joins.push(points.len().saturating_sub(1));
    }
    let line: Vec<Position> = points.iter().map(|point| point.position).collect();
    let areas = Walls {
        areas: walls.areas.clone(),
        ..Walls::default()
    };
    if !keeps_course(&line, &joins, rounded, &areas) {
        return Ok(no_way());
    }
    let judged = sets::judge(&points, &problem.margins(), &problem.timing, source)?;
    // Close quarters that a search took about a place of the course are not there for the whole
    // route, which `judge` then finds blocked.
    let reach = problem.close.length + crate::router::JOIN_METRES;
    if close_away(&points, [problem.start, problem.goal], reach) {
        return Ok(no_way());
    }
    let total = line
        .windows(2)
        .filter_map(|pair| match pair {
            &[from, to] => Some(length(from, to)),
            _ => None,
        })
        .sum();
    Ok(Solved::Route {
        points,
        length: Distance::from_metres(total),
        legs: judged.legs,
        check: judged.check,
        warnings: judged.warnings,
        cut_short,
    })
}
