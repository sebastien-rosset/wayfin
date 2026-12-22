//! Typed values of man overboard, time to mark, bearing between marks and the position deltas (SPEC-0049).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a notification raises no alarm and starts no navigation.

use geodesy::{Angle, Position};

use crate::nmea0183::ais::Mmsi;

use super::gnss::{GnssMethod, UtcStamp};
use super::steering::BearingMode;
use super::{Decoded, DirectionReference};

/// The state of a man overboard emitter (the database's `MOB_STATUS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobStatus {
    /// 0: the emitter is activated.
    EmitterActivated,
    /// 1: the on-board button was pressed.
    ManualButton,
    /// 2: test mode.
    TestMode,
    /// 3: not active.
    NotActive,
}

impl MobStatus {
    /// The status of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::EmitterActivated,
            1 => Self::ManualButton,
            2 => Self::TestMode,
            3 => Self::NotActive,
            _ => return None,
        })
    }
}

/// Where a man overboard position comes from (the database's `MOB_POSITION_SOURCE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobPositionSource {
    /// 0: estimated by the vessel.
    EstimatedByVessel,
    /// 1: reported by the emitter.
    ReportedByEmitter,
}

impl MobPositionSource {
    /// The source of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::EstimatedByVessel,
            1 => Self::ReportedByEmitter,
            _ => return None,
        })
    }
}

/// What a mark is (the database's `MARK_TYPE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkType {
    /// 0: collision.
    Collision,
    /// 1: turning point.
    TurningPoint,
    /// 2: reference.
    Reference,
    /// 3: wheelover.
    Wheelover,
    /// 4: waypoint.
    Waypoint,
}

impl MarkType {
    /// The type of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Collision,
            1 => Self::TurningPoint,
            2 => Self::Reference,
            3 => Self::Wheelover,
            4 => Self::Waypoint,
            _ => return None,
        })
    }
}

/// PGN 127233: a man overboard notification.
#[derive(Debug, Clone, PartialEq)]
pub struct ManOverboard {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// The emitter's identifier, as sent.
    pub emitter_id: Option<u32>,
    /// The state of the emitter.
    pub status: Option<MobStatus>,
    /// Seconds since midnight UTC at the activation.
    pub activation_time: Option<f64>,
    /// Where the position comes from.
    pub position_source: Option<MobPositionSource>,
    /// The date and time of the position.
    pub position_time: UtcStamp,
    /// Where the emitter is; `None` when either coordinate is unknown or out of range.
    pub position: Option<Position>,
    /// What the course is measured against.
    pub reference: Option<DirectionReference>,
    /// The course over ground, from 0 up to a full turn.
    pub course: Option<Angle>,
    /// The speed over ground, m/s.
    pub speed: Option<f64>,
    /// The MMSI of the emitter's vessel of origin.
    pub origin_mmsi: Option<Mmsi>,
    /// True when the emitter's battery is low.
    pub battery_low: Option<bool>,
}

/// PGN 129301: the time to or from a mark.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeToMark {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// Seconds, signed as sent (Decision 1).
    pub time_to_mark: Option<f64>,
    /// What the mark is.
    pub mark_type: Option<MarkType>,
    /// The mark's identifier, as sent.
    pub mark_id: Option<u32>,
}

/// PGN 129302: the bearing and distance between two marks.
#[derive(Debug, Clone, PartialEq)]
pub struct BearingAndDistance {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// What the bearing is measured against.
    pub reference: Option<DirectionReference>,
    /// How the bearing is calculated.
    pub mode: Option<BearingMode>,
    /// The bearing from the origin to the destination, from 0 up to a full turn.
    pub bearing: Option<Angle>,
    /// The distance in metres.
    pub distance: Option<f64>,
    /// What the origin is.
    pub origin_type: Option<MarkType>,
    /// What the destination is.
    pub destination_type: Option<MarkType>,
    /// The origin's identifier, as sent.
    pub origin_id: Option<u32>,
    /// The destination's identifier, as sent.
    pub destination_id: Option<u32>,
}

/// PGN 129027: the change of position since the last full fix.
#[derive(Debug, Clone, PartialEq)]
pub struct PositionDelta {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// The time since the last fix in seconds.
    pub time_delta: Option<f64>,
    /// The change of latitude, signed as sent.
    pub latitude_delta: Option<Angle>,
    /// The change of longitude, signed as sent.
    pub longitude_delta: Option<Angle>,
}

/// PGN 129028: the change of altitude since the last full fix.
#[derive(Debug, Clone, PartialEq)]
pub struct AltitudeDelta {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// The time since the last fix in seconds.
    pub time_delta: Option<f64>,
    /// How the position was obtained.
    pub method: Option<GnssMethod>,
    /// What the course is measured against.
    pub reference: Option<DirectionReference>,
    /// The course over ground, from 0 up to a full turn.
    pub course: Option<Angle>,
    /// The change of altitude in metres, signed as sent.
    pub altitude_delta: Option<f64>,
}

pub(super) fn man_overboard(_d: &Decoded<'_>) -> ManOverboard {
    ManOverboard {
        sid: None,
        emitter_id: None,
        status: None,
        activation_time: None,
        position_source: None,
        position_time: UtcStamp {
            days: None,
            seconds: None,
        },
        position: None,
        reference: None,
        course: None,
        speed: None,
        origin_mmsi: None,
        battery_low: None,
    }
}

pub(super) fn time_to_mark(_d: &Decoded<'_>) -> TimeToMark {
    TimeToMark {
        sid: None,
        time_to_mark: None,
        mark_type: None,
        mark_id: None,
    }
}

pub(super) fn bearing_and_distance(_d: &Decoded<'_>) -> BearingAndDistance {
    BearingAndDistance {
        sid: None,
        reference: None,
        mode: None,
        bearing: None,
        distance: None,
        origin_type: None,
        destination_type: None,
        origin_id: None,
        destination_id: None,
    }
}

pub(super) fn position_delta(_d: &Decoded<'_>) -> PositionDelta {
    PositionDelta {
        sid: None,
        time_delta: None,
        latitude_delta: None,
        longitude_delta: None,
    }
}

pub(super) fn altitude_delta(_d: &Decoded<'_>) -> AltitudeDelta {
    AltitudeDelta {
        sid: None,
        time_delta: None,
        method: None,
        reference: None,
        course: None,
        altitude_delta: None,
    }
}

#[cfg(test)]
mod tests;
