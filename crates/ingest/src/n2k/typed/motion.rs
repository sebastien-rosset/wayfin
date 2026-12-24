//! Typed values of leeway, heave, set and drift, the vessel speed components and acceleration (SPEC-0048).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Nothing here is a command: these are values read from the bus.

use geodesy::Angle;

use super::gnss::{byte, lookup};
use super::{
    Decoded, DirectionReference, code, direction_reference, number, signed_angle, unsigned_angle,
};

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

pub(super) fn acceleration(d: &Decoded<'_>) -> Acceleration {
    Acceleration {
        sid: byte(d, "sid"),
        longitudinal: number(d, "longitudinalAcceleration"),
        transverse: number(d, "transverseAcceleration"),
        vertical: number(d, "verticalAcceleration"),
    }
}

pub(super) fn leeway(d: &Decoded<'_>) -> Leeway {
    Leeway {
        sid: byte(d, "sid"),
        leeway: signed_angle(number(d, "leewayAngle")),
    }
}

pub(super) fn heave(d: &Decoded<'_>) -> Heave {
    Heave {
        sid: byte(d, "sid"),
        heave: number(d, "heave"),
        delay: number(d, "delay").filter(|s| *s >= 0.0),
        delay_source: lookup(d, "delaySource", DelaySource::from_code),
    }
}

pub(super) fn set_and_drift(d: &Decoded<'_>) -> SetAndDrift {
    let drift = number(d, "drift").filter(|v| *v >= 0.0);
    let sid = byte(d, "sid");
    // The reference "error" removes the set, not the drift (Decision 2).
    match direction_reference(code(d, "setReference")) {
        Ok(reference) => SetAndDrift {
            sid,
            reference,
            set: unsigned_angle(number(d, "set")),
            drift,
        },
        Err(()) => SetAndDrift {
            sid,
            reference: None,
            set: None,
            drift,
        },
    }
}

pub(super) fn vessel_speed_components(d: &Decoded<'_>) -> VesselSpeedComponents {
    VesselSpeedComponents {
        water_longitudinal: number(d, "longitudinalSpeedWaterReferenced"),
        water_transverse: number(d, "transverseSpeedWaterReferenced"),
        ground_longitudinal: number(d, "longitudinalSpeedGroundReferenced"),
        ground_transverse: number(d, "transverseSpeedGroundReferenced"),
        stern_water: number(d, "sternSpeedWaterReferenced"),
        stern_ground: number(d, "sternSpeedGroundReferenced"),
    }
}

#[cfg(test)]
mod tests;
