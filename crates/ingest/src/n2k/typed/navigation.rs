//! Typed values of man overboard, time to mark, bearing between marks and the position deltas (SPEC-0049).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a notification raises no alarm and starts no navigation.

use geodesy::{Angle, Position};

use crate::nmea0183::ais::Mmsi;

use super::gnss::{GnssMethod, UtcStamp, byte, lookup, utc_of};
use super::network::whole;
use super::steering::{BearingMode, yes_no};
use super::{
    Decoded, DirectionReference, code, direction_reference, number, position_in_range,
    signed_angle, unsigned_angle,
};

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

/// Seconds since midnight: from 0 up to but not including 86401 (a leap second is a second).
const TIME_LIMIT: f64 = 86_401.0;

/// The reference of a course and whether the sender says the course is in error.
fn reference_of(d: &Decoded<'_>, id: &str) -> (Option<DirectionReference>, bool) {
    match direction_reference(code(d, id)) {
        Ok(reference) => (reference, false),
        Err(()) => (None, true),
    }
}

pub(super) fn man_overboard(d: &Decoded<'_>) -> ManOverboard {
    let (reference, in_error) = reference_of(d, "cogReference");
    let position = match (number(d, "latitude"), number(d, "longitude")) {
        (Some(lat), Some(lon)) => position_in_range(lat, lon),
        _ => None,
    };
    ManOverboard {
        sid: byte(d, "sid"),
        emitter_id: whole(d, "mobEmitterId"),
        status: lookup(d, "manOverboardStatus", MobStatus::from_code),
        activation_time: number(d, "activationTime").filter(|s| (0.0..TIME_LIMIT).contains(s)),
        position_source: lookup(d, "positionSource", MobPositionSource::from_code),
        position_time: utc_of(d, "positionDate", "positionTime"),
        position,
        reference,
        course: if in_error {
            None
        } else {
            unsigned_angle(number(d, "cog"))
        },
        speed: number(d, "sog"),
        origin_mmsi: code(d, "mmsiOfVesselOfOrigin")
            .and_then(|c| u32::try_from(c).ok())
            .map(Mmsi),
        battery_low: yes_no(d, "mobEmitterBatteryLowStatus"),
    }
}

pub(super) fn time_to_mark(d: &Decoded<'_>) -> TimeToMark {
    TimeToMark {
        sid: byte(d, "sid"),
        time_to_mark: number(d, "timeToMark"),
        mark_type: lookup(d, "markType", MarkType::from_code),
        mark_id: whole(d, "markId"),
    }
}

pub(super) fn bearing_and_distance(d: &Decoded<'_>) -> BearingAndDistance {
    let (reference, in_error) = reference_of(d, "bearingReference");
    BearingAndDistance {
        sid: byte(d, "sid"),
        reference,
        mode: lookup(d, "calculationType", BearingMode::from_code),
        bearing: if in_error {
            None
        } else {
            unsigned_angle(number(d, "bearingOriginToDestination"))
        },
        distance: number(d, "distance"),
        origin_type: lookup(d, "originMarkType", MarkType::from_code),
        destination_type: lookup(d, "destinationMarkType", MarkType::from_code),
        origin_id: whole(d, "originMarkId"),
        destination_id: whole(d, "destinationMarkId"),
    }
}

pub(super) fn position_delta(d: &Decoded<'_>) -> PositionDelta {
    PositionDelta {
        sid: byte(d, "sid"),
        time_delta: number(d, "timeDelta"),
        latitude_delta: signed_angle(number(d, "latitudeDelta")),
        longitude_delta: signed_angle(number(d, "longitudeDelta")),
    }
}

pub(super) fn altitude_delta(d: &Decoded<'_>) -> AltitudeDelta {
    let (reference, in_error) = reference_of(d, "direction");
    AltitudeDelta {
        sid: byte(d, "sid"),
        time_delta: number(d, "timeDelta"),
        method: lookup(d, "gnssQuality", GnssMethod::from_code),
        reference,
        course: if in_error {
            None
        } else {
            unsigned_angle(number(d, "cog"))
        },
        altitude_delta: number(d, "altitudeDelta"),
    }
}

#[cfg(test)]
mod tests;
