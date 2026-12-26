//! Typed values of man overboard, time to mark, bearing between marks and the position deltas (SPEC-0049).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a notification raises no alarm and starts no navigation.

use super::gnss::{GnssMethod, UtcStamp, utc_from};
use super::messages::{Message, Named};
use super::steering::{BearingMode, yes_no_code};
use super::{Typed, small};
use geodesy::{Angle, Position};

use crate::nmea0183::ais::Mmsi;

use super::{
    DirectionReference, direction_reference, position_in_range, signed_angle, unsigned_angle,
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

fn reference_of(sent: Option<Named>) -> (Option<DirectionReference>, bool) {
    match direction_reference(sent.map(|r| r.code)) {
        Ok(reference) => (reference, false),
        Err(()) => (None, true),
    }
}

fn lookup<T>(sent: Option<Named>, from: fn(u64) -> Option<T>) -> Option<T> {
    sent.and_then(|s| from(s.code))
}

/// The typed value of a navigation message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::ManOverboardNotification(m) => {
            let (reference, in_error) = reference_of(m.cog_reference);
            Typed::ManOverboard(ManOverboard {
                sid: small(m.sid),
                emitter_id: small(m.mob_emitter_id),
                status: lookup(m.man_overboard_status, MobStatus::from_code),
                activation_time: m.activation_time.filter(|s| (0.0..TIME_LIMIT).contains(s)),
                position_source: lookup(m.position_source, MobPositionSource::from_code),
                position_time: utc_from(m.position_date, m.position_time),
                position: m
                    .latitude
                    .zip(m.longitude)
                    .and_then(|(lat, lon)| position_in_range(lat, lon)),
                reference,
                course: if in_error {
                    None
                } else {
                    unsigned_angle(m.cog)
                },
                speed: m.sog,
                origin_mmsi: small(m.mmsi_of_vessel_of_origin).map(Mmsi),
                battery_low: lookup(m.mob_emitter_battery_low_status, yes_no_code),
            })
        }
        Message::NavigationRouteTimeToFromMark(m) => Typed::TimeToMark(TimeToMark {
            sid: small(m.sid),
            time_to_mark: m.time_to_mark,
            mark_type: lookup(m.mark_type, MarkType::from_code),
            mark_id: small(m.mark_id),
        }),
        Message::BearingAndDistanceBetweenTwoMarks(m) => {
            let (reference, in_error) = reference_of(m.bearing_reference);
            Typed::BearingAndDistance(BearingAndDistance {
                sid: small(m.sid),
                reference,
                mode: lookup(m.calculation_type, BearingMode::from_code),
                bearing: if in_error {
                    None
                } else {
                    unsigned_angle(m.bearing_origin_to_destination)
                },
                distance: m.distance,
                origin_type: lookup(m.origin_mark_type, MarkType::from_code),
                destination_type: lookup(m.destination_mark_type, MarkType::from_code),
                origin_id: small(m.origin_mark_id),
                destination_id: small(m.destination_mark_id),
            })
        }
        Message::PositionDeltaRapidUpdate(m) => Typed::PositionDelta(PositionDelta {
            sid: small(m.sid),
            time_delta: m.time_delta,
            latitude_delta: signed_angle(m.latitude_delta),
            longitude_delta: signed_angle(m.longitude_delta),
        }),
        Message::AltitudeDeltaRapidUpdate(m) => {
            let (reference, in_error) = reference_of(m.direction);
            Typed::AltitudeDelta(AltitudeDelta {
                sid: small(m.sid),
                time_delta: m.time_delta,
                method: lookup(m.gnss_quality, GnssMethod::from_code),
                reference,
                course: if in_error {
                    None
                } else {
                    unsigned_angle(m.cog)
                },
                altitude_delta: m.altitude_delta,
            })
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
