//! DSC and DSE: digital selective calling as a VHF radio reports it to a plotter.
//!
//! Spec: `specs/0034-nmea0183-dsc-dse.md`. Pure: no I/O, never panics. The sentences are decoded as
//! received (fields validated, kept as sent); what a code means is worked out by the methods here,
//! from public sources (SPEC-0034, SPEC-0078). Nothing here reaches an alarm or the autopilot.

use geodesy::Position;

mod expansion;
mod pairing;
pub use expansion::{Datum, ExpansionValue, Hdop, PositionSource};
pub use pairing::{CallEvent, DscAssembler};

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

/// A telecommand: what a call asks for, or the subsequent communication of a distress call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Telecommand {
    /// 00: VHF FM telephony.
    FmTelephony,
    /// 01: VHF FM duplex telephony.
    FmDuplexTelephony,
    /// 03.
    Polling,
    /// 04.
    UnableToComply,
    /// 05.
    EndOfCall,
    /// 06.
    Data,
    /// 09: single sideband telephony.
    SsbTelephony,
    /// 10.
    DistressAcknowledgement,
    /// 12.
    DistressRelay,
    /// 13: teleprinter with forward error correction.
    FecTeleprinter,
    /// 15: teleprinter with repeat on request.
    ArqTeleprinter,
    /// 18.
    Test,
    /// 21: ship position or location registration.
    ShipPosition,
    /// 26.
    NoInformation,
    /// Any other code.
    Other(u8),
}

/// The second telecommand: mostly why a call cannot be met.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecondTelecommand {
    /// 00.
    NoReason,
    /// 01: congestion at the switching centre.
    Congestion,
    /// 02.
    Busy,
    /// 03.
    Queued,
    /// 04.
    StationBarred,
    /// 05.
    NoOperator,
    /// 06.
    OperatorUnavailable,
    /// 07.
    EquipmentDisabled,
    /// 08: cannot use the proposed channel.
    ChannelUnusable,
    /// 09: cannot use the proposed mode.
    ModeUnusable,
    /// 10: ships and aircraft of states not party to an armed conflict.
    NotPartyToConflict,
    /// 11: medical transport.
    MedicalTransport,
    /// 12: pay phone or public call office.
    PayPhone,
    /// 13.
    FaxOrData,
    /// 26.
    NoInformation,
    /// Any other code.
    Other(u8),
}

/// What a DSE data set holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpansionData {
    /// 00.
    EnhancedPosition,
    /// 01: source and datum of the position.
    PositionSource,
    /// 02: speed over ground.
    Speed,
    /// 03: course over ground.
    Course,
    /// 04: additional station identification.
    StationIdentification,
    /// 05: enhanced geographic area.
    GeographicArea,
    /// 06.
    PersonsOnBoard,
    /// Any other code.
    Other(u8),
}

impl DataSet {
    /// What the set holds.
    pub fn kind(&self) -> Option<ExpansionData> {
        self.code.map(ExpansionData::from_code)
    }
}

impl Telecommand {
    /// The meaning of a code.
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => Self::FmTelephony,
            1 => Self::FmDuplexTelephony,
            3 => Self::Polling,
            4 => Self::UnableToComply,
            5 => Self::EndOfCall,
            6 => Self::Data,
            9 => Self::SsbTelephony,
            10 => Self::DistressAcknowledgement,
            12 => Self::DistressRelay,
            13 => Self::FecTeleprinter,
            15 => Self::ArqTeleprinter,
            18 => Self::Test,
            21 => Self::ShipPosition,
            26 => Self::NoInformation,
            other => Self::Other(other),
        }
    }
}

impl SecondTelecommand {
    /// The meaning of a code.
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => Self::NoReason,
            1 => Self::Congestion,
            2 => Self::Busy,
            3 => Self::Queued,
            4 => Self::StationBarred,
            5 => Self::NoOperator,
            6 => Self::OperatorUnavailable,
            7 => Self::EquipmentDisabled,
            8 => Self::ChannelUnusable,
            9 => Self::ModeUnusable,
            10 => Self::NotPartyToConflict,
            11 => Self::MedicalTransport,
            12 => Self::PayPhone,
            13 => Self::FaxOrData,
            26 => Self::NoInformation,
            other => Self::Other(other),
        }
    }
}

impl ExpansionData {
    /// The meaning of a code.
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => Self::EnhancedPosition,
            1 => Self::PositionSource,
            2 => Self::Speed,
            3 => Self::Course,
            4 => Self::StationIdentification,
            5 => Self::GeographicArea,
            6 => Self::PersonsOnBoard,
            other => Self::Other(other),
        }
    }
}

impl Format {
    /// The format of a code.
    pub fn from_code(code: u8) -> Self {
        match code {
            2 => Self::Area,
            12 => Self::Distress,
            14 => Self::Group,
            16 => Self::AllShips,
            20 => Self::Individual,
            23 => Self::IndividualAutomatic,
            other => Self::Other(other),
        }
    }
}

impl Category {
    /// The category of a code.
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Routine,
            8 => Self::Safety,
            10 => Self::Urgency,
            12 => Self::Distress,
            other => Self::Other(other),
        }
    }
}

impl Nature {
    /// The nature of a code.
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => Self::FireOrExplosion,
            1 => Self::Flooding,
            2 => Self::Collision,
            3 => Self::Grounding,
            4 => Self::Listing,
            5 => Self::Sinking,
            6 => Self::DisabledAdrift,
            7 => Self::Undesignated,
            8 => Self::AbandoningShip,
            9 => Self::Piracy,
            10 => Self::ManOverboard,
            other => Self::Other(other),
        }
    }
}

/// The code of a distress alert's format specifier.
const DISTRESS: u8 = 12;
/// The first telecommand that asks for, or gives, the ship's position.
const SHIP_POSITION: u8 = 21;
/// The first telecommand that acknowledges a distress alert.
const DISTRESS_ACKNOWLEDGEMENT: u8 = 10;

fn all_digits(text: &str) -> bool {
    text.bytes().all(|b| b.is_ascii_digit())
}

/// The MMSI inside an address: nine digits, or ten with the tenth `0`.
pub fn address_mmsi(address: &str) -> Option<&str> {
    if !all_digits(address) {
        return None;
    }
    match address.len() {
        9 => Some(address),
        10 if address.ends_with('0') => address.get(..9),
        _ => None,
    }
}

/// The digits of `text[range]` as a number; `text` is all digits.
fn digits(text: &str, range: std::ops::Range<usize>) -> Option<u16> {
    text.get(range)?.parse().ok()
}

/// A position field taken apart: hemispheres and whole minutes.
struct Coded {
    south: bool,
    west: bool,
    latitude_degrees: u16,
    latitude_minutes: u16,
    longitude_degrees: u16,
    longitude_minutes: u16,
}

impl Coded {
    /// The ten digits of a position field, or `None` when they do not make a position. A latitude
    /// beyond 90 degrees is refused later, by `Position`; a longitude would be wrapped by it, so it is
    /// checked here.
    fn parse(text: &str) -> Option<Self> {
        if text.len() != 10 || !all_digits(text) {
            return None;
        }
        let quadrant = digits(text, 0..1)?;
        let coded = Self {
            south: matches!(quadrant, 2 | 3),
            west: matches!(quadrant, 1 | 3),
            latitude_degrees: digits(text, 1..3)?,
            latitude_minutes: digits(text, 3..5)?,
            longitude_degrees: digits(text, 5..8)?,
            longitude_minutes: digits(text, 8..10)?,
        };
        let inside = quadrant <= 3
            && coded.latitude_minutes < 60
            && coded.longitude_minutes < 60
            && (coded.longitude_degrees < 180
                || (coded.longitude_degrees == 180 && coded.longitude_minutes == 0));
        inside.then_some(coded)
    }

    /// The position, with the minutes refined by `extra` (latitude, longitude) minutes.
    fn position(&self, extra: (f64, f64)) -> Option<Position> {
        let latitude =
            f64::from(self.latitude_degrees) + (f64::from(self.latitude_minutes) + extra.0) / 60.0;
        let longitude = f64::from(self.longitude_degrees)
            + (f64::from(self.longitude_minutes) + extra.1) / 60.0;
        Position::from_degrees(
            if self.south { -latitude } else { latitude },
            if self.west { -longitude } else { longitude },
        )
        .ok()
    }
}

impl Dsc {
    /// The kind of call.
    pub fn format(&self) -> Option<Format> {
        self.format_code.map(Format::from_code)
    }

    /// The category.
    pub fn category(&self) -> Option<Category> {
        self.category_code.map(Category::from_code)
    }

    /// The MMSI of the caller.
    pub fn address_mmsi(&self) -> Option<&str> {
        self.address.as_deref().and_then(address_mmsi)
    }

    fn is_distress(&self) -> bool {
        self.format_code == Some(DISTRESS)
    }

    /// The nature of the distress: field 3 of a distress alert, field 8 of any other call.
    pub fn nature_of_distress(&self) -> Option<Nature> {
        self.format_code?;
        let code = if self.is_distress() {
            self.first_code
        } else {
            self.nature_code
        };
        code.map(Nature::from_code)
    }

    /// The first telecommand: field 3 of a call that is not a distress alert.
    pub fn first_telecommand(&self) -> Option<u8> {
        if self.format_code.is_some() && !self.is_distress() {
            self.first_code
        } else {
            None
        }
    }

    /// Whether the first telecommand is a distress acknowledgement (10).
    pub fn is_distress_acknowledgement(&self) -> bool {
        self.first_telecommand() == Some(DISTRESS_ACKNOWLEDGEMENT)
    }

    /// Whether this is a distress alert that cancels the sender's own alert: the format is distress
    /// and the distress MMSI is the caller's own (compared on their first nine digits).
    pub fn is_self_cancel(&self) -> bool {
        match (&self.address, &self.distress_mmsi) {
            (Some(address), Some(distress)) if self.is_distress() => {
                address.get(..9).is_some() && address.get(..9) == distress.get(..9)
            }
            _ => false,
        }
    }

    /// Whether fields 5 and 6 are a position and a time: a distress alert, or a first telecommand 21.
    pub fn carries_position(&self) -> bool {
        self.is_distress() || self.first_telecommand() == Some(SHIP_POSITION)
    }

    /// The first telecommand by name.
    pub fn telecommand(&self) -> Option<Telecommand> {
        self.first_telecommand().map(Telecommand::from_code)
    }

    /// Field 4 of a distress alert, acknowledgement or relay.
    pub fn subsequent_communication(&self) -> Option<Telecommand> {
        if self.carries_subsequent_communication() {
            self.second_code.map(Telecommand::from_code)
        } else {
            None
        }
    }

    /// Field 4 of any other call.
    pub fn second_telecommand(&self) -> Option<SecondTelecommand> {
        if self.format_code.is_none() || self.carries_subsequent_communication() {
            None
        } else {
            self.second_code.map(SecondTelecommand::from_code)
        }
    }

    /// A distress alert, acknowledgement or relay.
    fn carries_subsequent_communication(&self) -> bool {
        self.is_distress()
            || matches!(
                self.telecommand(),
                Some(Telecommand::DistressAcknowledgement | Telecommand::DistressRelay)
            )
    }

    /// The position, to the minute, for a call that carries one.
    pub fn position(&self) -> Option<PositionFix> {
        if !self.carries_position() {
            return None;
        }
        let text = self.position_field.as_deref()?;
        if text == "9999999999" {
            return Some(PositionFix::NotAvailable);
        }
        let position = Coded::parse(text)?.position((0.0, 0.0))?;
        Some(PositionFix::Known(position))
    }

    /// The time, for a call that carries a position.
    pub fn time(&self) -> Option<TimeFix> {
        if !self.carries_position() {
            return None;
        }
        let text = self.time_field.as_deref()?;
        if text.len() != 4 || !all_digits(text) {
            return None;
        }
        if text == "8888" {
            return Some(TimeFix::NotAvailable);
        }
        let hour = u8::try_from(digits(text, 0..2)?).ok()?;
        let minute = u8::try_from(digits(text, 2..4)?).ok()?;
        (hour < 24 && minute < 60).then_some(TimeFix::Known(HourMinute { hour, minute }))
    }

    /// The position refined by a DSE of the same address that has an enhanced position.
    pub fn position_with(&self, dse: &Dse) -> Option<PositionFix> {
        let plain = self.position();
        let same_call = self.address.is_some() && self.address == dse.address;
        let (true, Some(extra), Some(PositionFix::Known(_))) =
            (same_call, dse.enhanced_position(), plain)
        else {
            return plain;
        };
        let refined = self
            .position_field
            .as_deref()
            .and_then(Coded::parse)
            .and_then(|coded| coded.position((extra.latitude_minutes, extra.longitude_minutes)));
        Some(refined.map_or_else(
            || plain.unwrap_or(PositionFix::NotAvailable),
            PositionFix::Known,
        ))
    }

    /// The end of sequence as it was sent.
    pub fn end(&self) -> Option<EndOfSequence> {
        self.end_of_sequence
    }
}

impl Dse {
    /// The enhanced position of the first data set with code 0, when its data is eight digits:
    /// four for the latitude minute decimals and four for the longitude's.
    pub fn enhanced_position(&self) -> Option<EnhancedPosition> {
        let data = self
            .sets
            .iter()
            .find(|set| set.code == Some(0))?
            .data
            .as_deref()?;
        if data.len() != 8 || !all_digits(data) {
            return None;
        }
        Some(EnhancedPosition {
            latitude_minutes: f64::from(digits(data, 0..4)?) / 10_000.0,
            longitude_minutes: f64::from(digits(data, 4..8)?) / 10_000.0,
        })
    }
}

#[cfg(test)]
mod tests;
