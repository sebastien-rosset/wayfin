//! The payloads that tell an autopilot the leg being followed (SPEC-0150).

use core::f64::consts::TAU;

use geodesy::{Angle, Position};

use crate::n2k::pgn::{EncodeError, FieldValue, Value, definitions, encode};
use crate::nmea0183::parse::BearingReference;

/// Cross track error.
pub const CROSS_TRACK_ERROR: u32 = 129_283;
/// Navigation data.
pub const NAVIGATION_DATA: u32 = 129_284;
/// The route and its waypoints.
pub const ROUTE_INFORMATION: u32 = 129_285;

/// The numbers that navigation data gives the ends of the leg, and the route message lists them by.
pub const ORIGIN_NUMBER: u32 = 0;
/// See [`ORIGIN_NUMBER`].
pub const DESTINATION_NUMBER: u32 = 1;

/// When the boat will be at the destination, UTC.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arrival {
    /// Days since 1970-01-01.
    pub date: u16,
    /// Seconds since midnight.
    pub seconds: f64,
}

/// One end of the leg.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Waypoint<'a> {
    /// Its name; empty when it has none.
    pub name: &'a str,
    /// Where it is.
    pub position: Position,
}

/// How the leg is calculated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Calculation {
    /// Along the great circle.
    GreatCircle,
    /// At a constant bearing.
    Rhumbline,
}

/// What navigation data says. The two angles are of the reference it names.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Navigation {
    /// From the boat to the destination, metres.
    pub distance: f64,
    /// How the leg is calculated.
    pub calculation: Calculation,
    /// Both the perpendicular and the arrival circle.
    pub arrived: bool,
    /// What the two angles are measured from.
    pub reference: BearingReference,
    /// The direction of the leg.
    pub leg_bearing: Angle,
    /// From the boat to the destination.
    pub bearing: Angle,
    /// Where the leg ends.
    pub destination: Position,
    /// Toward the destination, metres a second.
    pub closing_speed: Option<f64>,
    /// Absent unless the boat is closing and the date is known.
    pub arrival: Option<Arrival>,
}

/// What one of the three messages is made from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CourseValues<'a> {
    /// The route: its name and the ends of the leg.
    Route {
        /// Empty for a go to.
        name: &'a str,
        /// Where the leg starts.
        origin: Waypoint<'a>,
        /// Where it ends.
        destination: Waypoint<'a>,
    },
    /// Cross track error, as [`cross_track_error`] takes it.
    CrossTrack {
        /// The sequence identifier.
        sid: u8,
        /// Metres, positive when the way back is to port.
        to_port: f64,
    },
    /// Navigation data.
    Navigation {
        /// The sequence identifier.
        sid: u8,
        /// The leg.
        leg: Navigation,
    },
}

/// Cross track error. `to_port` is the error in metres, positive when the way back is to port.
pub fn cross_track_error(sid: u8, to_port: f64) -> Result<Vec<u8>, EncodeError> {
    write(
        CROSS_TRACK_ERROR,
        &[
            ("sid", number(sid)),
            // Autonomous: computed here from a live position.
            ("xteMode", Value::Code(0)),
            ("navigationTerminated", Value::Code(0)),
            ("xte", Value::Number(to_port)),
        ],
    )
}

/// Navigation data.
pub fn navigation_data(sid: u8, leg: &Navigation) -> Result<Vec<u8>, EncodeError> {
    let arrived = Value::Code(u64::from(leg.arrived));
    let reference = match leg.reference {
        BearingReference::True => 0,
        BearingReference::Magnetic => 1,
    };
    let calculation = match leg.calculation {
        Calculation::GreatCircle => 0,
        Calculation::Rhumbline => 1,
    };
    let mut values = vec![
        ("sid", number(sid)),
        ("distanceToWaypoint", Value::Number(leg.distance)),
        ("courseBearingReference", Value::Code(reference)),
        ("perpendicularCrossed", arrived.clone()),
        ("arrivalCircleEntered", arrived),
        ("calculationType", Value::Code(calculation)),
        (
            "bearingOriginToDestinationWaypoint",
            bearing(leg.leg_bearing),
        ),
        ("bearingPositionToDestinationWaypoint", bearing(leg.bearing)),
        (
            "destinationLatitude",
            Value::Number(leg.destination.latitude_degrees().to_radians()),
        ),
        (
            "destinationLongitude",
            Value::Number(leg.destination.longitude_degrees().to_radians()),
        ),
    ];
    values.push(("originWaypointNumber", number_of(ORIGIN_NUMBER)));
    values.push(("destinationWaypointNumber", number_of(DESTINATION_NUMBER)));
    if let Some(arrival) = leg.arrival {
        values.push(("etaDate", Value::Number(f64::from(arrival.date))));
        values.push(("etaTime", Value::Number(arrival.seconds)));
    }
    if let Some(speed) = leg.closing_speed {
        values.push(("waypointClosingVelocity", Value::Number(speed)));
    }
    write(NAVIGATION_DATA, &values)
}

fn number(n: u8) -> Value<'static> {
    Value::Number(f64::from(n))
}

fn number_of(n: u32) -> Value<'static> {
    Value::Number(f64::from(n))
}

/// The most of a name that is sent, in UTF-16 units: three such names fit one fast packet, however
/// they are encoded.
const NAME_LENGTH: usize = 24;

/// A name cut to what the message holds, without what a text cannot end with.
fn fitted(name: &str) -> String {
    let mut units = 0;
    let cut: String = name
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= NAME_LENGTH
        })
        .collect();
    cut.trim_end_matches(['\0', '\u{ff}', '\u{ffff}', '@', ' '])
        .to_owned()
}

/// The step of a bearing on the wire, radians.
const BEARING_STEP: f64 = 0.0001;

/// An angle within a turn as the wire holds it: one that rounds up to a full turn is north. One that
/// is not a number stays one, and is refused.
fn bearing(angle: Angle) -> Value<'static> {
    let within = angle.radians().rem_euclid(TAU);
    let north = (within / BEARING_STEP).round() * BEARING_STEP >= TAU;
    Value::Number(if north { 0.0 } else { within })
}

fn write(pgn: u32, values: &[(&str, Value<'static>)]) -> Result<Vec<u8>, EncodeError> {
    let values: Vec<FieldValue<'_>> = values
        .iter()
        .map(|(id, value)| FieldValue {
            id,
            repetition: 0,
            inner: 0,
            value: value.clone(),
        })
        .collect();
    // The catalogue has one definition of each of the two numbers.
    let definition = definitions(pgn).first().ok_or(EncodeError::TooLong)?;
    encode(definition, &values)
}

/// The route and the two ends of the leg.
pub fn route_information(
    name: &str,
    origin: &Waypoint<'_>,
    destination: &Waypoint<'_>,
) -> Result<Vec<u8>, EncodeError> {
    let end = |repetition: usize, number: u32, waypoint: &Waypoint<'_>| {
        [
            ("wpId", Value::Number(f64::from(number))),
            ("wpName", Value::Text(fitted(waypoint.name))),
            (
                "wpLatitude",
                Value::Number(waypoint.position.latitude_degrees().to_radians()),
            ),
            (
                "wpLongitude",
                Value::Number(waypoint.position.longitude_degrees().to_radians()),
            ),
        ]
        .map(|(id, value)| FieldValue {
            id,
            repetition,
            inner: 0,
            value,
        })
    };
    let mut values = vec![FieldValue {
        id: "routeName",
        repetition: 0,
        inner: 0,
        value: Value::Text(fitted(name)),
    }];
    values.extend(end(0, ORIGIN_NUMBER, origin));
    values.extend(end(1, DESTINATION_NUMBER, destination));
    let definition = definitions(ROUTE_INFORMATION)
        .first()
        .ok_or(EncodeError::TooLong)?;
    encode(definition, &values)
}

#[cfg(test)]
mod tests;
