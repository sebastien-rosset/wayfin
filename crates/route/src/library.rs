//! The limits of waypoints and routes and what is computed from them (ADR-0032, SPEC-0103). Pure:
//! the types are in `engine-api`, and the `database` crate stores them.

use engine_api::{
    Invalid, Leg, LegMethod, LibraryError, Route, Saved, Simplified, Simplify, Track, Waypoint,
};
use geodesy::{Leg as Line, LegKind};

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
        .is_some_and(|p| p.leg != Leg::default())
    {
        return Err(Invalid("first point's leg"));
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
    let _ = (saved, request);
    Err(LibraryError::Failed("not done yet".to_owned()))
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
