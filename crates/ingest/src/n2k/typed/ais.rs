//! Typed values of the AIS position reports on the bus (SPEC-0045).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a report does not transmit anything: nothing here reaches an AIS transponder.

use geodesy::{Angle, Position};

use crate::nmea0183::ais::{Maneuver, Mmsi, NavStatus, TimeStamp};

use super::gnss::{byte, lookup};
use super::steering::yes_no;
use super::{Decoded, code, number, position_in_range, unsigned_angle};

/// How an AIS message came to the sender (`AIS_TRANSCEIVER` of the database).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AisTransceiver {
    /// Received on channel A.
    ReceivedA,
    /// Received on channel B.
    ReceivedB,
    /// Sent by the own transponder on channel A.
    TransmittedA,
    /// Sent by the own transponder on channel B.
    TransmittedB,
    /// Own information that is not broadcast.
    NotBroadcast,
}

/// PGN 129038: a class A position report.
#[derive(Debug, Clone, PartialEq)]
pub struct AisClassAPosition {
    /// The AIS message type as sent (1, 2 or 3).
    pub message_type: Option<u8>,
    /// The repeat indicator as sent, 0 to 3.
    pub repeat: Option<u8>,
    /// Who sent it.
    pub mmsi: Option<Mmsi>,
    /// Where it is; `None` when either coordinate is unknown or out of range.
    pub position: Option<Position>,
    /// True when the position is accurate to 10 m or better.
    pub high_accuracy: Option<bool>,
    /// RAIM in use.
    pub raim: Option<bool>,
    /// The second of the UTC minute, or why there is none.
    pub time_stamp: Option<TimeStamp>,
    /// Course over ground, from 0 up to a full turn.
    pub course: Option<Angle>,
    /// Speed over ground, metres per second.
    pub speed: Option<f64>,
    /// True heading, from 0 up to a full turn.
    pub heading: Option<Angle>,
    /// Rate of turn in radians per second, positive to starboard.
    pub rate_of_turn: Option<f64>,
    /// Navigation status.
    pub nav_status: Option<NavStatus>,
    /// Special manoeuvre indicator.
    pub maneuver: Option<Maneuver>,
    /// The sequence number as sent.
    pub sequence_id: Option<u8>,
    /// The 19 bits of the communication state, as sent.
    pub communication_state: Option<u32>,
    /// How the message came.
    pub transceiver: Option<AisTransceiver>,
}

/// PGN 129039: a class B position report.
#[derive(Debug, Clone, PartialEq)]
pub struct AisClassBPosition {
    /// The AIS message type as sent (18).
    pub message_type: Option<u8>,
    /// The repeat indicator as sent, 0 to 3.
    pub repeat: Option<u8>,
    /// Who sent it.
    pub mmsi: Option<Mmsi>,
    /// Where it is; `None` when either coordinate is unknown or out of range.
    pub position: Option<Position>,
    /// True when the position is accurate to 10 m or better.
    pub high_accuracy: Option<bool>,
    /// RAIM in use.
    pub raim: Option<bool>,
    /// The second of the UTC minute, or why there is none.
    pub time_stamp: Option<TimeStamp>,
    /// Course over ground, from 0 up to a full turn.
    pub course: Option<Angle>,
    /// Speed over ground, metres per second.
    pub speed: Option<f64>,
    /// True heading, from 0 up to a full turn.
    pub heading: Option<Angle>,
    /// The sequence number as sent.
    pub sequence_id: Option<u8>,
    /// True for a carrier-sense unit, false for SOTDMA.
    pub carrier_sense: Option<bool>,
    /// The unit has a display.
    pub has_display: Option<bool>,
    /// The unit has a DSC radio.
    pub has_dsc: Option<bool>,
    /// The unit can use the whole marine band.
    pub whole_band: Option<bool>,
    /// The unit accepts message 22 channel assignments.
    pub accepts_message_22: Option<bool>,
    /// Mode: true when assigned, false when autonomous.
    pub assigned: Option<bool>,
    /// The 19 bits of the communication state, as sent.
    pub communication_state: Option<u32>,
    /// How the message came.
    pub transceiver: Option<AisTransceiver>,
}

/// The fields of the two reports that are the same.
pub(super) struct Common {
    pub(super) message_type: Option<u8>,
    pub(super) repeat: Option<u8>,
    pub(super) mmsi: Option<Mmsi>,
    pub(super) position: Option<Position>,
    pub(super) high_accuracy: Option<bool>,
    pub(super) raim: Option<bool>,
    pub(super) time_stamp: Option<TimeStamp>,
    pub(super) course: Option<Angle>,
    pub(super) speed: Option<f64>,
    pub(super) heading: Option<Angle>,
    pub(super) sequence_id: Option<u8>,
}

pub(super) fn transceiver(d: &Decoded<'_>) -> Option<AisTransceiver> {
    lookup(d, "aisTransceiverInformation", transceiver_of)
}

/// The transceiver information of a code.
pub(super) fn transceiver_of(code: u64) -> Option<AisTransceiver> {
    Some(match code {
        0 => AisTransceiver::ReceivedA,
        1 => AisTransceiver::ReceivedB,
        2 => AisTransceiver::TransmittedA,
        3 => AisTransceiver::TransmittedB,
        4 => AisTransceiver::NotBroadcast,
        _ => return None,
    })
}

/// Whether the transceiver information says that the own unit sends this message: a transmission on
/// channel A or B, or own information that is not broadcast.
pub(super) fn transmitted(d: &Decoded<'_>) -> bool {
    is_own(transceiver(d))
}

/// Whether this says that the own unit sends the message.
pub(super) fn is_own(transceiver: Option<AisTransceiver>) -> bool {
    use AisTransceiver::{NotBroadcast, TransmittedA, TransmittedB};
    matches!(
        transceiver,
        Some(TransmittedA | TransmittedB | NotBroadcast)
    )
}

pub(super) fn communication_state(d: &Decoded<'_>) -> Option<u32> {
    code(d, "communicationState").and_then(|c| u32::try_from(c).ok())
}

pub(super) fn common(d: &Decoded<'_>) -> Common {
    let position = match (number(d, "latitude"), number(d, "longitude")) {
        (Some(latitude), Some(longitude)) => position_in_range(latitude, longitude),
        _ => None,
    };
    Common {
        message_type: lookup(d, "messageId", |c| u8::try_from(c).ok()),
        repeat: lookup(d, "repeatIndicator", |c| u8::try_from(c).ok()),
        mmsi: code(d, "userId")
            .and_then(|c| u32::try_from(c).ok())
            .map(Mmsi),
        position,
        high_accuracy: yes_no(d, "positionAccuracy"),
        raim: yes_no(d, "raim"),
        time_stamp: lookup(d, "timeStamp", time_stamp),
        course: unsigned_angle(number(d, "cog")),
        speed: number(d, "sog").filter(|s| *s >= 0.0),
        heading: unsigned_angle(number(d, "heading")),
        sequence_id: byte(d, "sequenceId"),
    }
}

/// The time stamp of a code: a second, or one of the four reasons for none.
fn time_stamp(code: u64) -> Option<TimeStamp> {
    Some(match code {
        0..=59 => TimeStamp::Second(code as u8),
        60 => TimeStamp::NotAvailable,
        61 => TimeStamp::Manual,
        62 => TimeStamp::DeadReckoning,
        63 => TimeStamp::Inoperative,
        _ => return None,
    })
}

/// The navigation status of a code of the database (`NAV_STATUS`); 13 and 15 have no name there
/// (Decision 2).
pub(super) fn nav_status(code: u64) -> Option<NavStatus> {
    Some(match code {
        0 => NavStatus::UnderWayEngine,
        1 => NavStatus::AtAnchor,
        2 => NavStatus::NotUnderCommand,
        3 => NavStatus::RestrictedManoeuvrability,
        4 => NavStatus::ConstrainedByDraught,
        5 => NavStatus::Moored,
        6 => NavStatus::Aground,
        7 => NavStatus::Fishing,
        8 => NavStatus::UnderWaySailing,
        9 => NavStatus::ReservedHsc,
        10 => NavStatus::ReservedWig,
        11 => NavStatus::TowingAstern,
        12 => NavStatus::PushingAhead,
        14 => NavStatus::AisSartActive,
        _ => return None,
    })
}

fn maneuver(code: u64) -> Option<Maneuver> {
    Some(match code {
        0 => Maneuver::NotAvailable,
        1 => Maneuver::NoSpecial,
        2 => Maneuver::Special,
        3 => Maneuver::Reserved,
        _ => return None,
    })
}

pub(super) fn class_a(d: &Decoded<'_>) -> AisClassAPosition {
    let c = common(d);
    AisClassAPosition {
        message_type: c.message_type,
        repeat: c.repeat,
        mmsi: c.mmsi,
        position: c.position,
        high_accuracy: c.high_accuracy,
        raim: c.raim,
        time_stamp: c.time_stamp,
        course: c.course,
        speed: c.speed,
        heading: c.heading,
        rate_of_turn: number(d, "rateOfTurn"),
        nav_status: lookup(d, "navStatus", nav_status),
        maneuver: lookup(d, "specialManeuverIndicator", maneuver),
        sequence_id: c.sequence_id,
        communication_state: communication_state(d),
        transceiver: transceiver(d),
    }
}

pub(super) fn class_b(d: &Decoded<'_>) -> AisClassBPosition {
    let c = common(d);
    AisClassBPosition {
        message_type: c.message_type,
        repeat: c.repeat,
        mmsi: c.mmsi,
        position: c.position,
        high_accuracy: c.high_accuracy,
        raim: c.raim,
        time_stamp: c.time_stamp,
        course: c.course,
        speed: c.speed,
        heading: c.heading,
        sequence_id: c.sequence_id,
        carrier_sense: yes_no(d, "unitType"),
        has_display: yes_no(d, "integratedDisplay"),
        has_dsc: yes_no(d, "dsc"),
        whole_band: yes_no(d, "band"),
        accepts_message_22: yes_no(d, "canHandleMsg22"),
        assigned: yes_no(d, "aisMode"),
        communication_state: communication_state(d),
        transceiver: transceiver(d),
    }
}

#[cfg(test)]
mod tests;
