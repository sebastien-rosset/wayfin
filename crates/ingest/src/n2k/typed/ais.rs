//! Typed values of the AIS position reports on the bus (SPEC-0045).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading a report does not transmit anything: nothing here reaches an AIS transponder.

use geodesy::{Angle, Position};

use crate::nmea0183::ais::{Maneuver, Mmsi, NavStatus, TimeStamp};

use super::Decoded;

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
}

pub(super) fn class_a(_d: &Decoded<'_>) -> AisClassAPosition {
    AisClassAPosition {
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
        rate_of_turn: None,
        nav_status: None,
        maneuver: None,
        sequence_id: None,
    }
}

pub(super) fn class_b(_d: &Decoded<'_>) -> AisClassBPosition {
    AisClassBPosition {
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
        sequence_id: None,
        carrier_sense: None,
        has_display: None,
        has_dsc: None,
        whole_band: None,
        accepts_message_22: None,
        assigned: None,
    }
}

#[cfg(test)]
mod tests;
