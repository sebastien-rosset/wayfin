//! The payloads that tell an autopilot the leg being followed (SPEC-0150).

use core::f64::consts::TAU;

use geodesy::{Angle, Position};

use crate::n2k::pgn::{EncodeError, FieldValue, Value, definitions, encode};

/// Cross track error.
pub const CROSS_TRACK_ERROR: u32 = 129_283;
/// Navigation data.
pub const NAVIGATION_DATA: u32 = 129_284;

/// How the leg is calculated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Calculation {
    /// Along the great circle.
    GreatCircle,
    /// At a constant bearing.
    Rhumbline,
}

/// What navigation data says. Angles are true.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Navigation {
    /// From the boat to the destination, metres.
    pub distance: f64,
    /// How the leg is calculated.
    pub calculation: Calculation,
    /// Both the perpendicular and the arrival circle.
    pub arrived: bool,
    /// The direction of the leg.
    pub leg_bearing: Angle,
    /// From the boat to the destination.
    pub bearing: Angle,
    /// Where the leg ends.
    pub destination: Position,
    /// Toward the destination, metres a second.
    pub closing_speed: Option<f64>,
}

/// What one of the two messages is made from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CourseValues {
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
    let calculation = match leg.calculation {
        Calculation::GreatCircle => 0,
        Calculation::Rhumbline => 1,
    };
    let mut values = vec![
        ("sid", number(sid)),
        ("distanceToWaypoint", Value::Number(leg.distance)),
        ("courseBearingReference", Value::Code(0)),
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
    if let Some(speed) = leg.closing_speed {
        values.push(("waypointClosingVelocity", Value::Number(speed)));
    }
    write(NAVIGATION_DATA, &values)
}

fn number(n: u8) -> Value<'static> {
    Value::Number(f64::from(n))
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
            value: value.clone(),
        })
        .collect();
    // The catalogue has one definition of each of the two numbers.
    let definition = definitions(pgn).first().ok_or(EncodeError::TooLong)?;
    encode(definition, &values)
}

#[cfg(test)]
mod tests;
