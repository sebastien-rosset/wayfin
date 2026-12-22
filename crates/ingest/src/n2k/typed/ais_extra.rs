//! Typed values of the AIS class B extended position report and the AtoN report (SPEC-0046).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a report does not transmit anything: nothing here reaches an AIS transponder.

use geodesy::{Angle, Position};

use crate::nmea0183::ais::{Epfd, Mmsi, TimeStamp};

use super::Decoded;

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
}

pub(super) fn class_b_extended(_d: &Decoded<'_>) -> AisClassBExtended {
    AisClassBExtended {
        message_type: None,
        repeat: None,
        mmsi: None,
        position: None,
        high_accuracy: None,
        raim: None,
        time_stamp: None,
        course: None,
        speed: None,
        heading: None,
        ship_type: None,
        dimensions: AisDimensions {
            length: None,
            beam: None,
            from_starboard: None,
            from_bow: None,
        },
        epfd: None,
        name: None,
        dte_available: None,
        assigned: None,
    }
}

pub(super) fn aton_report(_d: &Decoded<'_>) -> AisAtonReport {
    AisAtonReport {
        message_type: None,
        repeat: None,
        mmsi: None,
        position: None,
        high_accuracy: None,
        raim: None,
        time_stamp: None,
        length: None,
        beam: None,
        from_starboard_edge: None,
        from_north_edge: None,
        aton_type: None,
        off_position: None,
        virtual_aton: None,
        assigned: None,
        epfd: None,
        status: None,
        name: None,
    }
}

#[cfg(test)]
mod tests;
