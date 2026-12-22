//! Typed values of leeway, heave, set and drift, and the vessel speed components (SPEC-0048).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Nothing here is a command: these are values read from the bus.

use geodesy::Angle;

use super::{Decoded, DirectionReference};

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

pub(super) fn leeway(_d: &Decoded<'_>) -> Leeway {
    Leeway {
        sid: None,
        leeway: None,
    }
}

pub(super) fn heave(_d: &Decoded<'_>) -> Heave {
    Heave {
        sid: None,
        heave: None,
        delay: None,
        delay_source: None,
    }
}

pub(super) fn set_and_drift(_d: &Decoded<'_>) -> SetAndDrift {
    SetAndDrift {
        sid: None,
        reference: None,
        set: None,
        drift: None,
    }
}

pub(super) fn vessel_speed_components(_d: &Decoded<'_>) -> VesselSpeedComponents {
    VesselSpeedComponents {
        water_longitudinal: None,
        water_transverse: None,
        ground_longitudinal: None,
        ground_transverse: None,
        stern_water: None,
        stern_ground: None,
    }
}

#[cfg(test)]
mod tests;
