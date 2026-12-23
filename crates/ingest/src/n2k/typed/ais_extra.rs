//! Typed values of the AIS class B extended position report and the AtoN report (SPEC-0046).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a report does not transmit anything: nothing here reaches an AIS transponder.

use geodesy::{Angle, Position};

use crate::nmea0183::ais::{Epfd, Mmsi, TimeStamp};

use super::ais::common;
use super::ais::{AisTransceiver, transceiver};
use super::gnss::lookup;
use super::satellites::ais_text;
use super::steering::yes_no;
use super::{Decoded, Value, number, unsigned_angle};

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
    /// The AIS message type as sent (19).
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
    /// How the message came.
    pub transceiver: Option<AisTransceiver>,
}

/// PGN 129041: an aid-to-navigation report.
#[derive(Debug, Clone, PartialEq)]
pub struct AisAtonReport {
    /// The AIS message type as sent (21).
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
    /// How the message came.
    pub transceiver: Option<AisTransceiver>,
}

/// A distance in metres: not negative.
pub(super) fn distance(d: &Decoded<'_>, id: &str) -> Option<f64> {
    number(d, id).filter(|m| *m >= 0.0)
}

/// The position fixing device of a code: the same as in NMEA 0183 (SPEC-0080 criterion 4). The codes
/// 14 and 15 do not get here: the database keeps them for "no value" (Decision 1).
pub(super) fn epfd(code: u64) -> Option<Epfd> {
    u8::try_from(code).ok().map(Epfd::from_code)
}

pub(super) fn class_b_extended(d: &Decoded<'_>) -> AisClassBExtended {
    let c = common(d);
    AisClassBExtended {
        message_type: c.message_type,
        repeat: c.repeat,
        mmsi: c.mmsi,
        position: c.position,
        high_accuracy: c.high_accuracy,
        raim: c.raim,
        time_stamp: c.time_stamp,
        course: c.course,
        speed: c.speed,
        heading: unsigned_angle(number(d, "trueHeading")),
        ship_type: byte_code(d, "typeOfShip"),
        dimensions: AisDimensions {
            length: distance(d, "length"),
            beam: distance(d, "beam"),
            from_starboard: distance(d, "positionReferenceFromStarboard"),
            from_bow: distance(d, "positionReferenceFromBow"),
        },
        epfd: lookup(d, "gnssType", epfd),
        name: ais_text(d, "name"),
        // The database's table is "Available" (0) and "Not available" (1).
        dte_available: yes_no(d, "dte").map(|not_available| !not_available),
        assigned: yes_no(d, "aisMode"),
        transceiver: transceiver(d),
    }
}

pub(super) fn aton_report(d: &Decoded<'_>) -> AisAtonReport {
    let c = common(d);
    // The flag is not valid unless the time stamp is a second (Decision 3).
    let off_position = match c.time_stamp {
        Some(TimeStamp::Second(_)) => yes_no(d, "offPositionIndicator"),
        _ => None,
    };
    AisAtonReport {
        message_type: c.message_type,
        repeat: c.repeat,
        mmsi: c.mmsi,
        position: c.position,
        high_accuracy: c.high_accuracy,
        raim: c.raim,
        time_stamp: c.time_stamp,
        length: distance(d, "lengthDiameter"),
        beam: distance(d, "beamDiameter"),
        from_starboard_edge: distance(d, "positionReferenceFromStarboardEdge"),
        from_north_edge: distance(d, "positionReferenceFromTrueNorthFacingEdge"),
        aton_type: byte_code(d, "atonType"),
        off_position,
        virtual_aton: yes_no(d, "virtualAtonFlag"),
        assigned: yes_no(d, "assignedModeFlag"),
        epfd: lookup(d, "positionFixingDeviceType", epfd),
        status: match d.fields.iter().find(|f| f.info.id == "atonStatus") {
            Some(f) => match f.value {
                Value::Bytes([b]) => Some(*b),
                _ => None,
            },
            None => None,
        },
        name: ais_text(d, "atonName"),
        transceiver: transceiver(d),
    }
}

/// A lookup code that fits a byte, as sent.
pub(super) fn byte_code(d: &Decoded<'_>, id: &str) -> Option<u8> {
    lookup(d, id, |c| u8::try_from(c).ok())
}

#[cfg(test)]
mod tests;
