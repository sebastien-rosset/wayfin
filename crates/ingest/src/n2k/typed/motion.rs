//! Typed values of leeway, heave, set and drift, the vessel speed components and acceleration (SPEC-0048).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Nothing here is a command: these are values read from the bus.

use geodesy::Angle;

use super::messages::Message;
use super::{DirectionReference, Typed, direction_reference, signed_angle, small, unsigned_angle};

/// Where a heave's delay comes from (the database's `DELAY_SOURCE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DelaySource {
    /// 0: user defined.
    UserDefined,
    /// 1: minimum defined.
    MinimumDefined,
    /// 2: factory default.
    FactoryDefault,
    /// 3: maximum supported.
    MaximumSupported,
}

impl DelaySource {
    /// The source of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::UserDefined,
            1 => Self::MinimumDefined,
            2 => Self::FactoryDefault,
            3 => Self::MaximumSupported,
            _ => return None,
        })
    }
}

/// PGN 128000: the leeway angle.
#[derive(Debug, Clone, PartialEq)]
pub struct Leeway {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// The leeway angle within half a turn either way; its sign is not interpreted (Decision 1).
    pub leeway: Option<Angle>,
}

/// PGN 127252: the heave.
#[derive(Debug, Clone, PartialEq)]
pub struct Heave {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// The heave in metres, signed as sent (Decision 1).
    pub heave: Option<f64>,
    /// The delay of the measurement in seconds.
    pub delay: Option<f64>,
    /// Where the delay comes from.
    pub delay_source: Option<DelaySource>,
}

/// PGN 129291: the set and drift of the current.
#[derive(Debug, Clone, PartialEq)]
pub struct SetAndDrift {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// What the set is measured against.
    pub reference: Option<DirectionReference>,
    /// The direction the current flows towards, from 0 up to a full turn.
    pub set: Option<Angle>,
    /// The drift in metres per second.
    pub drift: Option<f64>,
}

/// PGN 130578: the vessel's speed over the water and over the ground, in components, m/s, signed as sent.
#[derive(Debug, Clone, PartialEq)]
pub struct VesselSpeedComponents {
    /// Longitudinal speed through the water.
    pub water_longitudinal: Option<f64>,
    /// Transverse speed through the water.
    pub water_transverse: Option<f64>,
    /// Longitudinal speed over the ground.
    pub ground_longitudinal: Option<f64>,
    /// Transverse speed over the ground.
    pub ground_transverse: Option<f64>,
    /// Speed of the stern through the water.
    pub stern_water: Option<f64>,
    /// Speed of the stern over the ground.
    pub stern_ground: Option<f64>,
}

/// PGN 128001: the vessel's acceleration in three axes, m/s², signed as sent.
///
/// The unit and the scale rest on one public library that names no source (SPEC-0048 Decision 4). The signs,
/// and whether the vertical axis includes gravity, are not interpreted.
#[derive(Debug, Clone, PartialEq)]
pub struct Acceleration {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// Along the vessel.
    pub longitudinal: Option<f64>,
    /// Across the vessel.
    pub transverse: Option<f64>,
    /// Up and down.
    pub vertical: Option<f64>,
}

/// The typed value of a motion message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::VesselAcceleration(m) => Typed::Acceleration(Acceleration {
            sid: small(m.sid),
            longitudinal: m.longitudinal_acceleration,
            transverse: m.transverse_acceleration,
            vertical: m.vertical_acceleration,
        }),
        Message::LeewayAngle(m) => Typed::Leeway(Leeway {
            sid: small(m.sid),
            leeway: signed_angle(m.leeway_angle),
        }),
        Message::Heave(m) => Typed::Heave(Heave {
            sid: small(m.sid),
            heave: m.heave,
            delay: m.delay,
            delay_source: m.delay_source.and_then(|s| DelaySource::from_code(s.code)),
        }),
        Message::SetDriftRapidUpdate(m) => {
            let reference = direction_reference(m.set_reference.map(|r| r.code));
            Typed::SetAndDrift(SetAndDrift {
                sid: small(m.sid),
                reference: reference.ok().flatten(),
                set: unsigned_angle(m.set),
                drift: m.drift,
            })
        }
        Message::VesselSpeedComponents(m) => Typed::VesselSpeedComponents(VesselSpeedComponents {
            water_longitudinal: m.longitudinal_speed_water_referenced,
            water_transverse: m.transverse_speed_water_referenced,
            ground_longitudinal: m.longitudinal_speed_ground_referenced,
            ground_transverse: m.transverse_speed_ground_referenced,
            stern_water: m.stern_speed_water_referenced,
            stern_ground: m.stern_speed_ground_referenced,
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
