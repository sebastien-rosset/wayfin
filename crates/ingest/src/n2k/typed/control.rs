//! Typed value for heading and track control (SPEC-0041).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Nothing here is a command: these are values read from the bus. They are what the sender says
//! it is steering, not a measurement of the boat.

use geodesy::Angle;

use super::gnss::lookup;
use super::steering::RudderDirection;
use super::{
    Decoded, DirectionReference, code, direction_reference, number, signed_angle, unsigned_angle,
};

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

/// A yes-no lookup: `Some(true)` for yes, `Some(false)` for no, else absent.
fn yes_no(d: &Decoded<'_>, id: &str) -> Option<bool> {
    match code(d, id) {
        Some(0) => Some(false),
        Some(1) => Some(true),
        _ => None,
    }
}

pub(super) fn heading_track_control(d: &Decoded<'_>) -> HeadingTrackControl {
    let _ = (
        lookup(d, "", SteeringMode::from_code),
        number(d, ""),
        signed_angle(None),
        unsigned_angle(None),
        direction_reference(None),
        yes_no(d, ""),
        TurnMode::from_code(0),
        RudderDirection::from_code(0),
    );
    HeadingTrackControl {
        rudder_limit_exceeded: None,
        off_heading_limit_exceeded: None,
        off_track_limit_exceeded: None,
        override_active: None,
        steering_mode: None,
        turn_mode: None,
        heading_reference: None,
        commanded_rudder_direction: None,
        commanded_rudder_angle: None,
        heading_to_steer: None,
        track: None,
        rudder_limit: None,
        off_heading_limit: None,
        radius_of_turn_order: None,
        rate_of_turn_order: None,
        off_track_limit: None,
        vessel_heading: None,
    }
}

#[cfg(test)]
mod tests;
