//! Typed values of the other AIS messages that a chartplotter shows (SPEC-0080): the report of a
//! search-and-rescue aircraft, the two safety texts and the long range report.
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a report does not transmit anything: nothing here reaches an AIS transponder.

use super::ais::{Sent, common, flag, named, nav_status, state_word};
use super::ais_static::{AisHeader, header, mmsi};
use super::messages::Message;
use super::satellites::ais_text;
use super::{Typed, position_in_range, small, unsigned_angle};
use geodesy::{Angle, Position};

use crate::nmea0183::ais::{Mmsi, NavStatus, TimeStamp};

/// PGN 129798: the position of a search-and-rescue aircraft.
#[derive(Debug, Clone, PartialEq)]
pub struct AisSarPosition {
    /// The header (message type 9).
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
    /// Altitude in metres, as sent.
    pub altitude: Option<f64>,
    /// True when the data terminal is available.
    pub dte_available: Option<bool>,
    /// The 19 bits of the communication state, as sent.
    pub communication_state: Option<u32>,
}

/// PGN 129801: a safety text for one station.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AisAddressedSafety {
    /// The header (message type 12).
    pub header: AisHeader,
    /// The sequence number as sent.
    pub sequence_id: Option<u8>,
    /// The station the text is for.
    pub destination: Option<Mmsi>,
    /// True when the message is a retransmission.
    pub retransmit: Option<bool>,
    /// The text.
    pub text: Option<String>,
}

/// PGN 129802: a safety text for everybody.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AisSafetyBroadcast {
    /// The header (message type 14).
    pub header: AisHeader,
    /// The text.
    pub text: Option<String>,
}

/// PGN 129813: a long range position report.
#[derive(Debug, Clone, PartialEq)]
pub struct AisLongRange {
    /// The header (message type 27).
    pub header: AisHeader,
    /// Where it is; `None` when either coordinate is unknown or out of range.
    pub position: Option<Position>,
    /// True when the position is accurate to 10 m or better.
    pub high_accuracy: Option<bool>,
    /// RAIM in use.
    pub raim: Option<bool>,
    /// Navigation status.
    pub nav_status: Option<NavStatus>,
    /// True when the position was less than 5 seconds old when it was sent.
    pub current_position: Option<bool>,
    /// Course over ground, from 0 up to a full turn.
    pub course: Option<Angle>,
    /// Speed over ground, metres per second.
    pub speed: Option<f64>,
    /// The sequence number as sent.
    pub sequence_id: Option<u8>,
}

/// The typed value of a search, safety or long range message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::AisSarAircraftPositionReport(m) => {
            let c = common(Sent {
                latitude: m.latitude,
                longitude: m.longitude,
                accuracy: m.position_accuracy,
                raim: m.raim,
                time_stamp: m.time_stamp,
                course: m.cog,
                speed: m.sog,
                heading: None,
                sequence_id: None,
            });
            Typed::AisSarPosition(AisSarPosition {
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
                altitude: m.altitude,
                // The database's table is "Available" (0) and "Not available" (1).
                dte_available: flag(m.dte).map(|not_available| !not_available),
                communication_state: state_word(m.communication_state.as_ref()),
            })
        }
        Message::AisAddressedSafetyRelatedMessage(m) => {
            Typed::AisAddressedSafety(AisAddressedSafety {
                header: header(
                    m.message_id,
                    m.repeat_indicator,
                    m.source_id,
                    m.ais_transceiver_information,
                ),
                sequence_id: small(m.sequence_number),
                destination: mmsi(m.destination_id),
                retransmit: flag(m.retransmit_flag),
                text: ais_text(m.safety_related_text.as_ref()),
            })
        }
        Message::AisSafetyRelatedBroadcastMessage(m) => {
            Typed::AisSafetyBroadcast(AisSafetyBroadcast {
                header: header(
                    m.message_id,
                    m.repeat_indicator,
                    m.source_id,
                    m.ais_transceiver_information,
                ),
                text: ais_text(m.safety_related_text.as_ref()),
            })
        }
        Message::AisLongRangeBroadcastMessage(m) => Typed::AisLongRange(AisLongRange {
            header: header(
                m.message_id,
                m.repeat_indicator,
                m.user_id,
                m.ais_transceiver_information,
            ),
            position: m
                .latitude
                .zip(m.longitude)
                .and_then(|(latitude, longitude)| position_in_range(latitude, longitude)),
            high_accuracy: flag(m.position_accuracy),
            raim: flag(m.raim),
            nav_status: named(m.nav_status, nav_status),
            // One bit, which the database gives no names: 0 is a fresh position, as in type 27.
            current_position: m.position_latency.map(|late| late == 0),
            course: unsigned_angle(m.cog),
            speed: m.sog.filter(|s| *s >= 0.0),
            sequence_id: small(m.sequence_id),
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
