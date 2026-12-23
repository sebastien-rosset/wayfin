//! Typed values of the AIS static data and the UTC report on the bus (SPEC-0047).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a report does not transmit anything: nothing here reaches an AIS transponder.

use crate::nmea0183::ais::{Epfd, Mmsi};
use geodesy::Position;

use super::ais::{AisTransceiver, communication_state, transceiver};
use super::ais_extra::{AisDimensions, byte_code, distance, epfd};
use super::gnss::{UtcStamp, byte, lookup, utc_of};
use super::satellites::ais_text;
use super::steering::yes_no;
use super::{Decoded, code, number, position_in_range};

/// What every AIS message says about itself (Decision 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AisHeader {
    /// The AIS message type as sent.
    pub message_type: Option<u8>,
    /// The repeat indicator as sent, 0 to 3.
    pub repeat: Option<u8>,
    /// Who sent it.
    pub mmsi: Option<Mmsi>,
    /// How the message came.
    pub transceiver: Option<AisTransceiver>,
}

/// PGN 129793: a base station's UTC and date report.
#[derive(Debug, Clone, PartialEq)]
pub struct AisUtcReport {
    /// The header (message type 4 or 11).
    pub header: AisHeader,
    /// Where the station is; `None` when either coordinate is unknown or out of range.
    pub position: Option<Position>,
    /// True when the position is accurate to 10 m or better.
    pub high_accuracy: Option<bool>,
    /// RAIM in use.
    pub raim: Option<bool>,
    /// The date and the time of day the station reports.
    pub time: UtcStamp,
    /// The position fixing device.
    pub epfd: Option<Epfd>,
    /// The sequence number as sent.
    pub sequence_id: Option<u8>,
    /// The 19 bits of the communication state, as sent.
    pub communication_state: Option<u32>,
}

/// PGN 129794: static and voyage related data of a class A ship.
#[derive(Debug, Clone, PartialEq)]
pub struct AisClassAStatic {
    /// The header (message type 5).
    pub header: AisHeader,
    /// The IMO number as sent.
    pub imo_number: Option<u32>,
    /// The call sign.
    pub call_sign: Option<String>,
    /// The vessel's name.
    pub name: Option<String>,
    /// Ship and cargo type as sent.
    pub ship_type: Option<u8>,
    /// The size.
    pub dimensions: AisDimensions,
    /// The position fixing device.
    pub epfd: Option<Epfd>,
    /// The estimated time of arrival.
    pub eta: UtcStamp,
    /// The draught in metres.
    pub draft: Option<f64>,
    /// The destination.
    pub destination: Option<String>,
    /// The AIS version, 0 to 3.
    pub ais_version: Option<u8>,
    /// True when the data terminal is available.
    pub dte_available: Option<bool>,
    /// The sequence number as sent.
    pub sequence_id: Option<u8>,
}

/// PGN 129809: the name of a class B vessel (message 24 part A).
#[derive(Debug, Clone, PartialEq)]
pub struct AisClassBStaticA {
    /// The header (message type 24).
    pub header: AisHeader,
    /// The vessel's name.
    pub name: Option<String>,
    /// The sequence number as sent.
    pub sequence_id: Option<u8>,
}

/// PGN 129810: the type, size and call sign of a class B vessel (message 24 part B).
#[derive(Debug, Clone, PartialEq)]
pub struct AisClassBStaticB {
    /// The header (message type 24).
    pub header: AisHeader,
    /// Ship and cargo type as sent.
    pub ship_type: Option<u8>,
    /// The vendor's identifier.
    pub vendor_id: Option<String>,
    /// The call sign.
    pub call_sign: Option<String>,
    /// The size.
    pub dimensions: AisDimensions,
    /// The mother ship of an auxiliary craft.
    pub mothership: Option<Mmsi>,
    /// The position fixing device.
    pub epfd: Option<Epfd>,
    /// The sequence number as sent.
    pub sequence_id: Option<u8>,
}

/// The header, whose MMSI is in the field named.
pub(super) fn header(d: &Decoded<'_>, sender: &str) -> AisHeader {
    AisHeader {
        message_type: byte_code(d, "messageId"),
        repeat: byte_code(d, "repeatIndicator"),
        mmsi: mmsi(d, sender),
        transceiver: transceiver(d),
    }
}

/// An MMSI as sent; `None` when the field is unknown.
pub(super) fn mmsi(d: &Decoded<'_>, id: &str) -> Option<Mmsi> {
    code(d, id).and_then(|c| u32::try_from(c).ok()).map(Mmsi)
}

fn dimensions(d: &Decoded<'_>) -> AisDimensions {
    AisDimensions {
        length: distance(d, "length"),
        beam: distance(d, "beam"),
        from_starboard: distance(d, "positionReferenceFromStarboard"),
        from_bow: distance(d, "positionReferenceFromBow"),
    }
}

pub(super) fn utc_report(d: &Decoded<'_>) -> AisUtcReport {
    let position = match (number(d, "latitude"), number(d, "longitude")) {
        (Some(latitude), Some(longitude)) => position_in_range(latitude, longitude),
        _ => None,
    };
    AisUtcReport {
        header: header(d, "userId"),
        position,
        high_accuracy: yes_no(d, "positionAccuracy"),
        raim: yes_no(d, "raim"),
        time: utc_of(d, "positionDate", "positionTime"),
        epfd: lookup(d, "gnssType", epfd),
        sequence_id: byte(d, "sequenceId"),
        communication_state: communication_state(d),
    }
}

pub(super) fn class_a_static(d: &Decoded<'_>) -> AisClassAStatic {
    AisClassAStatic {
        header: header(d, "userId"),
        imo_number: number(d, "imoNumber").and_then(|n| u32::try_from(n as u64).ok()),
        call_sign: ais_text(d, "callsign"),
        name: ais_text(d, "name"),
        ship_type: byte_code(d, "typeOfShip"),
        dimensions: dimensions(d),
        epfd: lookup(d, "gnssType", epfd),
        eta: utc_of(d, "etaDate", "etaTime"),
        draft: distance(d, "draft"),
        destination: ais_text(d, "destination"),
        ais_version: lookup(d, "aisVersionIndicator", |c| {
            u8::try_from(c).ok().filter(|v| *v <= 3)
        }),
        // The database's table is "Available" (0) and "Not available" (1).
        dte_available: yes_no(d, "dte").map(|not_available| !not_available),
        sequence_id: byte(d, "sequenceId"),
    }
}

pub(super) fn class_b_static_a(d: &Decoded<'_>) -> AisClassBStaticA {
    AisClassBStaticA {
        header: header(d, "userId"),
        name: ais_text(d, "name"),
        sequence_id: byte(d, "sequenceId"),
    }
}

pub(super) fn class_b_static_b(d: &Decoded<'_>) -> AisClassBStaticB {
    AisClassBStaticB {
        header: header(d, "userId"),
        ship_type: byte_code(d, "typeOfShip"),
        vendor_id: ais_text(d, "vendorId"),
        call_sign: ais_text(d, "callsign"),
        dimensions: dimensions(d),
        mothership: mmsi(d, "mothershipUserId"),
        epfd: lookup(d, "gnssType", epfd),
        sequence_id: byte(d, "sequenceId"),
    }
}

#[cfg(test)]
mod tests;
