//! The limits of waypoints and routes and what is computed from them (ADR-0032, SPEC-0103). Pure:
//! the types are in `engine-api`, and the `database` crate stores them.

use engine_api::{
    Fit, Invalid, Leg, LegMethod, LegWarning, LibraryError, MAX_FINDINGS, MAX_MARKS, Route, Saved,
    Simplified, Simplify, Track, Waypoint,
};
use geodesy::{Leg as Line, LegKind};

use crate::margins::kind_name;
use crate::simplify::{self, Point};

/// The most characters of a name.
pub const MAX_NAME: usize = 200;
/// The most characters of a note.
pub const MAX_NOTE: usize = 10_000;
/// The most points of a route.
pub const MAX_POINTS: usize = 10_000;

/// Whether XML can carry the text: GPX is how it leaves (SPEC-0103).
fn writable(text: &str) -> bool {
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
    text(&waypoint.note, MAX_NOTE, "note")
}

/// Whether a route may be saved.
///
/// # Errors
///
/// The first field that is outside the limits of SPEC-0103.
pub fn check_route(route: &Route) -> Result<(), Invalid> {
    name(&route.name)?;
    text(&route.note, MAX_NOTE, "note")?;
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
    // Nothing is refused yet: there is no route check (#667).
    let mut all = |_, _| true;
    let (kept, tolerance) = match request.fit {
        Fit::Within(tolerance) => (
            simplify::simplify(&line, tolerance, &keep, marks, &mut all),
            tolerance,
        ),
        // Short enough already: nothing is taken out, not even what lies on the line.
        Fit::AtMost(count) if points.len() <= count => ((0..points.len()).collect(), 0.0),
        Fit::AtMost(count) => match simplify::limit(&line, count, &keep, marks, &mut all) {
            Some(found) => found,
            None => {
                let fewest = simplify::simplify(&line, f64::INFINITY, &keep, marks, &mut all);
                return Err(LibraryError::CannotFit {
                    fewest: fewest.len(),
                });
            }
        },
    };
    Ok(Simplified {
        route: Route {
            name: saved.data.name.clone(),
            note: saved.data.note.clone(),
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
