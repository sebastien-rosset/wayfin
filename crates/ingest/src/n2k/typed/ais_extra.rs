//! Typed values of the AIS class B extended position report and the AtoN report (SPEC-0046).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a report does not transmit anything: nothing here reaches an AIS transponder.

use super::ais::{Sent, common, flag, named};
use super::ais_static::{AisHeader, header};
use super::messages::{Message, Named};
use super::satellites::ais_text;
use super::{Typed, small};
use geodesy::{Angle, Position};

use crate::nmea0183::ais::{Epfd, TimeStamp};

/// The size of a class B vessel as the bus sends it, in metres.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AisDimensions {
    /// Overall length.
    pub length: Option<f64>,
    /// Overall beam.
    pub beam: Option<f64>,
    /// Distance of the position reference from the starboard side.
    pub from_starboard: Option<f64>,
    /// Distance of the position reference from the bow.
    pub from_bow: Option<f64>,
}

/// PGN 129040: an extended class B position report.
#[derive(Debug, Clone, PartialEq)]
pub struct AisClassBExtended {
    /// The header (message type 19).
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
    /// Ship and cargo type as sent.
    pub ship_type: Option<u8>,
    /// The size.
    pub dimensions: AisDimensions,
    /// The position fixing device.
    pub epfd: Option<Epfd>,
    /// The vessel's name.
    pub name: Option<String>,
    /// True when the data terminal is available.
    pub dte_available: Option<bool>,
    /// Mode: true when assigned, false when autonomous.
    pub assigned: Option<bool>,
}

/// PGN 129041: an aid-to-navigation report.
#[derive(Debug, Clone, PartialEq)]
pub struct AisAtonReport {
    /// The header (message type 21).
    pub header: AisHeader,
    /// Where it is; `None` when either coordinate is unknown or out of range.
    pub position: Option<Position>,
    /// True when the position is accurate to 10 m or better.
    pub high_accuracy: Option<bool>,
    /// RAIM in use.
    pub raim: Option<bool>,
    /// The second of the UTC minute, or why there is none.
    pub time_stamp: Option<TimeStamp>,
    /// Length (or diameter) in metres.
    pub length: Option<f64>,
    /// Beam (or diameter) in metres.
    pub beam: Option<f64>,
    /// Distance of the position reference from the starboard edge, metres.
    pub from_starboard_edge: Option<f64>,
    /// Distance of the position reference from the edge that faces true north, metres.
    pub from_north_edge: Option<f64>,
    /// The aid's type, 0 to 31, as sent.
    pub aton_type: Option<u8>,
    /// A floating aid off its position; `None` unless the time stamp is a second (Decision 3).
    pub off_position: Option<bool>,
    /// A virtual aid: no physical aid is there.
    pub virtual_aton: Option<bool>,
    /// Mode: true when assigned.
    pub assigned: Option<bool>,
    /// The position fixing device.
    pub epfd: Option<Epfd>,
    /// The status byte as sent (Decision 4).
    pub status: Option<u8>,
    /// The aid's name.
    pub name: Option<String>,
}

/// The position fixing device of a code: the same as in NMEA 0183 (SPEC-0080 criterion 4). The codes
/// 14 and 15 do not get here: the database keeps them for "no value" (Decision 1).
pub(super) fn epfd(code: u64) -> Option<Epfd> {
    u8::try_from(code).ok().map(Epfd::from_code)
}

pub(super) fn distance(sent: Option<f64>) -> Option<f64> {
    sent.filter(|m| *m >= 0.0)
}

pub(super) fn byte_code(sent: Option<Named>) -> Option<u8> {
    small(sent.map(|s| s.code))
}

/// The typed value of an extended or aid to navigation report. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::AisClassBExtendedPositionReport(m) => {
            let c = common(Sent {
                latitude: m.latitude,
                longitude: m.longitude,
                accuracy: m.position_accuracy,
                raim: m.raim,
                time_stamp: m.time_stamp,
                course: m.cog,
                speed: m.sog,
                heading: m.true_heading,
                sequence_id: None,
            });
            Typed::AisClassBExtended(AisClassBExtended {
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
                ship_type: byte_code(m.type_of_ship),
                dimensions: AisDimensions {
                    length: distance(m.length),
                    beam: distance(m.beam),
                    from_starboard: distance(m.position_reference_from_starboard),
                    from_bow: distance(m.position_reference_from_bow),
                },
                epfd: named(m.gnss_type, epfd),
                name: ais_text(m.name.as_ref()),
                // The database's table is "Available" (0) and "Not available" (1).
                dte_available: flag(m.dte).map(|not_available| !not_available),
                assigned: flag(m.ais_mode),
            })
        }
        Message::AisAidsToNavigationAtonReport(m) => {
            let c = common(Sent {
                latitude: m.latitude,
                longitude: m.longitude,
                accuracy: m.position_accuracy,
                raim: m.raim,
                time_stamp: m.time_stamp,
                course: None,
                speed: None,
                heading: None,
                sequence_id: None,
            });
            // The flag is not valid unless the time stamp is a second (Decision 3).
            let off_position = match c.time_stamp {
                Some(TimeStamp::Second(_)) => flag(m.off_position_indicator),
                _ => None,
            };
            Typed::AisAtonReport(AisAtonReport {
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
                length: distance(m.length_diameter),
                beam: distance(m.beam_diameter),
                from_starboard_edge: distance(m.position_reference_from_starboard_edge),
                from_north_edge: distance(m.position_reference_from_true_north_facing_edge),
                aton_type: byte_code(m.aton_type),
                off_position,
                virtual_aton: flag(m.virtual_aton_flag),
                assigned: flag(m.assigned_mode_flag),
                epfd: named(m.position_fixing_device_type, epfd),
                status: match m.aton_status.as_deref() {
                    Some([b]) => Some(*b),
                    _ => None,
                },
                name: ais_text(m.aton_name.as_ref()),
            })
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
