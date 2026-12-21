//! AIS messages: the bits of a payload and the ten message types of SPEC-0019.
//!
//! Spec: `specs/0019-ais-vdm-and-messages.md`. Pure: no I/O, nothing panics, no `unwrap`. A payload
//! reaches this module as armored text (`unarmor`) or as the bits of an assembled message
//! (`message::AisAssembler`); [`decode`] reads the bits as one of the messages below. Units are SI:
//! metres per second, radians per second, metres. Nothing is clamped (SPEC-0019, Decision 4).

use geodesy::{Angle, Position};

/// A string of bits as an AIS message carries them: bit 0 is the first bit sent.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bits {
    bytes: Vec<u8>,
    len: usize,
}

impl Bits {
    /// Bits from a sequence of booleans, the first one being bit 0.
    pub fn from_bits(bits: impl IntoIterator<Item = bool>) -> Self {
        let mut out = Self::default();
        for bit in bits {
            out.push_bit(bit);
        }
        out
    }

    fn push_bit(&mut self, bit: bool) {
        if self.len.is_multiple_of(8) {
            self.bytes.push(0);
        }
        if bit && let Some(last) = self.bytes.last_mut() {
            *last |= 0x80 >> (self.len % 8);
        }
        self.len += 1;
    }

    /// Number of bits.
    pub fn len(&self) -> usize {
        self.len
    }

    /// True when there are no bits.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// `len` bits from `start` as an unsigned number, most significant bit first. `None` when
    /// `len` is more than 64 or the range is not inside the message.
    pub fn unsigned(&self, start: usize, len: usize) -> Option<u64> {
        let _ = (start, len);
        None
    }

    /// As [`Bits::unsigned`], but two's complement.
    pub fn signed(&self, start: usize, len: usize) -> Option<i64> {
        let _ = (start, len);
        None
    }

    /// Six-bit text from `start`, at most `len` bits: stops at the first `@`, drops trailing spaces,
    /// `None` when nothing is left. Only whole characters that exist are read.
    pub fn text(&self, start: usize, len: usize) -> Option<String> {
        let _ = (start, len);
        None
    }
}

/// Why a payload or a message could not be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AisError {
    /// A payload character outside the 6-bit alphabet.
    InvalidCharacter,
    /// A fill count that is more than 5, or more than the payload has bits.
    FillTooLarge,
    /// The message has fewer bits than its type needs (or than the 38 of the common header).
    TooShort {
        /// The message type, 0 when the header itself is cut.
        message_type: u8,
        /// Bits the message has.
        bits: usize,
    },
    /// A value that is neither a sentinel nor valid for its field; nothing is clamped.
    OutOfRange(AisField),
}

/// The field an [`AisError::OutOfRange`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AisField {
    /// Latitude.
    Latitude,
    /// Longitude.
    Longitude,
    /// Course over ground.
    Course,
    /// True heading.
    Heading,
    /// Year of a UTC date.
    Year,
    /// Month of a date.
    Month,
    /// Day of a date.
    Day,
    /// Hour.
    Hour,
    /// Minute.
    Minute,
    /// Second of a UTC time.
    Second,
    /// Part number of a type 24 message.
    PartNumber,
}

/// Armored payload to bits: each character is a 6-bit value, then the last `fill` bits are dropped.
pub fn unarmor(payload: &str, fill: u8) -> Result<Bits, AisError> {
    let _ = (payload, fill);
    Err(AisError::InvalidCharacter)
}

/// A nine-digit Maritime Mobile Service Identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Mmsi(pub u32);

/// What kind of station an MMSI names (SPEC-0019 criterion 21).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MmsiClass {
    /// A ship station (first digit 2 to 7).
    Ship,
    /// A group call (`0xxxxxxxx`).
    Group,
    /// A coast station (`00xxxxxxx`).
    CoastStation,
    /// A search-and-rescue aircraft (`111xxxxxx`).
    SarAircraft,
    /// A handheld VHF (`8xxxxxxxx`).
    Handheld,
    /// A craft associated with a parent ship (`98xxxxxxx`).
    AssociatedCraft,
    /// An aid to navigation (`99xxxxxxx`).
    AidToNavigation,
    /// An AIS search-and-rescue transmitter (`970xxxxxx`).
    AisSart,
    /// A man-overboard device (`972xxxxxx`).
    ManOverboard,
    /// An EPIRB with AIS (`974xxxxxx`).
    EpirbAis,
    /// Anything else.
    Other,
}

impl Mmsi {
    /// The class of station.
    pub fn class(self) -> MmsiClass {
        MmsiClass::Other
    }
}

/// The fields every message starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    /// Message type, 0 to 63.
    pub message_type: u8,
    /// Repeat indicator, 0 to 3.
    pub repeat: u8,
    /// Who sent it.
    pub mmsi: Mmsi,
}

/// Navigation status of a class A position report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavStatus {
    /// 0: under way using engine.
    UnderWayEngine,
    /// 1: at anchor.
    AtAnchor,
    /// 2: not under command.
    NotUnderCommand,
    /// 3: restricted manoeuvrability.
    RestrictedManoeuvrability,
    /// 4: constrained by her draught.
    ConstrainedByDraught,
    /// 5: moored.
    Moored,
    /// 6: aground.
    Aground,
    /// 7: engaged in fishing.
    Fishing,
    /// 8: under way sailing.
    UnderWaySailing,
    /// 9: reserved for high-speed craft.
    ReservedHsc,
    /// 10: reserved for wing-in-ground craft.
    ReservedWig,
    /// 11: power-driven vessel towing astern (regional).
    TowingAstern,
    /// 12: power-driven vessel pushing ahead or towing alongside (regional).
    PushingAhead,
    /// 13: reserved.
    Reserved,
    /// 14: AIS-SART is active.
    AisSartActive,
    /// 15: undefined (the default).
    Undefined,
}

/// Rate of turn, positive to starboard.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RateOfTurn {
    /// Radians per second.
    Rate(f64),
    /// Turning right at more than 5 degrees per 30 seconds (raw 127).
    RightBeyondRange,
    /// Turning left at more than 5 degrees per 30 seconds (raw -127).
    LeftBeyondRange,
}

/// The time stamp of a position: second of the UTC minute, or why there is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeStamp {
    /// 0 to 59.
    Second(u8),
    /// 60: not available.
    NotAvailable,
    /// 61: manual input.
    Manual,
    /// 62: dead reckoning.
    DeadReckoning,
    /// 63: the positioning system is inoperative.
    Inoperative,
}

/// Special manoeuvre indicator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Maneuver {
    /// 0.
    NotAvailable,
    /// 1.
    NoSpecial,
    /// 2.
    Special,
    /// 3 (reserved).
    Reserved,
}

/// Type of electronic position fixing device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Epfd {
    /// 0: undefined.
    Undefined,
    /// 1.
    Gps,
    /// 2.
    Glonass,
    /// 3.
    CombinedGpsGlonass,
    /// 4.
    LoranC,
    /// 5.
    Chayka,
    /// 6.
    IntegratedNavigation,
    /// 7.
    Surveyed,
    /// 8.
    Galileo,
    /// 15.
    InternalGnss,
    /// 9 to 14, reserved.
    Reserved(u8),
}

/// Distances from the reference point to the four sides of the vessel, in metres, as sent. The
/// standard's "or more" values (511, 63) and zero are not interpreted (Decision 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dimensions {
    /// To the bow.
    pub to_bow: u16,
    /// To the stern.
    pub to_stern: u16,
    /// To port.
    pub to_port: u16,
    /// To starboard.
    pub to_starboard: u16,
}

/// A UTC date and time, each part `None` at its sentinel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtcDateTime {
    /// Year, 1 to 9999.
    pub year: Option<u16>,
    /// Month, 1 to 12.
    pub month: Option<u8>,
    /// Day, 1 to 31.
    pub day: Option<u8>,
    /// Hour, 0 to 23.
    pub hour: Option<u8>,
    /// Minute, 0 to 59.
    pub minute: Option<u8>,
    /// Second, 0 to 59.
    pub second: Option<u8>,
}

/// Estimated time of arrival, without a year; each part `None` at its sentinel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Eta {
    /// Month, 1 to 12.
    pub month: Option<u8>,
    /// Day, 1 to 31.
    pub day: Option<u8>,
    /// Hour, 0 to 23.
    pub hour: Option<u8>,
    /// Minute, 0 to 59.
    pub minute: Option<u8>,
}

/// Types 1, 2 and 3: class A position report.
#[derive(Debug, Clone, PartialEq)]
pub struct PositionReport {
    /// Header (type 1, 2 or 3).
    pub header: Header,
    /// Navigation status.
    pub status: NavStatus,
    /// Rate of turn, `None` when not available.
    pub rate_of_turn: Option<RateOfTurn>,
    /// Speed over ground in metres per second.
    pub speed: Option<f64>,
    /// True when the position is accurate to 10 m or better (DGNSS).
    pub high_accuracy: bool,
    /// Position, `None` when either coordinate is not available.
    pub position: Option<Position>,
    /// Course over ground, true.
    pub course: Option<Angle>,
    /// True heading.
    pub heading: Option<Angle>,
    /// Time stamp.
    pub time_stamp: TimeStamp,
    /// Special manoeuvre.
    pub maneuver: Maneuver,
    /// RAIM in use.
    pub raim: bool,
}

/// Type 4: base station report.
#[derive(Debug, Clone, PartialEq)]
pub struct BaseStation {
    /// Header.
    pub header: Header,
    /// UTC date and time.
    pub utc: UtcDateTime,
    /// Position accuracy flag.
    pub high_accuracy: bool,
    /// Position.
    pub position: Option<Position>,
    /// Position fixing device.
    pub epfd: Epfd,
    /// RAIM in use.
    pub raim: bool,
}

/// Type 5: static and voyage data of a class A ship.
#[derive(Debug, Clone, PartialEq)]
pub struct StaticAndVoyage {
    /// Header.
    pub header: Header,
    /// AIS version, 0 to 3.
    pub ais_version: u8,
    /// IMO number as sent (0 when none).
    pub imo: u32,
    /// Call sign.
    pub call_sign: Option<String>,
    /// Name.
    pub name: Option<String>,
    /// Ship and cargo type as sent, 0 to 99 (a larger value reads as 0, as the standard says).
    pub ship_type: u8,
    /// Size.
    pub dimensions: Dimensions,
    /// Position fixing device.
    pub epfd: Epfd,
    /// Estimated time of arrival.
    pub eta: Eta,
    /// Maximum present static draught in metres, as sent.
    pub draught: f64,
    /// Destination.
    pub destination: Option<String>,
    /// True when the data terminal is available, `None` when the message has no DTE bit.
    pub dte_available: Option<bool>,
}

/// Type 18: standard class B position report.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassBPosition {
    /// Header.
    pub header: Header,
    /// Speed over ground in metres per second.
    pub speed: Option<f64>,
    /// Position accuracy flag.
    pub high_accuracy: bool,
    /// Position.
    pub position: Option<Position>,
    /// Course over ground.
    pub course: Option<Angle>,
    /// True heading.
    pub heading: Option<Angle>,
    /// Time stamp.
    pub time_stamp: TimeStamp,
    /// True for a carrier-sense (CS) unit, false for SOTDMA.
    pub carrier_sense: bool,
    /// The unit has a display.
    pub has_display: bool,
    /// The unit has a DSC radio.
    pub has_dsc: bool,
    /// The unit can use the whole marine band.
    pub whole_band: bool,
    /// The unit accepts message 22 channel assignments.
    pub accepts_message_22: bool,
    /// Mode: true when assigned, false when autonomous.
    pub assigned: bool,
    /// RAIM in use.
    pub raim: bool,
}

/// Type 19: extended class B position report.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassBExtended {
    /// Header.
    pub header: Header,
    /// Speed over ground in metres per second.
    pub speed: Option<f64>,
    /// Position accuracy flag.
    pub high_accuracy: bool,
    /// Position.
    pub position: Option<Position>,
    /// Course over ground.
    pub course: Option<Angle>,
    /// True heading.
    pub heading: Option<Angle>,
    /// Time stamp.
    pub time_stamp: TimeStamp,
    /// Name.
    pub name: Option<String>,
    /// Ship and cargo type as sent.
    pub ship_type: u8,
    /// Size.
    pub dimensions: Dimensions,
    /// Position fixing device.
    pub epfd: Epfd,
    /// RAIM in use.
    pub raim: bool,
    /// True when the data terminal is available.
    pub dte_available: bool,
    /// Mode: true when assigned.
    pub assigned: bool,
}

/// Type 21: aid-to-navigation report.
#[derive(Debug, Clone, PartialEq)]
pub struct AidToNavigation {
    /// Header.
    pub header: Header,
    /// Aid type, 0 to 31 (see [`aid_type_name`]).
    pub aid_type: u8,
    /// Name, with the extension bits appended.
    pub name: Option<String>,
    /// Position accuracy flag.
    pub high_accuracy: bool,
    /// Position.
    pub position: Option<Position>,
    /// Size.
    pub dimensions: Dimensions,
    /// Position fixing device.
    pub epfd: Epfd,
    /// Time stamp.
    pub time_stamp: TimeStamp,
    /// Floating aid off its position; `None` when the time stamp is above 59 (the flag is not valid).
    pub off_position: Option<bool>,
    /// RAIM in use.
    pub raim: bool,
    /// A virtual aid (no physical aid is there).
    pub virtual_aid: bool,
    /// Mode: true when assigned.
    pub assigned: bool,
}

/// The size of a vessel in a type 24 part B: the dimensions, or the mother ship of an auxiliary craft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VesselSize {
    /// The dimensions.
    Dimensions(Dimensions),
    /// The MMSI of the mother ship (when the MMSI of the message is of the `98xxxxxxx` kind).
    MotherShip(Mmsi),
}

/// One part of a type 24 message.
#[derive(Debug, Clone, PartialEq)]
pub enum ClassBStaticPart {
    /// Part A: the name.
    A {
        /// Name.
        name: Option<String>,
    },
    /// Part B: the rest of the static data.
    B {
        /// Ship and cargo type as sent.
        ship_type: u8,
        /// Vendor id (three characters).
        vendor_id: Option<String>,
        /// Unit model code, 0 to 15.
        model: u8,
        /// Serial number, 0 to 1 048 575.
        serial: u32,
        /// Call sign.
        call_sign: Option<String>,
        /// Dimensions or mother ship.
        size: VesselSize,
    },
}

/// Type 24: class B static data, one part.
#[derive(Debug, Clone, PartialEq)]
pub struct ClassBStatic {
    /// Header.
    pub header: Header,
    /// Part A or part B.
    pub part: ClassBStaticPart,
}

/// Type 27: long-range broadcast.
#[derive(Debug, Clone, PartialEq)]
pub struct LongRange {
    /// Header.
    pub header: Header,
    /// Position accuracy flag.
    pub high_accuracy: bool,
    /// RAIM in use.
    pub raim: bool,
    /// Navigation status.
    pub status: NavStatus,
    /// Position, to a tenth of a minute.
    pub position: Option<Position>,
    /// Speed over ground in metres per second, whole knots.
    pub speed: Option<f64>,
    /// Course over ground, whole degrees.
    pub course: Option<Angle>,
    /// True when the position is a current GNSS position.
    pub current_gnss_position: bool,
}

/// A message of a type this module does not read; only the header is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Other {
    /// Header.
    pub header: Header,
}

/// One decoded AIS message.
#[derive(Debug, Clone, PartialEq)]
pub enum AisMessage {
    /// Types 1, 2 and 3.
    PositionReport(PositionReport),
    /// Type 4.
    BaseStation(BaseStation),
    /// Type 5.
    StaticAndVoyage(StaticAndVoyage),
    /// Type 18.
    ClassBPosition(ClassBPosition),
    /// Type 19.
    ClassBExtended(ClassBExtended),
    /// Type 21.
    AidToNavigation(AidToNavigation),
    /// Type 24.
    ClassBStatic(ClassBStatic),
    /// Type 27.
    LongRange(LongRange),
    /// Any other type.
    Other(Other),
}

/// The name of an aid type, 0 to 31; `None` above 31.
pub fn aid_type_name(aid_type: u8) -> Option<&'static str> {
    let _ = aid_type;
    None
}

/// Reads a message from its bits.
pub fn decode(bits: &Bits) -> Result<AisMessage, AisError> {
    Err(AisError::TooShort {
        message_type: 0,
        bits: bits.len(),
    })
}

#[cfg(test)]
mod tests;
