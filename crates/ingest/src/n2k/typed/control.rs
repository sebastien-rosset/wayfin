//! Typed value for heading and track control (SPEC-0041).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Nothing here is a command: these are values read from the bus. They are what the sender says
//! it is steering, not a measurement of the boat.

use geodesy::Angle;

use super::Typed;
use super::messages::{Message, Named};
use super::steering::RudderDirection;
use super::{DirectionReference, direction_reference, signed_angle, unsigned_angle};

/// How the steering is controlled (the database's `STEERING_MODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SteeringMode {
    /// 0: main steering.
    MainSteering,
    /// 1: non-follow-up device.
    NonFollowUpDevice,
    /// 2: follow-up device.
    FollowUpDevice,
    /// 3: heading control, standalone.
    HeadingControlStandalone,
    /// 4: heading control.
    HeadingControl,
    /// 5: track control.
    TrackControl,
}

/// How a turn is controlled (the database's `TURN_MODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnMode {
    /// 0: rudder limit controlled.
    RudderLimitControlled,
    /// 1: turn rate controlled.
    TurnRateControlled,
    /// 2: radius controlled.
    RadiusControlled,
}

impl SteeringMode {
    /// The mode of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::MainSteering,
            1 => Self::NonFollowUpDevice,
            2 => Self::FollowUpDevice,
            3 => Self::HeadingControlStandalone,
            4 => Self::HeadingControl,
            5 => Self::TrackControl,
            _ => return None,
        })
    }
}

impl TurnMode {
    /// The mode of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::RudderLimitControlled,
            1 => Self::TurnRateControlled,
            2 => Self::RadiusControlled,
            _ => return None,
        })
    }
}

/// PGN 127237.
#[derive(Debug, Clone, PartialEq)]
pub struct HeadingTrackControl {
    /// The rudder limit is exceeded.
    pub rudder_limit_exceeded: Option<bool>,
    /// The off-heading limit is exceeded.
    pub off_heading_limit_exceeded: Option<bool>,
    /// The off-track limit is exceeded.
    pub off_track_limit_exceeded: Option<bool>,
    /// The pilot is overridden (the helm took over).
    pub override_active: Option<bool>,
    /// The steering mode.
    pub steering_mode: Option<SteeringMode>,
    /// The turn mode.
    pub turn_mode: Option<TurnMode>,
    /// What the heading to steer, the track and the vessel heading are measured against.
    pub heading_reference: Option<DirectionReference>,
    /// The direction the rudder is ordered to move.
    pub commanded_rudder_direction: Option<RudderDirection>,
    /// The ordered rudder angle, within half a turn either way.
    pub commanded_rudder_angle: Option<Angle>,
    /// The heading the pilot steers, in [0, 2π).
    pub heading_to_steer: Option<Angle>,
    /// The track the pilot follows, in [0, 2π).
    pub track: Option<Angle>,
    /// The rudder limit, within half a turn (Decision 3).
    pub rudder_limit: Option<Angle>,
    /// The off-heading limit, within half a turn (Decision 3).
    pub off_heading_limit: Option<Angle>,
    /// The ordered radius of turn, metres, signed as sent.
    pub radius_of_turn_order: Option<f64>,
    /// The ordered rate of turn, rad/s, signed as sent.
    pub rate_of_turn_order: Option<f64>,
    /// The off-track limit, metres, signed as sent.
    pub off_track_limit: Option<f64>,
    /// The vessel heading, in [0, 2π).
    pub vessel_heading: Option<Angle>,
}

fn lookup<T>(sent: Option<Named>, from: fn(u64) -> Option<T>) -> Option<T> {
    sent.and_then(|s| from(s.code))
}

/// The typed value of a heading or track control message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::HeadingTrackControl(m) => {
            // The reference qualifies the three directions of the message (Decision 2).
            let reference = direction_reference(m.heading_reference.map(|r| r.code));
            let direction = |sent: Option<f64>| match reference {
                Err(()) => None,
                Ok(_) => unsigned_angle(sent),
            };
            Typed::HeadingTrackControl(HeadingTrackControl {
                rudder_limit_exceeded: m.rudder_limit_exceeded,
                off_heading_limit_exceeded: m.off_heading_limit_exceeded,
                off_track_limit_exceeded: m.off_track_limit_exceeded,
                override_active: m.override_,
                steering_mode: lookup(m.steering_mode, SteeringMode::from_code),
                turn_mode: lookup(m.turn_mode, TurnMode::from_code),
                heading_reference: reference.unwrap_or(None),
                commanded_rudder_direction: lookup(
                    m.commanded_rudder_direction,
                    RudderDirection::from_code,
                ),
                commanded_rudder_angle: signed_angle(m.commanded_rudder_angle),
                heading_to_steer: direction(m.heading_to_steer_course),
                track: direction(m.track),
                rudder_limit: signed_angle(m.rudder_limit),
                off_heading_limit: signed_angle(m.off_heading_limit),
                radius_of_turn_order: m.radius_of_turn_order,
                rate_of_turn_order: m.rate_of_turn_order,
                off_track_limit: m.off_track_limit,
                vessel_heading: direction(m.vessel_heading),
            })
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
