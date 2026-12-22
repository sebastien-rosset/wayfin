//! DSC and DSE: digital selective calling as a VHF radio reports it to a plotter.
//!
//! Spec: `specs/0034-nmea0183-dsc-dse.md`. Pure: no I/O, never panics. The sentences are decoded as
//! received (fields validated, kept as sent); what a code means is worked out by the methods here,
//! and only where two sources agree. Nothing here reaches an alarm or the autopilot.

use geodesy::Position;

use super::parse::Talker;

/// The kind of call, from the format specifier (ITU symbol without its leading 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// 02: a call to the ships in a geographic area.
    Area,
    /// 12: a distress alert.
    Distress,
    /// 14: a call to a group of ships.
    Group,
    /// 16: a call to all ships.
    AllShips,
    /// 20: a call to one station.
    Individual,
    /// 23: a call to one station, automatic service.
    IndividualAutomatic,
    /// Any other code.
    Other(u8),
}

/// The category of a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// 00.
    Routine,
    /// 08.
    Safety,
    /// 10.
    Urgency,
    /// 12.
    Distress,
    /// Any other code.
    Other(u8),
}

/// The nature of a distress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nature {
    /// 00.
    FireOrExplosion,
    /// 01.
    Flooding,
    /// 02.
    Collision,
    /// 03.
    Grounding,
    /// 04: listing, in danger of capsizing.
    Listing,
    /// 05.
    Sinking,
    /// 06: disabled and adrift.
    DisabledAdrift,
    /// 07.
    Undesignated,
    /// 08.
    AbandoningShip,
    /// 09: piracy or armed robbery.
    Piracy,
    /// 10.
    ManOverboard,
    /// Any other code.
    Other(u8),
}

/// How the call ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndOfSequence {
    /// `R`: an acknowledgement is requested.
    AcknowledgementRequested,
    /// `B`: this is the answer to a call that asked for one.
    Acknowledgement,
    /// `S`: the end of any other call.
    Other,
}

/// What a position field says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PositionFix {
    /// A position, to the minute (or to a ten-thousandth of a minute with a DSE).
    Known(Position),
    /// The sender had none (ten nines).
    NotAvailable,
}

/// A time of day, UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HourMinute {
    /// 0 to 23.
    pub hour: u8,
    /// 0 to 59.
    pub minute: u8,
}

/// What a time field says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeFix {
    /// A time.
    Known(HourMinute),
    /// The sender had none (`8888`).
    NotAvailable,
}

/// One DSC sentence, fields as sent (SPEC-0034).
#[derive(Debug, Clone, PartialEq)]
pub struct Dsc {
    /// Talker.
    pub talker: Talker,
    /// Field 0: the format specifier code.
    pub format_code: Option<u8>,
    /// Field 1: the address, 9 or 10 digits.
    pub address: Option<String>,
    /// Field 2: the category code.
    pub category_code: Option<u8>,
    /// Field 3: the nature of distress, or the first telecommand.
    pub first_code: Option<u8>,
    /// Field 4: the type of communication, or the second telecommand.
    pub second_code: Option<u8>,
    /// Field 5: a position, or a channel or a frequency.
    pub position_field: Option<String>,
    /// Field 6: a time, or a telephone number.
    pub time_field: Option<String>,
    /// Field 7: the MMSI of the vessel in distress, 9 or 10 digits.
    pub distress_mmsi: Option<String>,
    /// Field 8: the nature of distress code of a relay or an acknowledgement.
    pub nature_code: Option<u8>,
    /// Field 9: how the call ends.
    pub end_of_sequence: Option<EndOfSequence>,
    /// Field 10: a DSE follows.
    pub expansion: bool,
}

/// One data set of a DSE: a code and its data, as sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataSet {
    /// The code, 0 for the enhanced position.
    pub code: Option<u8>,
    /// The data.
    pub data: Option<String>,
}

/// One DSE sentence, fields as sent (SPEC-0034).
#[derive(Debug, Clone, PartialEq)]
pub struct Dse {
    /// Talker.
    pub talker: Talker,
    /// Sentences in the set, 1 to 9.
    pub total: u8,
    /// This sentence's number, 1 to the total.
    pub number: u8,
    /// The flag letter.
    pub flag: Option<char>,
    /// The address, as in the DSC.
    pub address: Option<String>,
    /// The data sets.
    pub sets: Vec<DataSet>,
}

/// The part of a position below the minute, from a DSE.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnhancedPosition {
    /// Latitude minutes beyond the DSC's whole minute, 0 to 0.9999.
    pub latitude_minutes: f64,
    /// Longitude minutes beyond the DSC's whole minute, 0 to 0.9999.
    pub longitude_minutes: f64,
}

impl Format {
    /// The format of a code.
    pub fn from_code(_code: u8) -> Self {
        Self::Other(255)
    }
}

impl Category {
    /// The category of a code.
    pub fn from_code(_code: u8) -> Self {
        Self::Other(255)
    }
}

impl Nature {
    /// The nature of a code.
    pub fn from_code(_code: u8) -> Self {
        Self::Other(255)
    }
}

/// The MMSI inside an address: its first nine digits, when the address has ten and the tenth is `0`.
pub fn address_mmsi(_address: &str) -> Option<&str> {
    None
}

impl Dsc {
    /// The kind of call.
    pub fn format(&self) -> Option<Format> {
        None
    }

    /// The category.
    pub fn category(&self) -> Option<Category> {
        None
    }

    /// The MMSI of the caller.
    pub fn address_mmsi(&self) -> Option<&str> {
        None
    }

    /// The nature of the distress: field 3 of a distress alert, field 8 of any other call.
    pub fn nature_of_distress(&self) -> Option<Nature> {
        None
    }

    /// The first telecommand: field 3 of a call that is not a distress alert.
    pub fn first_telecommand(&self) -> Option<u8> {
        None
    }

    /// Whether the first telecommand is a distress acknowledgement (10).
    pub fn is_distress_acknowledgement(&self) -> bool {
        false
    }

    /// Whether this is a distress alert that cancels the sender's own alert: the format is distress
    /// and the distress MMSI is the caller's own.
    pub fn is_self_cancel(&self) -> bool {
        false
    }

    /// Whether fields 5 and 6 are a position and a time: a distress alert, or a first telecommand 21.
    pub fn carries_position(&self) -> bool {
        false
    }

    /// The position, to the minute, for a call that carries one.
    pub fn position(&self) -> Option<PositionFix> {
        None
    }

    /// The time, for a call that carries a position.
    pub fn time(&self) -> Option<TimeFix> {
        None
    }

    /// The position refined by a DSE of the same address that has an enhanced position.
    pub fn position_with(&self, _dse: &Dse) -> Option<PositionFix> {
        None
    }

    /// The end of sequence as it was sent.
    pub fn end(&self) -> Option<EndOfSequence> {
        self.end_of_sequence
    }
}

impl Dse {
    /// The enhanced position of the data set with code 0, when its data is eight digits.
    pub fn enhanced_position(&self) -> Option<EnhancedPosition> {
        None
    }
}

#[cfg(test)]
mod tests;
