//! Typed values of the AIS static data and the UTC report on the bus (SPEC-0047).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a report does not transmit anything: nothing here reaches an AIS transponder.

use crate::nmea0183::ais::{Epfd, Mmsi};
use geodesy::Position;

use super::Decoded;
use super::ais_extra::AisDimensions;
use super::gnss::UtcStamp;

/// The first three fields of every AIS message (Decision 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AisHeader {
    /// The AIS message type as sent.
    pub message_type: Option<u8>,
    /// The repeat indicator as sent, 0 to 3.
    pub repeat: Option<u8>,
    /// Who sent it.
    pub mmsi: Option<Mmsi>,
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

fn no_header() -> AisHeader {
    AisHeader {
        message_type: None,
        repeat: None,
        mmsi: None,
    }
}

fn no_dimensions() -> AisDimensions {
    AisDimensions {
        length: None,
        beam: None,
        from_starboard: None,
        from_bow: None,
    }
}

fn no_time() -> UtcStamp {
    UtcStamp {
        days: None,
        seconds: None,
    }
}

pub(super) fn utc_report(_d: &Decoded<'_>) -> AisUtcReport {
    AisUtcReport {
        header: no_header(),
        position: None,
        high_accuracy: None,
        raim: None,
        time: no_time(),
        epfd: None,
        sequence_id: None,
    }
}

pub(super) fn class_a_static(_d: &Decoded<'_>) -> AisClassAStatic {
    AisClassAStatic {
        header: no_header(),
        imo_number: None,
        call_sign: None,
        name: None,
        ship_type: None,
        dimensions: no_dimensions(),
        epfd: None,
        eta: no_time(),
        draft: None,
        destination: None,
        ais_version: None,
        dte_available: None,
        sequence_id: None,
    }
}

pub(super) fn class_b_static_a(_d: &Decoded<'_>) -> AisClassBStaticA {
    AisClassBStaticA {
        header: no_header(),
        name: None,
        sequence_id: None,
    }
}

pub(super) fn class_b_static_b(_d: &Decoded<'_>) -> AisClassBStaticB {
    AisClassBStaticB {
        header: no_header(),
        ship_type: None,
        vendor_id: None,
        call_sign: None,
        dimensions: no_dimensions(),
        mothership: None,
        epfd: None,
        sequence_id: None,
    }
}

#[cfg(test)]
mod tests;
