//! A passage too long to index whole (SPEC-0233): a coarse pass picks places on the way, and the
//! router solves the passage piece by piece.

use chart::coarse::Coarse;
use engine_api::{Area, ChartQueryError, CheckPoint, LegMethod, LegSet, NoRoute, RouteTiming};
use geodesy::{Distance, Position, rhumb_line};

use crate::check::Source;
use crate::race::{close_away, timed};
use crate::router::{
    Halt, Halted, JOIN_METRES, Kept, Problem, Solved, area_within, length, points_of, solve,
    solve_through,
};
use crate::{sets, timing};

#[cfg(test)]
mod tests;

/// How long a piece is, in metres of the coarse way, and the side of a coarse square.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sizes {
    pub(crate) piece: f64,
    pub(crate) square: f64,
}

const SIZES: Sizes = Sizes {
    piece: 37_040.0,
    square: 200.0,
};

/// The widest passage that is sailed in pieces, in degrees each way.
const WIDEST: f64 = 10.0;

/// The side of a tile that the coarse grid reads at a time, in degrees.
const TILE: f64 = 0.25;

/// The part of a piece that the next one sails again, so that the route is not bent through the
/// place that the coarse pass picked.
const AGAIN: f64 = 0.05;

/// The most times that a piece finds no way before the passage is given up.
const TRIES: usize = 16;

/// [`solve`], and where the area holds more than one index takes, or is wider, the passage in
/// pieces.
///
/// # Errors
///
/// As [`solve`].
pub fn solve_long(
    problem: &Problem,
    source: &dyn Source,
    kept: &Kept,
    halted: &Halted<'_>,
) -> Result<Solved, ChartQueryError> {
    match solve(problem, source, kept, halted)? {
        Solved::NoRoute(NoRoute::TooMuch | NoRoute::TooFar) => {
            in_pieces(problem, SIZES, source, halted)
        }
        solved => Ok(solved),
    }
}

/// The coarse grid of the area, read a tile at a time.
pub(crate) fn coarse(
    problem: &Problem,
    whole: &Area,
    square: f64,
    source: &dyn Source,
    halted: &Halted<'_>,
) -> Result<Result<Coarse, NoRoute>, ChartQueryError> {
    let Some(mut grid) = Coarse::new(whole, square.max(Coarse::finest(whole))) else {
        return Ok(Err(NoRoute::TooMuch));
    };
    let need = problem.day.draft + problem.minimum.under_keel.min(problem.day.under_keel);
    for tile in tiles(whole) {
        match halted() {
            Some(Halt::OutOfTime) => return Ok(Err(NoRoute::OutOfTime)),
            Some(Halt::Stopped) => return Err(ChartQueryError::Stopped),
            None => {}
        }
        source.near(&tile, &mut |features, cells| {
            grid.add(features, cells, need);
        })?;
    }
    Ok(Ok(grid))
}

/// The area in tiles of at most [`TILE`] degrees each way, west to east and south to north.
fn tiles(whole: &Area) -> Vec<Area> {
    let wide = (whole.east - whole.west).rem_euclid(360.0);
    let turned = |longitude: f64| longitude - 360.0 * (longitude / 360.0).round();
    let rows = ((whole.north - whole.south) / TILE).ceil() as u32;
    let columns = (wide / TILE).ceil() as u32;
    (0..rows)
        .flat_map(|row| (0..columns).map(move |column| (row, column)))
        .map(|(row, column)| {
            let south = whole.south + f64::from(row) * TILE;
            let west = f64::from(column) * TILE;
            Area {
                south,
                north: (south + TILE).min(whole.north),
                west: turned(whole.west + west),
                east: turned(whole.west + (west + TILE).min(wide)),
            }
        })
        .collect()
}

/// The places of the way about `piece` metres along it, and how long the way is.
fn about(way: &[Position], piece: f64) -> (Vec<Position>, f64) {
    let mut sailed = 0.0;
    let mut near = Vec::new();
    let mut before = None;
    for &place in way {
        sailed += before.map_or(0.0, |from| length(from, place));
        before = Some(place);
        if (0.9 * piece..=1.1 * piece).contains(&sailed) {
            near.push(place);
        }
    }
    (near, sailed)
}

/// The way as far as `to`, or all of it where `to` is not on it.
fn up_to(way: &[Position], to: Position) -> &[Position] {
    let end = way.iter().position(|&place| place == to);
    end.and_then(|end| way.get(..=end)).unwrap_or(way)
}

/// The place about `piece` metres along the way that has the most room, or none where the way is
/// hardly longer than a piece.
fn via(way: &[Position], piece: f64, grid: &Coarse) -> Option<Position> {
    let (near, long) = about(way, piece);
    if long <= 1.25 * piece {
        return None;
    }
    near.into_iter().max_by_key(|&place| grid.room(place))
}

/// How many squares about a failed join are closed at the given try, or none where the failure is
/// the answer: what bars a true end of the passage, or the tries are used up.
fn closing(why: &NoRoute, true_start: bool, true_goal: bool, tries: usize) -> Option<isize> {
    let at_an_end = match why {
        NoRoute::StartNotClear(_) => true_start,
        NoRoute::GoalNotClear(_) => true_goal,
        _ => false,
    };
    // Wider each time: what was taken for a way may be a long thin barrier.
    (!at_an_end && tries <= TRIES).then(|| 1 << (tries / 2).min(4))
}

/// A leg of the route and the set it was searched under.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sailed {
    from: Position,
    to: Position,
    set: Option<LegSet>,
}

fn metres(legs: &[Sailed]) -> f64 {
    legs.iter().map(|leg| length(leg.from, leg.to)).sum()
}

/// Takes `short` metres off the end of a piece that the next one sails again: its last legs, or
/// its first where it is sailed back from the goal.
fn shorten(legs: &mut Vec<Sailed>, short: f64, back: bool) {
    let mut left = short;
    if back {
        legs.reverse();
    }
    while let Some(mut leg) = legs.pop() {
        let long = length(leg.from, leg.to);
        if long > left {
            let course = rhumb_line::inverse(leg.from, leg.to).course;
            let along =
                |metres| rhumb_line::direct(leg.from, course, Distance::from_metres(metres)).ok();
            if back {
                leg.from = along(left).unwrap_or(leg.from);
            } else {
                leg.to = along(long - left).unwrap_or(leg.to);
            }
            legs.push(leg);
            break;
        }
        left -= long;
    }
    if back {
        legs.reverse();
    }
}

/// Where a piece that found no way is closed on the coarse grid.
fn blocked(why: &NoRoute, way: &[Position], to: Position, piece: f64) -> Option<Position> {
    let found = match why {
        NoRoute::NoWay(found) => found.first().map(|binding| binding.found.position),
        NoRoute::StartNotClear(_) | NoRoute::GoalNotClear(_) => Some(to),
        _ => return None,
    };
    let mut sailed = 0.0;
    let middle = way.windows(2).find_map(|pair| {
        let &[from, to] = pair else { return None };
        sailed += length(from, to);
        (sailed >= piece / 2.0).then_some(to)
    });
    found.or(middle).or(Some(to))
}

/// The passage sailed piece by piece; from the goal back where the time of arrival is stated.
pub(crate) fn in_pieces(
    problem: &Problem,
    sizes: Sizes,
    source: &dyn Source,
    halted: &Halted<'_>,
) -> Result<Solved, ChartQueryError> {
    let Some(whole) = area_within(problem.start, problem.goal, 2.0, WIDEST) else {
        return Ok(Solved::NoRoute(NoRoute::TooFar));
    };
    // A width past one index is answered before the timing is looked at, so look at it here.
    let line = points_of(&[problem.start, problem.goal]);
    if timing::legs(&line, &problem.timing, problem.night_begins).is_none() {
        return Err(ChartQueryError::BadRequest);
    }
    let mut grid = match coarse(problem, &whole, sizes.square, source, halted)? {
        Ok(grid) => grid,
        Err(why) => return Ok(Solved::NoRoute(why)),
    };
    let back = matches!(problem.timing, RouteTiming::Arriving { .. });
    let (first, last) = if back {
        (problem.goal, problem.start)
    } else {
        (problem.start, problem.goal)
    };
    // In the order sailed.
    let mut line: Vec<Sailed> = Vec::new();
    let (mut at, mut sailed, mut tries, mut cut_short) = (first, 0.0, 0, false);
    loop {
        let Some(way) = grid.way(at, last) else {
            return Ok(Solved::NoRoute(NoRoute::NoWay(Vec::new())));
        };
        let via = via(&way, sizes.piece, &grid);
        let to = via.unwrap_or(last);
        let (start, goal) = if back { (to, at) } else { (at, to) };
        let wanted = Problem {
            start,
            goal,
            timing: timed(problem.timing, sailed),
            ..*problem
        };
        // The piece is looked for where the coarse way to its end goes, however far round that is.
        // Nothing of it is kept when the next is built.
        match solve_through(&wanted, up_to(&way, to), source, &Kept::holding(0), halted)? {
            Solved::NoRoute(why) => {
                tries += 1;
                let around = closing(&why, start == problem.start, goal == problem.goal, tries);
                match (around, blocked(&why, &way, to, sizes.piece)) {
                    (Some(around), Some(place)) => grid.close(place, around),
                    _ => return Ok(Solved::NoRoute(why)),
                }
            }
            Solved::Route {
                points,
                cut_short: short,
                ..
            } => {
                cut_short |= short;
                let mut piece: Vec<Sailed> = points
                    .windows(2)
                    .filter_map(|pair| match pair {
                        [from, to] => Some(Sailed {
                            from: from.position,
                            to: to.position,
                            set: to.set,
                        }),
                        _ => None,
                    })
                    .collect();
                if via.is_some() {
                    shorten(&mut piece, AGAIN * sizes.piece, back);
                }
                sailed += metres(&piece);
                // Where the next piece begins: the end of this one, or with an arrival its start.
                let next = if back {
                    piece.first().map(|leg| leg.from)
                } else {
                    piece.last().map(|leg| leg.to)
                };
                at = next.unwrap_or(at);
                if back {
                    piece.append(&mut line);
                    line = piece;
                } else {
                    line.append(&mut piece);
                }
                if via.is_none() {
                    break;
                }
            }
        }
    }
    joined(problem, &line, cut_short, source)
}

/// The pieces as one route, judged as one line.
fn joined(
    problem: &Problem,
    line: &[Sailed],
    cut_short: bool,
    source: &dyn Source,
) -> Result<Solved, ChartQueryError> {
    let point = |position, set| CheckPoint {
        position,
        method: LegMethod::Rhumb,
        set,
    };
    let start = line.first().map(|leg| point(leg.from, None));
    let points: Vec<CheckPoint> = start
        .into_iter()
        .chain(line.iter().map(|leg| point(leg.to, leg.set)))
        .collect();
    let judged = sets::judge(&points, &problem.margins(), &problem.timing, source)?;
    let reach = problem.close.length + JOIN_METRES;
    if close_away(&points, [problem.start, problem.goal], reach) {
        return Ok(Solved::NoRoute(NoRoute::NoWay(Vec::new())));
    }
    Ok(Solved::Route {
        points,
        length: Distance::from_metres(metres(line)),
        legs: judged.legs,
        check: judged.check,
        warnings: judged.warnings,
        cut_short,
    })
}
