//! What a sentence says about the course that its sender is steering (SPEC-0069).
//!
//! [`statement`] turns a sentence into a [`Statement`] for the store; the table of the spec is in the
//! order numbers of its parts. Pure: nothing here reads a clock or keeps anything.

use std::sync::Arc;

use geodesy::Angle;
use navcore::received_course::{
    Arrived, CrossTrackError, Direction, Method, Range, Says, Statement, SteerTo,
};
use navcore::store::SourceId;

use super::{Origin, source};
use crate::nmea0183::parse::{
    Bearing, BearingReference, CrossTrack, Sentence, Steer, Validity, WaypointBearingData,
    WaypointId,
};

/// The sender of a sentence that arrived on `origin`, a connection and a talker, and what the sentence
/// says about its course. `None` for a sentence that is not about a course. A course says nothing about
/// routes, or about waypoints that the sender does not steer to: those sentences are not used here.
pub fn statement(sentence: &Sentence, origin: &Origin) -> Option<(SourceId, Statement)> {
    let says = match sentence {
        Sentence::Rmb(s) => valid(&s.status, |d| Says {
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
            Says {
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
        Sentence::Bwc(s) => valid(&s.status, |d| waypoint(d, 3, 2, Method::GreatCircle)),
        Sentence::Bwr(s) => valid(&s.status, |d| waypoint(d, 4, 3, Method::RhumbLine)),
        Sentence::Xte(s) => valid(&s.status, |d| Says {
            cross_track_error: d.cross_track.map(|error| (3, cross_track(error))),
            ..Says::default()
        }),
        Sentence::Bod(d) => {
            let direction = Direction {
                from_true: d.bearing_true,
                from_magnetic: d.bearing_magnetic,
            };
            let given = d.bearing_true.or(d.bearing_magnetic).is_some();
            Some(Says {
                origin: name(d.origin.as_ref()).map(|name| (2, name)),
                track: given.then_some((2, direction)),
                ..to(d.destination.as_ref())
            })
        }
        Sentence::Wcv(s) => valid(&s.status, |d| Says {
            closing_speed: d.closing_velocity.map(|speed| (2, speed)),
            ..to(d.waypoint.as_ref())
        }),
        Sentence::Ztg(d) => Some(Says {
            time_to_go: d.time_remaining.map(|time| (1, time)),
            ..to(d.destination.as_ref())
        }),
        Sentence::Aam(d) => Some(Says {
            arrived: arrived(d.arrival_circle_entered, d.perpendicular_passed, None)
                .map(|arrived| (2, arrived)),
            arrival_radius: d.radius.map(|radius| (1, radius)),
            ..to(d.waypoint.as_ref())
        }),
        Sentence::Wfm(d) => Some(Says {
            follows_route: d.following_route.map(|follows| (1, follows)),
            ..Says::default()
        }),
        _ => return None,
    };
    let talker = sentence.talker();
    Some((
        source(origin, talker, ""),
        Statement {
            source: source(origin, talker, sentence.sentence_type()),
            says,
        },
    ))
}

fn valid<T>(status: &Validity<T>, says: impl FnOnce(&T) -> Says) -> Option<Says> {
    match status {
        Validity::Valid(data) => Some(says(data)),
        Validity::Void => None,
    }
}

/// A sentence with a field for the name of the destination.
fn to(destination: Option<&WaypointId>) -> Says {
    Says {
        names_destination: true,
        destination: name(destination),
        ..Says::default()
    }
}

/// A name without the spaces around it, if anything is left.
fn name(id: Option<&WaypointId>) -> Option<Arc<str>> {
    let name = id?.as_str().trim();
    (!name.is_empty()).then(|| name.into())
}

fn waypoint(data: &WaypointBearingData, leg: u8, rank: u8, method: Method) -> Says {
    Says {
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
