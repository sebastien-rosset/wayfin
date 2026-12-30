//! The limits of waypoints and routes and what is computed from them (ADR-0032, SPEC-0103). Pure:
//! the types are in `engine-api`, and the `database` crate stores them.

use std::collections::HashSet;

use engine_api::{
    ChartQueryError, CheckedSimplifyError, Fit, Invalid, Leg, LegMethod, LegWarning, LibraryError,
    MAX_FINDINGS, MAX_MARKS, Route, RoutePoint, Saved, Simplified, Simplify, Track, Waypoint,
};
use geodesy::{Leg as Line, LegKind};

use crate::extras;
use crate::margins::kind_name;
use crate::profile::is_id;
use crate::simplify::{self, Point};

/// The most characters of a name.
pub const MAX_NAME: usize = 200;
/// The most characters of a note.
pub const MAX_NOTE: usize = 10_000;
/// The most points of a route.
pub const MAX_POINTS: usize = 10_000;

/// Whether XML can carry the text: GPX is how it leaves (SPEC-0103).
pub(crate) fn writable(text: &str) -> bool {
    text.chars().all(|c| {
        matches!(c, '\t' | '\n' | '\r') || (c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}'))
    })
}

fn text(value: &str, most: usize, field: &'static str) -> Result<(), Invalid> {
    (value.chars().count() <= most && writable(value))
        .then_some(())
        .ok_or(Invalid(field))
}

fn name(value: &str) -> Result<(), Invalid> {
    if value.trim().is_empty() {
        return Err(Invalid("name"));
    }
    text(value, MAX_NAME, "name")
}

fn distance(value: Option<f64>, field: &'static str) -> Result<(), Invalid> {
    value
        .is_none_or(|metres| metres.is_finite() && metres > 0.0)
        .then_some(())
        .ok_or(Invalid(field))
}

/// Whether a waypoint may be saved.
///
/// # Errors
///
/// The first field that is outside the limits of SPEC-0103.
pub fn check_waypoint(waypoint: &Waypoint) -> Result<(), Invalid> {
    name(&waypoint.name)?;
    text(&waypoint.note, MAX_NOTE, "note")?;
    extras::check(&waypoint.extras)?;
    // A waypoint's note is its own.
    text(&waypoint.extras.note, 0, "point note")
}

/// Whether a route may be saved.
///
/// # Errors
///
/// The first field that is outside the limits of SPEC-0103.
pub fn check_route(route: &Route) -> Result<(), Invalid> {
    name(&route.name)?;
    text(&route.note, MAX_NOTE, "note")?;
    extras::check(&route.extras)?;
    if route.profile.as_deref().is_some_and(|id| !is_id(id)) {
        return Err(Invalid("routing profile"));
    }
    // A route has a class, a comment and links, and nothing of a place.
    let of_a_place = &route.extras;
    if of_a_place.elevation.is_some() || of_a_place.time.is_some() {
        return Err(Invalid("elevation or time of a route"));
    }
    text(&of_a_place.symbol, 0, "symbol")?;
    text(&of_a_place.note, 0, "point note")?;
    if route.points.is_empty() || route.points.len() > MAX_POINTS {
        return Err(Invalid("points"));
    }
    if route
        .points
        .first()
        .is_some_and(|p| p.leg != Leg::default() || p.margins.is_some())
    {
        return Err(Invalid("first point's leg"));
    }
    let mut warnings = 0;
    for margins in route.points.iter().filter_map(|p| p.margins.as_ref()) {
        warnings += margins.warnings.len();
        let kept = |w: &LegWarning| {
            kind_name(&w.kind).is_some_and(|(_, value)| value.is_none_or(f64::is_finite))
                && w.distance.metres() >= 0.0
                && w.distance.metres().is_finite()
        };
        if warnings > MAX_FINDINGS || !margins.warnings.iter().all(kept) {
            return Err(Invalid("leg warnings"));
        }
    }
    for point in &route.points {
        text(&point.name, MAX_NAME, "point name")?;
        distance(point.leg.arrival_radius, "arrival radius")?;
        distance(point.leg.cross_track_limit, "cross-track limit")?;
        extras::check(&point.extras)?;
    }
    Ok(())
}

/// The most points of a track.
pub const MAX_TRACK_POINTS: usize = 5_000_000;

/// Whether a track may be saved.
///
/// # Errors
///
/// The first field that is outside the limits of SPEC-0166.
pub fn check_track(track: &Track) -> Result<(), Invalid> {
    check_track_name(&track.name)?;
    let points: usize = track.segments.iter().map(Vec::len).sum();
    if track.segments.is_empty()
        || track.segments.iter().any(Vec::is_empty)
        || points > MAX_TRACK_POINTS
    {
        return Err(Invalid("points"));
    }
    Ok(())
}

/// Whether a track may have this name.
///
/// # Errors
///
/// It is empty or too long.
pub fn check_track_name(text: &str) -> Result<(), Invalid> {
    name(text)
}

/// The route that `saved` is with fewer points, as `request` asks (SPEC-0175).
///
/// # Errors
///
/// A field of the request is not valid, or the route cannot be cut to as few points as asked.
pub fn simplified(saved: &Saved<Route>, request: &Simplify) -> Result<Simplified, LibraryError> {
    simplified_where(saved, request, &mut |_, _| true)
}

/// [`simplified`], with no new leg for which `passes` says no. It is given the points that the leg
/// would replace, its two ends among them.
///
/// `passes` is asked only of the new legs of an answer. Those it refuses are left out and the line
/// is cut again: an answer that passes is then as good as one found by asking of every leg, since
/// nothing better was there even with more legs to choose from.
///
/// # Errors
///
/// As [`simplified`], and what `passes` says.
pub fn simplified_checked(
    saved: &Saved<Route>,
    request: &Simplify,
    passes: &mut dyn FnMut(&[RoutePoint]) -> Result<bool, ChartQueryError>,
) -> Result<Simplified, CheckedSimplifyError> {
    let mut refused: HashSet<(usize, usize)> = HashSet::new();
    let mut passed: HashSet<(usize, usize)> = HashSet::new();
    let mut asked = request.clone();
    // Set once the count cannot be met: the fewest that can is then looked for.
    let mut too_few = false;
    loop {
        let found = simplified_where(saved, &asked, &mut |a, b| !refused.contains(&(a, b)));
        let found = match found {
            Ok(found) => found,
            // Only a count can fail to fit, so this is met once: a tolerance always fits.
            Err(LibraryError::CannotFit { .. }) => {
                too_few = true;
                asked.fit = Fit::Within(f64::INFINITY);
                continue;
            }
            Err(error) => return Err(CheckedSimplifyError::Library(error)),
        };
        let mut blocked = false;
        for pair in found.kept.windows(2) {
            let &[a, b] = pair else { continue };
            if b - a < 2 || passed.contains(&(a, b)) {
                continue;
            }
            let Some(part) = saved.data.points.get(a..=b) else {
                continue;
            };
            if passes(part).map_err(CheckedSimplifyError::Chart)? {
                passed.insert((a, b));
            } else {
                refused.insert((a, b));
                blocked = true;
            }
        }
        if !blocked {
            return if too_few {
                Err(CheckedSimplifyError::Library(LibraryError::CannotFit {
                    fewest: found.kept.len(),
                }))
            } else {
                Ok(found)
            };
        }
    }
}

/// [`simplified`] with no new leg from a point to another that `allowed` refuses.
fn simplified_where(
    saved: &Saved<Route>,
    request: &Simplify,
    allowed: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<Simplified, LibraryError> {
    let points = &saved.data.points;
    let invalid = |field| Err(LibraryError::Invalid(Invalid(field)));
    match request.fit {
        Fit::Within(tolerance) if tolerance.is_nan() || tolerance < 0.0 => {
            return invalid("tolerance");
        }
        Fit::AtMost(0) => return invalid("count"),
        _ => {}
    }
    if request.keep.iter().any(|&i| i >= points.len()) {
        return invalid("keep");
    }
    if request.marks.len() > MAX_MARKS {
        return invalid("marks");
    }
    let mut keep = request.keep.clone();
    if request.keep_named {
        keep.extend(
            (0..points.len())
                .filter(|&i| !points[i].name.is_empty() || points[i].waypoint.is_some()),
        );
    }
    // Where the limit of the leg that ends at a point is not that of the leg that begins there.
    keep.extend(
        (1..points.len().saturating_sub(1))
            .filter(|&i| points[i].leg.cross_track_limit != points[i + 1].leg.cross_track_limit),
    );
    let places: Vec<Point> = points
        .iter()
        .map(|point| Point {
            position: point.position,
            time: None,
        })
        .collect();
    let legs: Vec<LegMethod> = points.iter().skip(1).map(|p| p.leg.method).collect();
    let line = simplify::Line {
        points: &places,
        legs: Some(&legs),
    };
    let marks = &request.marks;
    let (kept, tolerance) = match request.fit {
        Fit::Within(tolerance) => (
            simplify::simplify(&line, tolerance, &keep, marks, allowed),
            tolerance,
        ),
        // Short enough already: nothing is taken out, not even what lies on the line.
        Fit::AtMost(count) if points.len() <= count => ((0..points.len()).collect(), 0.0),
        Fit::AtMost(count) => match simplify::limit(&line, count, &keep, marks, allowed) {
            Some(found) => found,
            None => {
                let fewest = simplify::simplify(&line, f64::INFINITY, &keep, marks, allowed);
                return Err(LibraryError::CannotFit {
                    fewest: fewest.len(),
                });
            }
        },
    };
    Ok(Simplified {
        route: Route {
            profile: saved.data.profile.clone(),
            name: saved.data.name.clone(),
            note: saved.data.note.clone(),
            extras: saved.data.extras.clone(),
            points: kept
                .iter()
                .enumerate()
                .map(|(at, &i)| {
                    let mut point = points[i].clone();
                    // Margins are of the leg they were worked out for, not of one that now runs
                    // past points taken out.
                    if at.checked_sub(1).and_then(|before| kept.get(before))
                        != i.checked_sub(1).as_ref()
                    {
                        point.margins = None;
                    }
                    point
                })
                .collect(),
        },
        revision: saved.revision,
        kept,
        tolerance,
    })
}

/// The length of a route's legs, in metres.
pub fn length(route: &Route) -> f64 {
    route
        .points
        .iter()
        .zip(route.points.iter().skip(1))
        .map(|(from, to)| {
            let kind = match to.leg.method {
                LegMethod::Rhumb => LegKind::RhumbLine,
                LegMethod::GreatCircle => LegKind::Geodesic,
            };
            Line::new(kind, from.position, to.position)
                .length()
                .metres()
        })
        .sum()
}

#[cfg(test)]
mod tests;
