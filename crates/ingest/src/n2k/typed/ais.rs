//! Typed values of the AIS position reports on the bus (SPEC-0045).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a report does not transmit anything: nothing here reaches an AIS transponder.

use super::ais_static::{AisHeader, header};
use super::messages::{Message, Named};
use super::steering::yes_no_code;
use super::{Typed, position_in_range, small, unsigned_angle};
use geodesy::{Angle, Position};

use crate::nmea0183::ais::{Maneuver, NavStatus, TimeStamp};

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
    /// The header (message type 1, 2 or 3).
    pub header: AisHeader,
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
}

/// PGN 129039: a class B position report.
#[derive(Debug, Clone, PartialEq)]
pub struct AisClassBPosition {
    /// The header (message type 18).
    pub header: AisHeader,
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
}

/// The fields of the two reports that are the same.
pub(super) struct Common {
    pub(super) position: Option<Position>,
    pub(super) high_accuracy: Option<bool>,
    pub(super) raim: Option<bool>,
    pub(super) time_stamp: Option<TimeStamp>,
    pub(super) course: Option<Angle>,
    pub(super) speed: Option<f64>,
    pub(super) heading: Option<Angle>,
    pub(super) sequence_id: Option<u8>,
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

/// Whether the message says that the own unit sends it: a transmission on channel A or B, or own
/// information that is not broadcast.
pub(super) fn transmitted(message: &Message) -> bool {
    use Message as M;
    let sent = match message {
        M::AisClassAPositionReport(m) => m.ais_transceiver_information,
        M::AisClassBPositionReport(m) => m.ais_transceiver_information,
        M::AisClassBExtendedPositionReport(m) => m.ais_transceiver_information,
        M::AisAidsToNavigationAtonReport(m) => m.ais_transceiver_information,
        M::AisUtcAndDateReport(m) => m.ais_transceiver_information,
        M::AisClassAStaticAndVoyageRelatedData(m) => m.ais_transceiver_information,
        M::AisAddressedBinaryMessage(m) => m.ais_transceiver_information,
        M::AisBinaryBroadcastMessage(m) => m.ais_transceiver_information,
        M::AisSarAircraftPositionReport(m) => m.ais_transceiver_information,
        M::AisAddressedSafetyRelatedMessage(m) => m.ais_transceiver_information,
        M::AisSafetyRelatedBroadcastMessage(m) => m.ais_transceiver_information,
        M::AisClassBStaticDataMsg24PartA(m) => m.ais_transceiver_information,
        M::AisClassBStaticDataMsg24PartB(m) => m.ais_transceiver_information,
        M::AisLongRangeBroadcastMessage(m) => m.ais_transceiver_information,
        _ => None,
    };
    is_own(sent.and_then(|sent| transceiver_of(sent.code)))
}

/// Whether this says that the own unit sends the message.
pub(super) fn is_own(transceiver: Option<AisTransceiver>) -> bool {
    use AisTransceiver::{NotBroadcast, TransmittedA, TransmittedB};
    matches!(
        transceiver,
        Some(TransmittedA | TransmittedB | NotBroadcast)
    )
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

/// The coded state of the radio link, as one number.
pub(super) fn state_word(sent: Option<&Vec<u8>>) -> Option<u32> {
    let sent = sent?;
    let mut word = [0; 4];
    word.get_mut(..sent.len())?.copy_from_slice(sent);
    Some(u32::from_le_bytes(word))
}

/// The value a code of a message stands for.
pub(super) fn named<T>(sent: Option<Named>, from: fn(u64) -> Option<T>) -> Option<T> {
    sent.and_then(|s| from(s.code))
}

pub(super) fn flag(sent: Option<Named>) -> Option<bool> {
    named(sent, yes_no_code)
}

/// What every position report says, as its message gives it.
pub(super) struct Sent {
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub accuracy: Option<Named>,
    pub raim: Option<Named>,
    pub time_stamp: Option<Named>,
    pub course: Option<f64>,
    pub speed: Option<f64>,
    pub heading: Option<f64>,
    pub sequence_id: Option<u64>,
}

pub(super) fn common(sent: Sent) -> Common {
    Common {
        position: sent
            .latitude
            .zip(sent.longitude)
            .and_then(|(latitude, longitude)| position_in_range(latitude, longitude)),
        high_accuracy: flag(sent.accuracy),
        raim: flag(sent.raim),
        time_stamp: named(sent.time_stamp, time_stamp),
        course: unsigned_angle(sent.course),
        speed: sent.speed.filter(|s| *s >= 0.0),
        heading: unsigned_angle(sent.heading),
        sequence_id: small(sent.sequence_id),
    }
}

/// The typed value of a class A or class B position report. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::AisClassAPositionReport(m) => {
            let c = common(Sent {
                latitude: m.latitude,
                longitude: m.longitude,
                accuracy: m.position_accuracy,
                raim: m.raim,
                time_stamp: m.time_stamp,
                course: m.cog,
                speed: m.sog,
                heading: m.heading,
                sequence_id: m.sequence_id,
            });
            Typed::AisClassAPosition(AisClassAPosition {
                header: header(
                    m.message_id,
                    m.repeat_indicator,
                    m.user_id,
                    m.ais_transceiver_information,
                ),
                position: c.position,
                high_accuracy: c.high_accuracy,
                raim: c.raim,
                time_stamp: c.time_stamp,
                course: c.course,
                speed: c.speed,
                heading: c.heading,
                rate_of_turn: m.rate_of_turn,
                nav_status: named(m.nav_status, nav_status),
                maneuver: named(m.special_maneuver_indicator, maneuver),
                sequence_id: c.sequence_id,
                communication_state: state_word(m.communication_state.as_ref()),
            })
        }
        Message::AisClassBPositionReport(m) => {
            let c = common(Sent {
                latitude: m.latitude,
                longitude: m.longitude,
                accuracy: m.position_accuracy,
                raim: m.raim,
                time_stamp: m.time_stamp,
                course: m.cog,
                speed: m.sog,
                heading: m.heading,
                sequence_id: m.sequence_id,
            });
            Typed::AisClassBPosition(AisClassBPosition {
                header: header(
                    m.message_id,
                    m.repeat_indicator,
                    m.user_id,
                    m.ais_transceiver_information,
                ),
                position: c.position,
                high_accuracy: c.high_accuracy,
                raim: c.raim,
                time_stamp: c.time_stamp,
                course: c.course,
                speed: c.speed,
                heading: c.heading,
                sequence_id: c.sequence_id,
                carrier_sense: flag(m.unit_type),
                has_display: flag(m.integrated_display),
                has_dsc: flag(m.dsc),
                whole_band: flag(m.band),
                accepts_message_22: flag(m.can_handle_msg22),
                assigned: flag(m.ais_mode),
                communication_state: state_word(m.communication_state.as_ref()),
            })
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
