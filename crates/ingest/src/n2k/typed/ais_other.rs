//! Typed values of the other AIS messages that a chartplotter shows (SPEC-0080): the report of a
//! search-and-rescue aircraft, the two safety texts and the long range report.
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a report does not transmit anything: nothing here reaches an AIS transponder.

use geodesy::{Angle, Position};

use crate::nmea0183::ais::{Mmsi, NavStatus, TimeStamp};

use super::ais::{AisTransceiver, common, communication_state, nav_status, transceiver};
use super::ais_static::{AisHeader, header, mmsi};
use super::gnss::{byte, lookup};
use super::satellites::text;
use super::steering::yes_no;
use super::{Decoded, code, number, position_in_range, unsigned_angle};

/// PGN 129798: the position of a search-and-rescue aircraft.
#[derive(Debug, Clone, PartialEq)]
pub struct AisSarPosition {
    /// The AIS message type as sent (9).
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
    /// Altitude in metres, as sent.
    pub altitude: Option<f64>,
    /// True when the data terminal is available.
    pub dte_available: Option<bool>,
    /// The 19 bits of the communication state, as sent.
    pub communication_state: Option<u32>,
    /// How the message came.
    pub transceiver: Option<AisTransceiver>,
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

/// A safety text as NMEA 0183 reads it: it ends at the first `@`, and the spaces that pad it are not
/// part of it.
fn safety_text(d: &Decoded<'_>) -> Option<String> {
    let sent = text(d, "safetyRelatedText")?;
    let end = sent.find('@').unwrap_or(sent.len());
    let trimmed = sent[..end].trim_end_matches(' ');
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

pub(super) fn sar(d: &Decoded<'_>) -> AisSarPosition {
    let c = common(d);
    AisSarPosition {
        message_type: c.message_type,
        repeat: c.repeat,
        mmsi: c.mmsi,
        position: c.position,
        high_accuracy: c.high_accuracy,
        raim: c.raim,
        time_stamp: c.time_stamp,
        course: c.course,
        speed: c.speed,
        altitude: number(d, "altitude"),
        // The database's table is "Available" (0) and "Not available" (1).
        dte_available: yes_no(d, "dte").map(|not_available| !not_available),
        communication_state: communication_state(d),
        transceiver: transceiver(d),
    }
}

pub(super) fn addressed_safety(d: &Decoded<'_>) -> AisAddressedSafety {
    AisAddressedSafety {
        header: header(d, "sourceId"),
        sequence_id: byte(d, "sequenceNumber"),
        destination: mmsi(d, "destinationId"),
        retransmit: yes_no(d, "retransmitFlag"),
        text: safety_text(d),
    }
}

pub(super) fn safety_broadcast(d: &Decoded<'_>) -> AisSafetyBroadcast {
    AisSafetyBroadcast {
        header: header(d, "sourceId"),
        text: safety_text(d),
    }
}

pub(super) fn long_range(d: &Decoded<'_>) -> AisLongRange {
    let position = match (number(d, "latitude"), number(d, "longitude")) {
        (Some(latitude), Some(longitude)) => position_in_range(latitude, longitude),
        _ => None,
    };
    AisLongRange {
        header: header(d, "userId"),
        position,
        high_accuracy: yes_no(d, "positionAccuracy"),
        raim: yes_no(d, "raim"),
        nav_status: lookup(d, "navStatus", nav_status),
        // One bit, which the database gives no names: 0 is a fresh position, as in type 27.
        current_position: number(d, "positionLatency").map(|late| late == 0.0),
        course: unsigned_angle(number(d, "cog")),
        speed: number(d, "sog").filter(|s| *s >= 0.0),
        sequence_id: byte(d, "sequenceId"),
    }
}

#[cfg(test)]
mod tests;
