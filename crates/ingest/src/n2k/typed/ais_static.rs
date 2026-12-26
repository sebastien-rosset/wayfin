//! Typed values of the AIS static data and the UTC report on the bus (SPEC-0047).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a report does not transmit anything: nothing here reaches an AIS transponder.

use super::ais::{AisTransceiver, flag, named, state_word, transceiver_of};
use super::ais_extra::{AisDimensions, byte_code, distance, epfd};
use super::gnss::{UtcStamp, utc_from};
use super::messages::{Message, Named};
use super::satellites::ais_text;
use super::{Typed, position_in_range, small};
use crate::nmea0183::ais::{Epfd, Mmsi};
use geodesy::Position;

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

pub(super) fn header(
    message_id: Option<Named>,
    repeat: Option<Named>,
    sender: Option<u64>,
    transceiver: Option<Named>,
) -> AisHeader {
    AisHeader {
        message_type: byte_code(message_id),
        repeat: byte_code(repeat),
        mmsi: mmsi(sender),
        transceiver: named(transceiver, transceiver_of),
    }
}

impl AisHeader {
    /// 62 is out of range and 63 unknown.
    pub(super) fn known_type(mut self) -> Self {
        self.message_type = self.message_type.filter(|t| *t < 62);
        self
    }
}

pub(super) fn mmsi(sent: Option<u64>) -> Option<Mmsi> {
    small(sent).map(Mmsi)
}

fn dimensions(
    length: Option<f64>,
    beam: Option<f64>,
    starboard: Option<f64>,
    bow: Option<f64>,
) -> AisDimensions {
    AisDimensions {
        length: distance(length),
        beam: distance(beam),
        from_starboard: distance(starboard),
        from_bow: distance(bow),
    }
}

/// The typed value of a static or base station report. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::AisUtcAndDateReport(m) => Typed::AisUtcReport(AisUtcReport {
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
            time: utc_from(m.position_date, m.position_time),
            epfd: named(m.gnss_type, epfd),
            sequence_id: small(m.sequence_id),
            communication_state: state_word(m.communication_state.as_ref()),
        }),
        Message::AisClassAStaticAndVoyageRelatedData(m) => {
            Typed::AisClassAStatic(AisClassAStatic {
                header: header(
                    m.message_id,
                    m.repeat_indicator,
                    m.user_id,
                    m.ais_transceiver_information,
                ),
                imo_number: small(m.imo_number),
                call_sign: ais_text(m.callsign.as_ref()),
                name: ais_text(m.name.as_ref()),
                ship_type: byte_code(m.type_of_ship),
                dimensions: dimensions(
                    m.length,
                    m.beam,
                    m.position_reference_from_starboard,
                    m.position_reference_from_bow,
                ),
                epfd: named(m.gnss_type, epfd),
                eta: utc_from(m.eta_date, m.eta_time),
                draft: distance(m.draft),
                destination: ais_text(m.destination.as_ref()),
                ais_version: named(m.ais_version_indicator, |c| {
                    u8::try_from(c).ok().filter(|v| *v <= 3)
                }),
                // The database's table is "Available" (0) and "Not available" (1).
                dte_available: flag(m.dte).map(|not_available| !not_available),
                sequence_id: small(m.sequence_id),
            })
        }
        Message::AisClassBStaticDataMsg24PartA(m) => Typed::AisClassBStaticA(AisClassBStaticA {
            header: header(
                m.message_id,
                m.repeat_indicator,
                m.user_id,
                m.ais_transceiver_information,
            ),
            name: ais_text(m.name.as_ref()),
            sequence_id: small(m.sequence_id),
        }),
        Message::AisClassBStaticDataMsg24PartB(m) => Typed::AisClassBStaticB(AisClassBStaticB {
            header: header(
                m.message_id,
                m.repeat_indicator,
                m.user_id,
                m.ais_transceiver_information,
            ),
            ship_type: byte_code(m.type_of_ship),
            vendor_id: ais_text(m.vendor_id.as_ref()),
            call_sign: ais_text(m.callsign.as_ref()),
            dimensions: dimensions(
                m.length,
                m.beam,
                m.position_reference_from_starboard,
                m.position_reference_from_bow,
            ),
            mothership: mmsi(m.mothership_user_id),
            epfd: named(m.gnss_type, epfd),
            sequence_id: small(m.sequence_id),
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
