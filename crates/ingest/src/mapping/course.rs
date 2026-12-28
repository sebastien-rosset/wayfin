//! What a sentence says about the course that its sender is steering (SPEC-0069).
//!
//! [`statement`] turns a sentence into a [`Statement`] for the store; the table of the spec is in the
//! order numbers of its parts. Pure: nothing here reads a clock or keeps anything.

pub(crate) mod memory;

use std::sync::Arc;

use engine_api::CourseReport;
use engine_api::CourseSays;
use engine_api::SourceId;
use engine_api::{Arrived, CrossTrackError, Direction, Method, Range, SteerTo};
use geodesy::Angle;

use super::{Origin, source};
use crate::n2k::typed::{BearingMode, DataMode, DirectionReference, NavigationData, Typed};
use crate::nmea0183::parse::{
    Bearing, BearingReference, CrossTrack, Sentence, Steer, Validity, WaypointBearingData,
    WaypointId,
};

/// The sender of a sentence that arrived on `origin`, a connection and a talker, and what the sentence
/// says about its course. `None` for a sentence that is not about a course. A course says nothing about
/// routes, or about waypoints that the sender does not steer to: those sentences are not used here.
pub fn statement(sentence: &Sentence, origin: &Origin) -> Option<(SourceId, CourseReport)> {
    let says = match sentence {
        Sentence::Rmb(s) => valid(&s.status, |d| CourseSays {
            leg: Some(1),
            position: d.destination_position,
            origin: name(d.origin.as_ref()).map(|name| (1, name)),
            range: range(d.range, d.bearing, None, Method::NotStated).map(|range| (1, range)),
            cross_track_error: d.cross_track.map(|error| (1, cross_track(error))),
            closing_speed: d.closing_velocity.map(|speed| (1, speed)),
            arrived: arrived(None, None, d.arrival).map(|arrived| (3, arrived)),
            ..to(d.destination.as_ref())
        }),
        Sentence::Apb(s) => valid(&s.status, |d| {
            let to_destination = d.bearing_to_destination.map(direction);
            CourseSays {
                leg: Some(2),
                range: to_destination
                    .and_then(|bearing| {
                        let Direction {
                            from_true,
                            from_magnetic,
                        } = bearing;
                        range(None, from_true, from_magnetic, Method::NotStated)
                    })
                    .map(|range| (4, range)),
                cross_track_error: d.cross_track.map(|error| (2, cross_track(error))),
                track: d
                    .bearing_origin_to_destination
                    .map(|bearing| (1, direction(bearing))),
                heading_to_steer: d.heading_to_steer.map(|bearing| (1, direction(bearing))),
                arrived: arrived(d.arrival_circle_entered, d.perpendicular_passed, None)
                    .map(|arrived| (1, arrived)),
                ..to(d.destination.as_ref())
            }
        }),
        // An APB without the bearings and the heading (SPEC-0183).
        Sentence::Apa(s) => valid(&s.status, |d| CourseSays {
            leg: Some(5),
            cross_track_error: d.cross_track.map(|error| (4, cross_track(error))),
            track: d
                .bearing_origin_to_destination
                .map(|bearing| (3, direction(bearing))),
            arrived: arrived(d.arrival_circle_entered, d.perpendicular_passed, None)
                .map(|arrived| (4, arrived)),
            ..to(d.destination.as_ref())
        }),
        // It names no leg, so it only adds to one that another sentence gave.
        Sentence::Hsc(d) => {
            let direction = Direction {
                from_true: d.heading_true,
                from_magnetic: d.heading_magnetic,
            };
            let given = d.heading_true.or(d.heading_magnetic).is_some();
            Some(CourseSays {
                heading_to_steer: given.then_some((2, direction)),
                ..CourseSays::default()
            })
        }
        Sentence::Bwc(s) => valid(&s.status, |d| waypoint(d, 3, 2, Method::GreatCircle)),
        Sentence::Bwr(s) => valid(&s.status, |d| waypoint(d, 4, 3, Method::RhumbLine)),
        Sentence::Xte(s) => valid(&s.status, |d| CourseSays {
            cross_track_error: d.cross_track.map(|error| (3, cross_track(error))),
            ..CourseSays::default()
        }),
        Sentence::Bod(d) => {
            let direction = Direction {
                from_true: d.bearing_true,
                from_magnetic: d.bearing_magnetic,
            };
            let given = d.bearing_true.or(d.bearing_magnetic).is_some();
            Some(CourseSays {
                origin: name(d.origin.as_ref()).map(|name| (2, name)),
                track: given.then_some((2, direction)),
                ..to(d.destination.as_ref())
            })
        }
        Sentence::Wcv(s) => valid(&s.status, |d| CourseSays {
            closing_speed: d.closing_velocity.map(|speed| (2, speed)),
            ..to(d.waypoint.as_ref())
        }),
        Sentence::Ztg(d) => Some(CourseSays {
            time_to_go: d.time_remaining.map(|time| (1, time)),
            ..to(d.destination.as_ref())
        }),
        Sentence::Aam(d) => Some(CourseSays {
            arrived: arrived(d.arrival_circle_entered, d.perpendicular_passed, None)
                .map(|arrived| (2, arrived)),
            arrival_radius: d.radius.map(|radius| (1, radius)),
            ..to(d.waypoint.as_ref())
        }),
        Sentence::Wfm(d) => Some(CourseSays {
            follows_route: d.following_route.map(|follows| (1, follows)),
            ..CourseSays::default()
        }),
        _ => return None,
    };
    let talker = sentence.talker();
    Some((
        source(origin, talker, ""),
        CourseReport {
            source: source(origin, talker, sentence.sentence_type()),
            says,
        },
    ))
}

/// What a NMEA 2000 message says about the course its sender is steering (SPEC-0085): `None` for a
/// message that is not about it, `Some(None)` for one that says it is not valid.
pub fn says_n2k(message: &Typed) -> Option<Option<CourseSays>> {
    match message {
        Typed::CrossTrackError(d) => {
            let live = matches!(
                d.mode,
                None | Some(DataMode::Autonomous | DataMode::DifferentialEnhanced)
            );
            let valid = live && d.navigation_terminated != Some(true);
            Some(valid.then(|| CourseSays {
                // The same place as an XTE, which also has no name of a destination.
                cross_track_error: d.cross_track().map(|error| (3, cross_track(error))),
                ..CourseSays::default()
            }))
        }
        Typed::NavigationData(d) => Some(Some(navigation(d))),
        _ => None,
    }
}

/// PGN 129284: it says which leg it is, as an RMB does, but names nothing.
fn navigation(d: &NavigationData) -> CourseSays {
    let with_reference = |angle: Option<Angle>| {
        let (angle, reference) = angle.zip(d.bearing_reference)?;
        let is_true = reference == DirectionReference::True;
        Some(Direction {
            from_true: is_true.then_some(angle),
            from_magnetic: (!is_true).then_some(angle),
        })
    };
    let to_destination = with_reference(d.bearing_position_to_destination);
    let method = match d.calculation {
        Some(BearingMode::GreatCircle) => Method::GreatCircle,
        Some(BearingMode::Rhumbline) => Method::RhumbLine,
        None => Method::NotStated,
    };
    CourseSays {
        leg: Some(1),
        position: d.destination,
        range: range(
            d.distance_to_waypoint,
            to_destination.and_then(|b| b.from_true),
            to_destination.and_then(|b| b.from_magnetic),
            method,
        )
        .map(|range| (1, range)),
        track: with_reference(d.bearing_origin_to_destination).map(|track| (1, track)),
        closing_speed: d.closing_velocity.map(|speed| (1, speed)),
        arrived: arrived(d.arrival_circle_entered, d.perpendicular_crossed, None)
            .map(|arrived| (3, arrived)),
        ..CourseSays::default()
    }
}

fn valid<T>(status: &Validity<T>, says: impl FnOnce(&T) -> CourseSays) -> Option<CourseSays> {
    match status {
        Validity::Valid(data) => Some(says(data)),
        Validity::Void => None,
    }
}

/// A sentence with a field for the name of the destination.
fn to(destination: Option<&WaypointId>) -> CourseSays {
    CourseSays {
        names_destination: true,
        destination: name(destination),
        ..CourseSays::default()
    }
}

/// A name without the spaces around it, if anything is left.
fn name(id: Option<&WaypointId>) -> Option<Arc<str>> {
    let name = id?.as_str().trim();
    (!name.is_empty()).then(|| name.into())
}

fn waypoint(data: &WaypointBearingData, leg: u8, rank: u8, method: Method) -> CourseSays {
    CourseSays {
        leg: Some(leg),
        position: data.position,
        range: range(
            data.distance,
            data.bearing_true,
            data.bearing_magnetic,
            method,
        )
        .map(|range| (rank, range)),
        ..to(data.waypoint.as_ref())
    }
}

fn range(
    distance: Option<f64>,
    bearing_true: Option<Angle>,
    bearing_magnetic: Option<Angle>,
    method: Method,
) -> Option<Range> {
    let given = distance.is_some() || bearing_true.or(bearing_magnetic).is_some();
    given.then_some(Range {
        distance,
        bearing_true,
        bearing_magnetic,
        method,
    })
}

fn cross_track(error: CrossTrack) -> CrossTrackError {
    CrossTrackError {
        distance: error.distance,
        steer: error.steer.map(|steer| match steer {
            Steer::Left => SteerTo::Port,
            Steer::Right => SteerTo::Starboard,
        }),
    }
}

fn direction(bearing: Bearing) -> Direction {
    let is_true = bearing.reference == BearingReference::True;
    Direction {
        from_true: is_true.then_some(bearing.angle),
        from_magnetic: (!is_true).then_some(bearing.angle),
    }
}

fn arrived(
    circle: Option<bool>,
    perpendicular: Option<bool>,
    either: Option<bool>,
) -> Option<Arrived> {
    circle.or(perpendicular).or(either).map(|_| Arrived {
        circle,
        perpendicular,
        either,
    })
}

#[cfg(test)]
mod tests;
