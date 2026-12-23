//! AIS messages: the bits of a payload and the message types 1 to 28 (SPEC-0019, 0023, 0058, 0061).
//!
//! Spec: `specs/0019-ais-vdm-and-messages.md`. Pure: no I/O, nothing panics, no `unwrap`. A payload
//! reaches this module as armored text (`unarmor`) or as the bits of an assembled message
//! (`message::AisAssembler`); [`decode`] reads the bits as one of the messages below. Units are SI:
//! metres per second, radians per second, metres. Nothing is clamped (SPEC-0019, Decision 4).

pub mod application;

use geodesy::{Angle, Position};

use super::parse::KNOT;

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
        if len > 64 {
            return None;
        }
        let end = start.checked_add(len)?;
        if end > self.len {
            return None;
        }
        let mut value = 0u64;
        for index in start..end {
            value = value * 2 + u64::from(self.bit(index));
        }
        Some(value)
    }

    /// `len` bits from `start` as a message of their own; `None` when the range is not inside the
    /// message.
    pub fn slice(&self, start: usize, len: usize) -> Option<Bits> {
        let end = start.checked_add(len)?;
        if end > self.len {
            return None;
        }
        Some(Bits::from_bits((start..end).map(|index| self.bit(index))))
    }

    fn bit(&self, index: usize) -> bool {
        self.bytes
            .get(index / 8)
            .is_some_and(|byte| byte & (0x80 >> (index % 8)) != 0)
    }

    /// Keeps the first `len` bits; the bits after them are cleared, so that equal bits are equal.
    fn truncate(&mut self, len: usize) {
        if len >= self.len {
            return;
        }
        self.len = len;
        self.bytes.truncate(len.div_ceil(8));
        if !len.is_multiple_of(8)
            && let Some(last) = self.bytes.last_mut()
        {
            *last &= 0xFF << (8 - len % 8);
        }
    }

    /// As [`Bits::unsigned`], but two's complement.
    pub fn signed(&self, start: usize, len: usize) -> Option<i64> {
        let value = self.unsigned(start, len)?;
        let negative = len > 0 && len < 64 && value >> (len - 1) & 1 == 1;
        // The bits are the same; for fewer than 64 the value is moved down by 2^len.
        Some(if negative {
            (value as i64).wrapping_sub(1i64 << len)
        } else {
            value as i64
        })
    }

    /// Six-bit text from `start`, at most `len` bits: stops at the first `@`, drops trailing spaces,
    /// `None` when nothing is left. Only whole characters that exist are read.
    pub fn text(&self, start: usize, len: usize) -> Option<String> {
        let text = self.raw_text(start, len);
        let trimmed = text.trim_end_matches(' ');
        (!trimmed.is_empty()).then(|| trimmed.to_string())
    }

    /// The six-bit characters up to the first `@`, spaces kept.
    fn raw_text(&self, start: usize, len: usize) -> String {
        let available = len.min(self.len.saturating_sub(start));
        let mut text = String::new();
        for index in 0..available / 6 {
            let Some(value) = self.unsigned(start + index * 6, 6) else {
                break;
            };
            // 0 to 31 are `@` to `_`, 32 to 63 are space to `?`.
            let code = if value < 32 { value + 64 } else { value };
            let Ok(code) = u8::try_from(code) else {
                break;
            };
            if code == b'@' {
                break;
            }
            text.push(char::from(code));
        }
        text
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
    let mut bits = Bits::default();
    for c in payload.chars() {
        // `0` to `W` are 0 to 39 and `` ` `` to `w` are 40 to 63; the characters between are not used.
        let value = match c {
            '0'..='W' => u32::from(c) - 48,
            '`'..='w' => u32::from(c) - 56,
            _ => return Err(AisError::InvalidCharacter),
        };
        for shift in (0..6).rev() {
            bits.push_bit(value >> shift & 1 == 1);
        }
    }
    if fill > 5 || usize::from(fill) > bits.len {
        return Err(AisError::FillTooLarge);
    }
    bits.truncate(bits.len - usize::from(fill));
    Ok(bits)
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
        let n = self.0;
        // Zero is no station; a number of more than nine digits falls through to `Other` below.
        if n == 0 {
            return MmsiClass::Other;
        }
        match n / 1_000_000 {
            970 => MmsiClass::AisSart,
            972 => MmsiClass::ManOverboard,
            974 => MmsiClass::EpirbAis,
            111 => MmsiClass::SarAircraft,
            _ => match n / 10_000_000 {
                99 => MmsiClass::AidToNavigation,
                98 => MmsiClass::AssociatedCraft,
                0 => MmsiClass::CoastStation,
                _ => match n / 100_000_000 {
                    0 => MmsiClass::Group,
                    2..=7 => MmsiClass::Ship,
                    8 => MmsiClass::Handheld,
                    _ => MmsiClass::Other,
                },
            },
        }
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
    /// 9: reserved; for high-speed craft until the 2026 revision.
    ReservedHsc,
    /// 10: reserved; for wing-in-ground craft until the 2026 revision.
    ReservedWig,
    /// 11: power-driven vessel towing astern (regional).
    TowingAstern,
    /// 12: power-driven vessel pushing ahead or towing alongside (regional).
    PushingAhead,
    /// 13: reserved.
    Reserved,
    /// 14: an active distress beacon: AIS-SART, man-overboard device or EPIRB.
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
    /// 9.
    BeiDou,
    /// 12: an integrated positioning, navigation and timing system.
    IntegratedPnt,
    /// 13.
    Inertial,
    /// 14.
    TerrestrialRadio,
    /// 10 and 11, reserved.
    Reserved(u8),
}

impl Epfd {
    /// The device of a code of 4 bits (ITU-R M.1371-6).
    pub(crate) fn from_code(code: u8) -> Self {
        match code {
            0 => Epfd::Undefined,
            1 => Epfd::Gps,
            2 => Epfd::Glonass,
            3 => Epfd::CombinedGpsGlonass,
            4 => Epfd::LoranC,
            5 => Epfd::Chayka,
            6 => Epfd::IntegratedNavigation,
            7 => Epfd::Surveyed,
            8 => Epfd::Galileo,
            9 => Epfd::BeiDou,
            12 => Epfd::IntegratedPnt,
            13 => Epfd::Inertial,
            14 => Epfd::TerrestrialRadio,
            15 => Epfd::InternalGnss,
            other => Epfd::Reserved(other),
        }
    }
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
    /// It transmits with low power.
    pub low_power: bool,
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
    /// It transmits with low power.
    pub low_power: bool,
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
    /// Name, with the extension: joined when the name fills its 20 characters, after a space when it is
    /// shorter and the extension is the aid's designator.
    pub name: Option<String>,
    /// The label to show for the aid, when the extension holds one and not more of the name.
    pub label: Option<String>,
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
    /// The aid is outside the zone set when it was installed; `None` when the time stamp is above 59
    /// (the flag is not valid). A floating aid is then adrift. A fixed aid has not moved: its own
    /// receiver is wrong, so GNSS may be disturbed there.
    pub off_position: Option<bool>,
    /// The status bits of IALA R0126, as sent.
    pub status_bits: u8,
    /// RAIM in use.
    pub raim: bool,
    /// A virtual aid (no physical aid is there).
    pub virtual_aid: bool,
    /// Mode: true when assigned.
    pub assigned: bool,
}

/// What kind of station reports an aid in a type 28.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AidStation {
    /// On a floating aid.
    Floating,
    /// On a fixed aid.
    Fixed,
    /// Sent from elsewhere for a real aid whose position is not watched.
    SyntheticPredicted,
    /// Sent from elsewhere for a real aid whose position is watched.
    SyntheticMonitored,
    /// No physical aid is there.
    Virtual,
    /// On an aid that moves.
    Mobile,
    /// Reserved, as sent.
    Reserved(u8),
}

/// Whether an aid is where it should be, or what it marks (type 28).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AidStatus {
    /// On station, or a mobile aid on its course.
    OnStation,
    /// On station but damaged, hidden, under water or otherwise not properly visible.
    NotProperlyVisible,
    /// Off station; this virtual aid gives the position where it should be.
    IntendedPosition,
    /// Off station, position unknown.
    OffStationUnknown,
    /// Off station, and this is where it is.
    OffStation,
    /// Off station and adrift.
    Adrift,
    /// Off station: removed or moved.
    Removed,
    /// On station as a new or temporary aid.
    Temporary,
    /// Not an aid: an unmarked hazard to navigation reported by a vessel.
    UnmarkedHazard,
    /// Not an aid: an unmarked obstruction.
    UnmarkedObstruction,
    /// Reserved, as sent.
    Reserved(u8),
}

/// The course of a mobile aid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AidCourse {
    /// Over the ground, from true north.
    Course(Angle),
    /// Not reported.
    Unreported,
    /// Held on station by its own propulsion; course not reported.
    HeldOnStation,
    /// Adrift on purpose; course not reported.
    Adrift,
    /// Tethered; course not reported.
    Tethered,
    /// Unknown.
    Unknown,
}

/// What a line of a type 28 is part of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AidLineKind {
    /// It starts at the position, is the right-hand edge of an area, and stands on its own or with a `SectorSide`.
    FromPosition,
    /// It starts at the position, and closes a sector clockwise with a `FromPosition`.
    SectorSide,
    /// Its middle is the position, and it bounds an area on its own or with a `QuadrilateralSide`.
    ThroughPosition,
    /// Its middle is the position, and it closes a quadrilateral with a `ThroughPosition`.
    QuadrilateralSide,
}

/// What the two dimensions of a type 28 say. Lengths are in metres; one sent as 0 is not known.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AidExtent {
    /// The size of the structure around the position.
    Structure {
        /// Radius; 511 means that or more.
        radius: Option<f64>,
        /// Height above sea level; 204.7 means that or more.
        height: Option<f64>,
    },
    /// The circle a floating aid swings in around the position.
    SwingCircle {
        /// Radius.
        radius: Option<f64>,
    },
    /// The movement of a mobile aid.
    Movement {
        /// Course.
        course: AidCourse,
        /// Speed over ground, metres per second.
        speed: Option<f64>,
    },
    /// One corner of a polygon, each sent in a message of its own.
    PolygonCorner {
        /// Its number from 1; 0 is the last, which joins the first.
        number: u16,
        /// How many lines the polygon has, as sent. The recommendation allows 0 to 8 but speaks of up
        /// to 9 lines, so 0 may mean "not known" and 8 may be one short (SPEC-0061, Decision 5).
        lines: u16,
    },
    /// An area around the position.
    Circle {
        /// Radius.
        radius: Option<f64>,
    },
    /// A line at the edge of an area.
    Line {
        /// What it is part of.
        kind: AidLineKind,
        /// Its direction, clockwise from true north.
        bearing: Angle,
        /// Its length.
        length: Option<f64>,
    },
    /// The default type, whose layout the recommendation does not give, a reserved type, or a reserved
    /// value: as sent.
    Raw {
        /// The type, 0 to 15.
        kind: u8,
        /// Dimension A.
        a: u16,
        /// Dimension B.
        b: u16,
    },
}

/// Type 28: aid-to-navigation report in one slot (SPEC-0061).
#[derive(Debug, Clone, PartialEq)]
pub struct SlotAidToNavigation {
    /// Header.
    pub header: Header,
    /// Time stamp.
    pub time_stamp: TimeStamp,
    /// Position.
    pub position: Option<Position>,
    /// Where the aid may be operated, 0 to 3, as sent.
    pub restricted_use: u8,
    /// What reports it.
    pub station: AidStation,
    /// Aid type, 0 to 127 (see [`aid_type_name`]).
    pub aid_type: u8,
    /// The number of the aid in its nation's marine resource names; `None` when not assigned.
    pub resource_number: Option<u32>,
    /// Its size, movement or area.
    pub extent: AidExtent,
    /// More messages of this aid carry other extents.
    pub more_extents: bool,
    /// The aid is on the charts.
    pub charted: bool,
    /// Whether it is where it should be.
    pub status: AidStatus,
    /// The status bits of IALA R0126, as sent.
    pub status_bits: u8,
    /// The sender says that the message is authenticated. Nothing here checks it.
    pub authenticated: bool,
}

/// The size of a vessel in a type 24 part B: the dimensions, or the mother ship of an auxiliary craft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VesselSize {
    /// The dimensions.
    Dimensions(Dimensions),
    /// The MMSI of the mother ship (when the MMSI of the message is of the `98xxxxxxx` kind).
    MotherShip(Mmsi),
}

/// What a station can do of the VHF data exchange system (VDES).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VdesCapability {
    /// 0: AIS only. Senders of older revisions have this value too.
    AisOnly,
    /// 1: application specific messages.
    Asm,
    /// 2: the same and the terrestrial data exchange.
    AsmTerrestrial,
    /// 3: the same and the satellite data exchange.
    AsmTerrestrialSatellite,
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
        /// Position fixing device, `None` when the message ends before it.
        epfd: Option<Epfd>,
        /// VDES capability, `None` when the message ends before it.
        vdes: Option<VdesCapability>,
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
    /// The position was less than 5 seconds old when it was sent. A sender of an older revision says
    /// here whether it is a current GNSS position.
    pub current_position: bool,
}

/// A message of a type this module does not read; only the header is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Other {
    /// Header.
    pub header: Header,
}

/// The sender's side of an addressed message (types 6 and 12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Addressed {
    /// Sequence number, 0 to 3.
    pub sequence: u8,
    /// The station the message is for.
    pub destination: Mmsi,
    /// True when the message is a retransmission.
    pub retransmit: bool,
}

/// Types 6 and 8: a binary message. The data is given as sent; [`Binary::content`] reads what is known
/// of it (SPEC-0070).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binary {
    /// Header (type 6 or 8).
    pub header: Header,
    /// Who it is for; `None` for a broadcast (type 8).
    pub addressed: Option<Addressed>,
    /// Designated area code, 10 bits.
    pub area_code: u16,
    /// Function identifier, 6 bits.
    pub function: u8,
    /// The application data after the identifier, as sent.
    pub data: Bits,
}

/// Type 9: standard SAR aircraft position report.
#[derive(Debug, Clone, PartialEq)]
pub struct SarAircraft {
    /// Header.
    pub header: Header,
    /// Altitude in metres, `None` when not available; 4094 means "4094 or higher".
    pub altitude: Option<f64>,
    /// Speed over ground in metres per second (the wire has whole knots).
    pub speed: Option<f64>,
    /// True when the position is accurate to 10 m or better.
    pub high_accuracy: bool,
    /// Position, `None` when either coordinate is not available.
    pub position: Option<Position>,
    /// Course over ground, true.
    pub course: Option<Angle>,
    /// Time stamp.
    pub time_stamp: TimeStamp,
    /// True when the altitude is barometric, false when it is from GNSS.
    pub barometric_altitude: bool,
    /// Data terminal ready.
    pub dte_available: bool,
    /// Station in assigned mode.
    pub assigned: bool,
    /// RAIM in use.
    pub raim: bool,
}

/// Type 10: a request for the UTC and date of another station.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtcInquiry {
    /// Header.
    pub header: Header,
    /// The station asked.
    pub destination: Mmsi,
}

/// Type 12: a safety-related message to one station.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddressedSafety {
    /// Header.
    pub header: Header,
    /// Sequence number, destination and retransmit flag.
    pub addressed: Addressed,
    /// The text, `None` when empty.
    pub text: Option<String>,
}

/// What a locating beacon (AIS-SART, man-overboard device, EPIRB) says in its type 14 message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BeaconState {
    /// `... ACTIVE`: a distress.
    Active,
    /// `... TEST`: a test.
    Test,
    /// `... OFF`: switched off by hand.
    Off,
    /// `... CANCEL`: the user ended the distress. The recommendation calls it "information only", so it
    /// must not end an alert by itself.
    Cancelled,
}

impl BeaconState {
    /// What a beacon says: only when the text is one of those that the recommendation gives for the
    /// kind of device the MMSI names, on its own or with the three characters that start its identity.
    pub(crate) fn said(mmsi: Mmsi, text: Option<&str>) -> Option<Self> {
        let device = match mmsi.class() {
            MmsiClass::AisSart => "SART",
            MmsiClass::ManOverboard => "MOB",
            MmsiClass::EpirbAis => "EPIRB",
            _ => return None,
        };
        let text = text?.strip_prefix(device)?.strip_prefix(' ')?;
        let word = match text.split_once(' ') {
            Some((word, identity)) if identity.len() == 3 && !identity.contains(' ') => word,
            Some(_) => return None,
            None => text,
        };
        match word {
            "ACTIVE" => Some(BeaconState::Active),
            "TEST" => Some(BeaconState::Test),
            "OFF" => Some(BeaconState::Off),
            // A SART has no such text.
            "CANCEL" if device != "SART" => Some(BeaconState::Cancelled),
            _ => None,
        }
    }
}

/// Type 14: a safety-related broadcast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SafetyBroadcast {
    /// Header.
    pub header: Header,
    /// The text, `None` when empty.
    pub text: Option<String>,
}

impl SafetyBroadcast {
    /// What a beacon says (SPEC-0071, criterion 3): see [`BeaconState::said`].
    pub fn beacon_state(&self) -> Option<BeaconState> {
        BeaconState::said(self.header.mmsi, self.text.as_deref())
    }

    /// The Cospas-Sarsat identity that an EPIRB sends in turn with its state: 15 or 23 hexadecimal
    /// digits (SPEC-0071, criterion 4).
    pub fn epirb_hex_id(&self) -> Option<&str> {
        let text = self.text.as_deref()?;
        let is_id = matches!(text.len(), 15 | 23) && text.bytes().all(|b| b.is_ascii_hexdigit());
        (is_id && self.header.mmsi.class() == MmsiClass::EpirbAis).then_some(text)
    }
}

/// Type 17: DGNSS corrections broadcast by a base station.
#[derive(Debug, Clone, PartialEq)]
pub struct DgnssBroadcast {
    /// Header.
    pub header: Header,
    /// The station's surveyed position, `None` when the service is unavailable.
    pub position: Option<Position>,
    /// The correction data, as sent (RTCM 2, not interpreted).
    pub data: Bits,
}

/// One station that an acknowledgement names (types 7 and 13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Acknowledged {
    /// Whose message is acknowledged.
    pub station: Mmsi,
    /// The sequence number of that message.
    pub sequence: u8,
}

/// Types 7 and 13: acknowledgement of binary or safety messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Acknowledge {
    /// Header (type 7 or 13).
    pub header: Header,
    /// Up to four stations.
    pub acknowledged: Vec<Acknowledged>,
}

/// One message that an interrogation asks a station for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Request {
    /// The station asked.
    pub station: Mmsi,
    /// The message type asked for.
    pub message_type: u8,
    /// The slot to answer in, as sent.
    pub slot_offset: u16,
}

/// Type 15: interrogation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interrogation {
    /// Header.
    pub header: Header,
    /// Up to three requests, to up to two stations.
    pub requests: Vec<Request>,
}

/// The slots one station is told to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Assignment {
    /// The station.
    pub station: Mmsi,
    /// Slot offset, as sent.
    pub offset: u16,
    /// Slot increment, as sent.
    pub increment: u16,
}

/// Type 16: assignment mode command, from a base station.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssignmentCommand {
    /// Header.
    pub header: Header,
    /// One or two stations.
    pub assignments: Vec<Assignment>,
}

/// A block of slots that a base station reserves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reservation {
    /// Slot offset.
    pub offset: u16,
    /// Consecutive slots.
    pub slots: u8,
    /// Time-out in minutes.
    pub timeout_minutes: u8,
    /// Repeat increment.
    pub increment: u16,
}

/// Type 20: data link management.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkManagement {
    /// Header.
    pub header: Header,
    /// Up to four reservations.
    pub reservations: Vec<Reservation>,
}

/// A rectangle given by two corners.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    /// North-east corner.
    pub north_east: Position,
    /// South-west corner.
    pub south_west: Position,
}

/// Who a channel management command is for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChannelTarget {
    /// Two named stations.
    Stations([Mmsi; 2]),
    /// Everyone in an area; `None` when a corner is not available.
    Area(Option<Area>),
}

/// Type 22: channel management.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChannelManagement {
    /// Header.
    pub header: Header,
    /// Channel number A.
    pub channel_a: u16,
    /// Channel number B.
    pub channel_b: u16,
    /// Transmit and receive mode, as sent.
    pub tx_rx: u8,
    /// High rather than low power.
    pub high_power: bool,
    /// Stations or an area.
    pub target: ChannelTarget,
    /// Channel A uses the 12.5 kHz band. The 2026 revision always has 25 kHz.
    pub narrow_band_a: bool,
    /// Channel B uses the 12.5 kHz band. The 2026 revision always has 25 kHz.
    pub narrow_band_b: bool,
    /// Size of the transition zone, as sent.
    pub transition_zone: u8,
}

/// Type 23: group assignment command.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroupAssignment {
    /// Header.
    pub header: Header,
    /// Where it applies; `None` when a corner is not available.
    pub area: Option<Area>,
    /// Station type addressed, as sent.
    pub station_type: u8,
    /// Ship and cargo type addressed, as sent.
    pub ship_type: u8,
    /// Transmit and receive mode, as sent.
    pub tx_rx: u8,
    /// Reporting interval code, as sent.
    pub interval: u8,
    /// Quiet time in minutes; 0 for none.
    pub quiet_minutes: u8,
}

/// Types 25 and 26: a binary message of one slot, or of several.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotBinary {
    /// Header (type 25 or 26).
    pub header: Header,
    /// The station it is for; `None` for a broadcast.
    pub destination: Option<Mmsi>,
    /// Designated area code and function identifier, when the message carries them.
    pub application: Option<(u16, u8)>,
    /// The application data, as sent.
    pub data: Bits,
    /// The communication state at the end of a type 26, as sent.
    pub radio_status: Option<u32>,
}

/// One decoded AIS message.
#[derive(Debug, Clone, PartialEq)]
pub enum AisMessage {
    /// Types 1, 2 and 3.
    PositionReport(PositionReport),
    /// Types 4 and 11.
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
    /// Types 6 and 8.
    Binary(Binary),
    /// Type 9.
    SarAircraft(SarAircraft),
    /// Type 10.
    UtcInquiry(UtcInquiry),
    /// Type 12.
    AddressedSafety(AddressedSafety),
    /// Type 14.
    SafetyBroadcast(SafetyBroadcast),
    /// Type 17.
    DgnssBroadcast(DgnssBroadcast),
    /// Types 7 and 13.
    Acknowledge(Acknowledge),
    /// Type 15.
    Interrogation(Interrogation),
    /// Type 16.
    AssignmentCommand(AssignmentCommand),
    /// Type 20.
    LinkManagement(LinkManagement),
    /// Type 22.
    ChannelManagement(ChannelManagement),
    /// Type 23.
    GroupAssignment(GroupAssignment),
    /// Types 25 and 26.
    SlotBinary(SlotBinary),
    /// Type 28.
    SlotAidToNavigation(SlotAidToNavigation),
    /// A type that is not decoded.
    Other(Other),
}

/// The names of the aid types 0 to 50, in the wording of the references (Sources of SPEC-0019 and
/// SPEC-0061). From 32 on they are mobile aids, which only a type 28 can name.
const AID_TYPES: [&str; 51] = [
    "Unspecified",
    "Reference point",
    "RACON or mobile aid",
    "Fixed structure",
    "Emergency wreck marking buoy",
    "Light without sectors",
    "Light with sectors",
    "Leading light front",
    "Leading light rear",
    "Beacon, cardinal N",
    "Beacon, cardinal E",
    "Beacon, cardinal S",
    "Beacon, cardinal W",
    "Beacon, port hand",
    "Beacon, starboard hand",
    "Beacon, preferred channel port hand",
    "Beacon, preferred channel starboard hand",
    "Beacon, isolated danger",
    "Beacon, safe water",
    "Beacon, special mark",
    "Cardinal mark N",
    "Cardinal mark E",
    "Cardinal mark S",
    "Cardinal mark W",
    "Port hand mark",
    "Starboard hand mark",
    "Preferred channel port hand",
    "Preferred channel starboard hand",
    "Isolated danger",
    "Safe water",
    "Special mark",
    "Light vessel / LANBY / rigs",
    "Ocean data acquisition system",
    "Water sampling or monitoring equipment",
    "Research equipment",
    "Towed cable, pipe or semi-submerged object marker",
    "Towed vessel or object",
    "Flotsam marker, large",
    "Flotsam marker, small",
    "Navigation hazard",
    "Synthetic target marker",
    "Protected species marker",
    "Military operation target marker",
    "Dangerous object",
    "Pollution spill marker",
    "Search and rescue datum mark",
    "Datum mark",
    "Operating underwater (at times)",
    "Underwater operations marker",
    "Military operation or restricted area",
    "Dynamic area",
];

/// The name of an aid type, 0 to 50; `None` above, where the types are reserved.
pub fn aid_type_name(aid_type: u8) -> Option<&'static str> {
    AID_TYPES.get(usize::from(aid_type)).copied()
}

/// The name of a ship and cargo type, from Table 51 of ITU-R M.1371-6, shortened. `None` for 0 (not
/// available) and for the codes that are reserved.
///
/// "Dangerous cargo" stands for dangerous goods, harmful substances, marine pollutants and materials
/// hazardous only in bulk, with the category (X, Y, Z or OS).
pub fn ship_type_name(ship_type: u8) -> Option<&'static str> {
    Some(match ship_type {
        1 => "Research vessel",
        2 => "Training vessel",
        3 => "Government ship",
        4 => "Icebreaker",
        5 => "Buoy tender",
        6 => "Cable layer",
        7 => "Pipe layer",
        9 => "Special purpose ship",
        11 => "Floating production and storage vessel",
        12 => "Fish factory ship",
        13 => "Fish farm support vessel",
        14 => "Offshore support vessel",
        17 => "Construction vessel",
        18 => "Crew boat",
        19 => "Support vessel",
        20 | 29 => "Wing-in-ground craft",
        21 => "Wing-in-ground craft, dangerous cargo X",
        22 => "Wing-in-ground craft, dangerous cargo Y",
        23 => "Wing-in-ground craft, dangerous cargo Z",
        24 => "Wing-in-ground craft, dangerous cargo OS",
        30 => "Fishing vessel",
        31 => "Towing",
        32 => "Towing, long or wide tow",
        33 => "Dredger",
        34 => "Diving vessel",
        35 => "Warship or naval auxiliary",
        36 => "Sailing vessel",
        37 => "Pleasure motor craft",
        38 => "Trawler",
        39 => "Patrol vessel",
        40 | 49 => "High-speed craft",
        41 => "High-speed craft, dangerous cargo X",
        42 => "High-speed craft, dangerous cargo Y",
        43 => "High-speed craft, dangerous cargo Z",
        44 => "High-speed craft, dangerous cargo OS",
        45 => "High-speed craft, passengers",
        46 => "High-speed craft, ro-ro",
        50 => "Pilot vessel",
        51 => "Search and rescue vessel",
        52 => "Tug",
        53 => "Port or fish tender",
        54 => "Anti-pollution or firefighting vessel",
        55 => "Law enforcement vessel",
        56 | 57 => "Local vessel",
        58 => "Medical transport",
        59 => "Ship of a State not party to an armed conflict",
        60 | 69 => "Passenger ship",
        61 => "Passenger ship, dangerous cargo X",
        62 => "Passenger ship, dangerous cargo Y",
        63 => "Passenger ship, dangerous cargo Z",
        64 => "Passenger ship, dangerous cargo OS",
        65 => "Passenger ship, cruise",
        66 => "Passenger ship, ferry",
        67 => "Passenger ship, excursion",
        70 | 79 => "Cargo ship",
        71 => "Cargo ship, dangerous cargo X",
        72 => "Cargo ship, dangerous cargo Y",
        73 => "Cargo ship, dangerous cargo Z",
        74 => "Cargo ship, dangerous cargo OS",
        75 => "Cargo ship, bulk carrier",
        76 => "Cargo ship, container ship",
        77 => "Cargo ship, ro-ro",
        78 => "Cargo ship, landing craft",
        80 | 89 => "Tanker",
        81 => "Tanker, dangerous cargo X",
        82 => "Tanker, dangerous cargo Y",
        83 => "Tanker, dangerous cargo Z",
        84 => "Tanker, dangerous cargo OS",
        85 => "Tanker, no dangerous cargo",
        86 => "Integrated tug and tank barge",
        90 | 99 => "Other ship",
        91 => "Other ship, dangerous cargo X",
        92 => "Other ship, dangerous cargo Y",
        93 => "Other ship, dangerous cargo Z",
        94 => "Other ship, dangerous cargo OS",
        _ => return None,
    })
}

const NAV_STATUSES: [NavStatus; 16] = [
    NavStatus::UnderWayEngine,
    NavStatus::AtAnchor,
    NavStatus::NotUnderCommand,
    NavStatus::RestrictedManoeuvrability,
    NavStatus::ConstrainedByDraught,
    NavStatus::Moored,
    NavStatus::Aground,
    NavStatus::Fishing,
    NavStatus::UnderWaySailing,
    NavStatus::ReservedHsc,
    NavStatus::ReservedWig,
    NavStatus::TowingAstern,
    NavStatus::PushingAhead,
    NavStatus::Reserved,
    NavStatus::AisSartActive,
    NavStatus::Undefined,
];

/// Reads fields of one message; a read past the end is `TooShort` (the length is checked first, so
/// this is a second line of defence).
struct Reader<'a> {
    bits: &'a Bits,
    message_type: u8,
}

impl Reader<'_> {
    fn short(&self) -> AisError {
        AisError::TooShort {
            message_type: self.message_type,
            bits: self.bits.len(),
        }
    }

    fn u(&self, start: usize, len: usize) -> Result<u64, AisError> {
        self.bits.unsigned(start, len).ok_or_else(|| self.short())
    }

    fn i(&self, start: usize, len: usize) -> Result<i64, AisError> {
        self.bits.signed(start, len).ok_or_else(|| self.short())
    }

    /// A field of at most eight bits.
    fn byte(&self, start: usize, len: usize) -> Result<u8, AisError> {
        u8::try_from(self.u(start, len)?).map_err(|_| self.short())
    }

    /// A field of at most sixteen bits.
    fn word(&self, start: usize, len: usize) -> Result<u16, AisError> {
        u16::try_from(self.u(start, len)?).map_err(|_| self.short())
    }

    /// The extent of a type 28: its type in 4 bits, then dimension A in 9 and B in 11.
    fn aid_extent(&self, start: usize) -> Result<AidExtent, AisError> {
        let kind = self.byte(start, 4)?;
        let a = self.word(start + 4, 9)?;
        let b = self.word(start + 13, 11)?;
        let length = |metres: f64| (metres > 0.0).then_some(metres);
        let line = |kind, step: f64| AidExtent::Line {
            kind,
            bearing: Angle::from_degrees(f64::from(a)),
            length: length(f64::from(b) * step),
        };
        Ok(match (kind, a, b) {
            (1, _, _) => AidExtent::Structure {
                radius: length(f64::from(a)),
                height: length(f64::from(b) / 10.0),
            },
            (2, _, 0..=100) => AidExtent::SwingCircle {
                radius: length(f64::from(a) * 100.0 + f64::from(b)),
            },
            (3, 0..=364, 0..=60) => AidExtent::Movement {
                course: match a {
                    360 => AidCourse::Unreported,
                    361 => AidCourse::HeldOnStation,
                    362 => AidCourse::Adrift,
                    363 => AidCourse::Tethered,
                    364 => AidCourse::Unknown,
                    degrees => AidCourse::Course(Angle::from_degrees(f64::from(degrees))),
                },
                speed: (b < 60).then(|| f64::from(b) * KNOT),
            },
            (4, 0..=8, 0..=8) => AidExtent::PolygonCorner {
                number: a,
                lines: b,
            },
            (5, 0..=99, _) => AidExtent::Circle {
                radius: length(f64::from(a) + f64::from(b) * 100.0),
            },
            (6, 0..=359, _) => line(AidLineKind::FromPosition, 10.0),
            (7, 0..=359, _) => line(AidLineKind::SectorSide, 10.0),
            (8, 0..=359, _) => line(AidLineKind::ThroughPosition, 10.0),
            (9, 0..=359, _) => line(AidLineKind::QuadrilateralSide, 10.0),
            (10, 0..=359, _) => line(AidLineKind::FromPosition, 200.0),
            (11, 0..=359, _) => line(AidLineKind::SectorSide, 200.0),
            (12, 0..=359, _) => line(AidLineKind::ThroughPosition, 200.0),
            (13, 0..=359, _) => line(AidLineKind::QuadrilateralSide, 200.0),
            _ => AidExtent::Raw { kind, a, b },
        })
    }

    fn mmsi(&self, start: usize) -> Result<Mmsi, AisError> {
        Ok(Mmsi(
            u32::try_from(self.u(start, 30)?).map_err(|_| self.short())?,
        ))
    }

    /// A type 15 request: the message type at `start`, then the slot offset.
    fn request(&self, station: Mmsi, start: usize) -> Result<Request, AisError> {
        Ok(Request {
            station,
            message_type: self.byte(start, 6)?,
            slot_offset: self.word(start + 6, 12)?,
        })
    }

    /// Two corners in tenths of a minute, north-east then south-west, from `start`.
    fn area(&self, start: usize) -> Result<Option<Area>, AisError> {
        let north_east = self.position(start, 18, start + 18, 17, 600)?;
        let south_west = self.position(start + 35, 18, start + 53, 17, 600)?;
        Ok(north_east
            .zip(south_west)
            .map(|(north_east, south_west)| Area {
                north_east,
                south_west,
            }))
    }

    /// The sequence number, destination and retransmit flag of an addressed message that starts
    /// its fields at bit 38.
    fn addressed(&self) -> Result<Addressed, AisError> {
        Ok(Addressed {
            sequence: self.byte(38, 2)?,
            destination: self.mmsi(40)?,
            retransmit: self.flag(70)?,
        })
    }

    /// Everything from `start` to the end, at most `most` bits.
    fn rest(&self, start: usize, most: usize) -> Result<Bits, AisError> {
        let len = self.bits.len().saturating_sub(start).min(most);
        self.bits.slice(start, len).ok_or_else(|| self.short())
    }

    fn flag(&self, at: usize) -> Result<bool, AisError> {
        Ok(self.u(at, 1)? == 1)
    }

    fn header(&self) -> Result<Header, AisError> {
        Ok(Header {
            message_type: self.byte(0, 6)?,
            repeat: self.byte(6, 2)?,
            mmsi: Mmsi(u32::try_from(self.u(8, 30)?).map_err(|_| self.short())?),
        })
    }

    fn dimensions(&self, start: usize) -> Result<Dimensions, AisError> {
        Ok(Dimensions {
            to_bow: self.word(start, 9)?,
            to_stern: self.word(start + 9, 9)?,
            to_port: self.word(start + 18, 6)?,
            to_starboard: self.word(start + 24, 6)?,
        })
    }

    /// The size bits of a type 24 part B. An auxiliary craft of an older revision has the MMSI of its
    /// mother ship there; a newer one has its own dimensions, and names its parent in the call sign (`A`
    /// and the last six digits of the MMSI). So bits that are not the MMSI of a ship, or not that of the
    /// parent named, are dimensions (SPEC-0071, Decision 2).
    fn vessel_size(&self, sender: Mmsi, call_sign: Option<&str>) -> Result<VesselSize, AisError> {
        if sender.class() == MmsiClass::AssociatedCraft {
            let mother = self.mmsi(132)?;
            let parent = call_sign
                .and_then(|call| call.strip_prefix('A'))
                .filter(|digits| digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|digits| digits.parse::<u32>().ok());
            let named = parent.is_none_or(|digits| mother.0 % 1_000_000 == digits);
            if named && mother.class() == MmsiClass::Ship {
                return Ok(VesselSize::MotherShip(mother));
            }
        }
        Ok(VesselSize::Dimensions(self.dimensions(132)?))
    }

    fn epfd(&self, start: usize) -> Result<Epfd, AisError> {
        Ok(Epfd::from_code(self.byte(start, 4)?))
    }

    fn time_stamp(&self, start: usize) -> Result<TimeStamp, AisError> {
        Ok(match self.byte(start, 6)? {
            60 => TimeStamp::NotAvailable,
            61 => TimeStamp::Manual,
            62 => TimeStamp::DeadReckoning,
            63 => TimeStamp::Inoperative,
            second => TimeStamp::Second(second),
        })
    }

    fn nav_status(&self, start: usize) -> Result<NavStatus, AisError> {
        let raw = self.byte(start, 4)?;
        Ok(NAV_STATUSES
            .get(usize::from(raw))
            .copied()
            .unwrap_or(NavStatus::Undefined))
    }

    /// Ship type: 0 to 99; a larger value reads as 0.
    fn ship_type(&self, start: usize) -> Result<u8, AisError> {
        let raw = self.byte(start, 8)?;
        Ok(if raw > 99 { 0 } else { raw })
    }

    /// Speed over ground in tenths of a knot; 1023 is not available.
    fn speed_tenths(&self, start: usize) -> Result<Option<f64>, AisError> {
        Ok(match self.word(start, 10)? {
            1023 => None,
            raw => Some(f64::from(raw) / 10.0 * KNOT),
        })
    }

    /// Course in tenths of a degree; 3600 is not available.
    fn course_tenths(&self, start: usize) -> Result<Option<Angle>, AisError> {
        match self.word(start, 12)? {
            3600 => Ok(None),
            raw @ 0..=3599 => Ok(Some(Angle::from_degrees(f64::from(raw) / 10.0))),
            _ => Err(AisError::OutOfRange(AisField::Course)),
        }
    }

    /// True heading in degrees; 511 is not available. Transponders send other values above 359
    /// too, which are no heading either; the rest of the report stands (SPEC-0019).
    fn heading(&self, start: usize) -> Result<Option<Angle>, AisError> {
        match self.word(start, 9)? {
            raw if raw > 359 => Ok(None),
            raw => Ok(Some(Angle::from_degrees(f64::from(raw)))),
        }
    }

    /// A date or time part: the sentinel is `None`, a value above `max` is out of range.
    fn part(
        &self,
        start: usize,
        len: usize,
        sentinel: u16,
        max: u16,
        field: AisField,
    ) -> Result<Option<u8>, AisError> {
        let raw = self.word(start, len)?;
        if raw == sentinel {
            return Ok(None);
        }
        if raw > max {
            return Err(AisError::OutOfRange(field));
        }
        u8::try_from(raw).map(Some).map_err(|_| self.short())
    }

    /// A day of the month in five bits: 0 is not available, and nothing above 31 can be sent.
    fn day(&self, start: usize) -> Result<Option<u8>, AisError> {
        Ok(match self.byte(start, 5)? {
            0 => None,
            day => Some(day),
        })
    }

    /// A position from a longitude and a latitude of the given widths, in 1/`per_degree` degrees.
    fn position(
        &self,
        lon_start: usize,
        lon_len: usize,
        lat_start: usize,
        lat_len: usize,
        per_degree: i64,
    ) -> Result<Option<Position>, AisError> {
        let lon = self.i(lon_start, lon_len)?;
        let lat = self.i(lat_start, lat_len)?;
        let lon_missing = lon == 181 * per_degree;
        let lat_missing = lat == 91 * per_degree;
        if !lon_missing && lon.abs() > 180 * per_degree {
            return Err(AisError::OutOfRange(AisField::Longitude));
        }
        if !lat_missing && lat.abs() > 90 * per_degree {
            return Err(AisError::OutOfRange(AisField::Latitude));
        }
        if lon_missing || lat_missing {
            return Ok(None);
        }
        let scale = per_degree as f64;
        Position::from_degrees(lat as f64 / scale, lon as f64 / scale)
            .map(Some)
            .map_err(|_| AisError::OutOfRange(AisField::Latitude))
    }
}

/// Rate of turn from the raw byte: -128 is not available, ±127 are "beyond range", else
/// `(raw / 4.733)²` degrees per minute with the sign of `raw`.
fn rate_of_turn(raw: i64) -> Option<RateOfTurn> {
    match raw {
        -128 => None,
        127 => Some(RateOfTurn::RightBeyondRange),
        -127 => Some(RateOfTurn::LeftBeyondRange),
        raw => {
            let root = raw as f64 / 4.733;
            let per_minute = root * root.abs();
            Some(RateOfTurn::Rate(per_minute.to_radians() / 60.0))
        }
    }
}

/// Reads a message from its bits.
pub fn decode(bits: &Bits) -> Result<AisMessage, AisError> {
    if bits.len() < 38 {
        return Err(AisError::TooShort {
            message_type: 0,
            bits: bits.len(),
        });
    }
    let first = Reader {
        bits,
        message_type: 0,
    };
    let header = first.header()?;
    let r = Reader {
        bits,
        message_type: header.message_type,
    };
    let need = |minimum: usize| {
        if bits.len() < minimum {
            Err(r.short())
        } else {
            Ok(())
        }
    };
    match header.message_type {
        1..=3 => {
            need(149)?;
            Ok(AisMessage::PositionReport(PositionReport {
                header,
                status: r.nav_status(38)?,
                rate_of_turn: rate_of_turn(r.i(42, 8)?),
                speed: r.speed_tenths(50)?,
                high_accuracy: r.flag(60)?,
                position: r.position(61, 28, 89, 27, 600_000)?,
                course: r.course_tenths(116)?,
                heading: r.heading(128)?,
                time_stamp: r.time_stamp(137)?,
                maneuver: match r.byte(143, 2)? {
                    0 => Maneuver::NotAvailable,
                    1 => Maneuver::NoSpecial,
                    2 => Maneuver::Special,
                    _ => Maneuver::Reserved,
                },
                low_power: r.flag(147)?,
                raim: r.flag(148)?,
            }))
        }
        4 | 11 => {
            need(149)?;
            Ok(AisMessage::BaseStation(BaseStation {
                header,
                utc: UtcDateTime {
                    year: match r.word(38, 14)? {
                        0 => None,
                        year if year > 9999 => return Err(AisError::OutOfRange(AisField::Year)),
                        year => Some(year),
                    },
                    month: r.part(52, 4, 0, 12, AisField::Month)?,
                    day: r.day(56)?,
                    hour: r.part(61, 5, 24, 23, AisField::Hour)?,
                    minute: r.part(66, 6, 60, 59, AisField::Minute)?,
                    second: r.part(72, 6, 60, 59, AisField::Second)?,
                },
                high_accuracy: r.flag(78)?,
                position: r.position(79, 28, 107, 27, 600_000)?,
                epfd: r.epfd(134)?,
                raim: r.flag(148)?,
            }))
        }
        5 => {
            need(420)?;
            Ok(AisMessage::StaticAndVoyage(StaticAndVoyage {
                header,
                ais_version: r.byte(38, 2)?,
                imo: u32::try_from(r.u(40, 30)?).map_err(|_| r.short())?,
                call_sign: bits.text(70, 42),
                name: bits.text(112, 120),
                ship_type: r.ship_type(232)?,
                dimensions: r.dimensions(240)?,
                epfd: r.epfd(270)?,
                eta: Eta {
                    month: r.part(274, 4, 0, 12, AisField::Month)?,
                    day: r.day(278)?,
                    hour: r.part(283, 5, 24, 23, AisField::Hour)?,
                    minute: r.part(288, 6, 60, 59, AisField::Minute)?,
                },
                draught: f64::from(r.word(294, 8)?) / 10.0,
                destination: bits.text(302, 120),
                dte_available: if bits.len() > 422 {
                    Some(!r.flag(422)?)
                } else {
                    None
                },
            }))
        }
        18 => {
            need(148)?;
            Ok(AisMessage::ClassBPosition(ClassBPosition {
                header,
                speed: r.speed_tenths(46)?,
                high_accuracy: r.flag(56)?,
                position: r.position(57, 28, 85, 27, 600_000)?,
                course: r.course_tenths(112)?,
                heading: r.heading(124)?,
                time_stamp: r.time_stamp(133)?,
                low_power: r.flag(139)?,
                carrier_sense: r.flag(141)?,
                has_display: r.flag(142)?,
                has_dsc: r.flag(143)?,
                whole_band: r.flag(144)?,
                accepts_message_22: r.flag(145)?,
                assigned: r.flag(146)?,
                raim: r.flag(147)?,
            }))
        }
        19 => {
            need(308)?;
            Ok(AisMessage::ClassBExtended(ClassBExtended {
                header,
                speed: r.speed_tenths(46)?,
                high_accuracy: r.flag(56)?,
                position: r.position(57, 28, 85, 27, 600_000)?,
                course: r.course_tenths(112)?,
                heading: r.heading(124)?,
                time_stamp: r.time_stamp(133)?,
                name: bits.text(143, 120),
                ship_type: r.ship_type(263)?,
                dimensions: r.dimensions(271)?,
                epfd: r.epfd(301)?,
                raim: r.flag(305)?,
                dte_available: !r.flag(306)?,
                assigned: r.flag(307)?,
            }))
        }
        21 => {
            need(271)?;
            let mut name = bits.raw_text(43, 120);
            // The extension has no padding. It continues a full name, or is the designator of a
            // shorter one, unless `@@@` makes it a label.
            let label = match bits.unsigned(272, 18) {
                Some(0) => bits.text(290, bits.len().saturating_sub(290)),
                _ => None,
            };
            let extension = bits.raw_text(272, bits.len().saturating_sub(272));
            if (1..20).contains(&name.len()) && !extension.is_empty() && !extension.starts_with(' ')
            {
                name.push(' ');
            }
            name.push_str(&extension);
            let name = name.trim_end_matches(' ');
            let time_stamp = r.time_stamp(253)?;
            Ok(AisMessage::AidToNavigation(AidToNavigation {
                header,
                aid_type: r.byte(38, 5)?,
                name: (!name.is_empty()).then(|| name.to_string()),
                label,
                high_accuracy: r.flag(163)?,
                position: r.position(164, 28, 192, 27, 600_000)?,
                dimensions: r.dimensions(219)?,
                epfd: r.epfd(249)?,
                time_stamp,
                off_position: match time_stamp {
                    TimeStamp::Second(_) => Some(r.flag(259)?),
                    _ => None,
                },
                status_bits: r.byte(260, 8)?,
                raim: r.flag(268)?,
                virtual_aid: r.flag(269)?,
                assigned: r.flag(270)?,
            }))
        }
        24 => {
            need(40)?;
            let part = match r.byte(38, 2)? {
                0 => {
                    need(160)?;
                    ClassBStaticPart::A {
                        name: bits.text(40, 120),
                    }
                }
                1 => {
                    need(162)?;
                    let call_sign = bits.text(90, 42);
                    ClassBStaticPart::B {
                        ship_type: r.ship_type(40)?,
                        vendor_id: bits.text(48, 18),
                        model: r.byte(66, 4)?,
                        serial: u32::try_from(r.u(70, 20)?).map_err(|_| r.short())?,
                        size: r.vessel_size(header.mmsi, call_sign.as_deref())?,
                        call_sign,
                        epfd: (bits.len() >= 166).then(|| r.epfd(162)).transpose()?,
                        vdes: match bits.unsigned(166, 2) {
                            Some(0) => Some(VdesCapability::AisOnly),
                            Some(1) => Some(VdesCapability::Asm),
                            Some(2) => Some(VdesCapability::AsmTerrestrial),
                            Some(_) => Some(VdesCapability::AsmTerrestrialSatellite),
                            None => None,
                        },
                    }
                }
                _ => return Err(AisError::OutOfRange(AisField::PartNumber)),
            };
            Ok(AisMessage::ClassBStatic(ClassBStatic { header, part }))
        }
        27 => {
            need(95)?;
            Ok(AisMessage::LongRange(LongRange {
                header,
                high_accuracy: r.flag(38)?,
                raim: r.flag(39)?,
                status: r.nav_status(40)?,
                position: r.position(44, 18, 62, 17, 600)?,
                speed: match r.byte(79, 6)? {
                    63 => None,
                    knots => Some(f64::from(knots) * KNOT),
                },
                course: match r.word(85, 9)? {
                    511 => None,
                    degrees if degrees > 359 => {
                        return Err(AisError::OutOfRange(AisField::Course));
                    }
                    degrees => Some(Angle::from_degrees(f64::from(degrees))),
                },
                current_position: !r.flag(94)?,
            }))
        }
        6 => {
            need(88)?;
            Ok(AisMessage::Binary(Binary {
                header,
                addressed: Some(r.addressed()?),
                area_code: r.word(72, 10)?,
                function: r.byte(82, 6)?,
                data: r.rest(88, usize::MAX)?,
            }))
        }
        8 => {
            need(56)?;
            Ok(AisMessage::Binary(Binary {
                header,
                addressed: None,
                area_code: r.word(40, 10)?,
                function: r.byte(50, 6)?,
                data: r.rest(56, usize::MAX)?,
            }))
        }
        9 => {
            need(168)?;
            Ok(AisMessage::SarAircraft(SarAircraft {
                header,
                altitude: match r.word(38, 12)? {
                    4095 => None,
                    metres => Some(f64::from(metres)),
                },
                // Whole knots, unlike the tenths of the other types.
                speed: match r.word(50, 10)? {
                    1023 => None,
                    knots => Some(f64::from(knots) * KNOT),
                },
                high_accuracy: r.flag(60)?,
                position: r.position(61, 28, 89, 27, 600_000)?,
                course: r.course_tenths(116)?,
                time_stamp: r.time_stamp(128)?,
                barometric_altitude: r.flag(134)?,
                dte_available: !r.flag(142)?,
                assigned: r.flag(146)?,
                raim: r.flag(147)?,
            }))
        }
        10 => {
            need(72)?;
            Ok(AisMessage::UtcInquiry(UtcInquiry {
                header,
                destination: r.mmsi(40)?,
            }))
        }
        12 => {
            need(72)?;
            Ok(AisMessage::AddressedSafety(AddressedSafety {
                header,
                addressed: r.addressed()?,
                text: bits.text(72, 936),
            }))
        }
        14 => {
            need(40)?;
            Ok(AisMessage::SafetyBroadcast(SafetyBroadcast {
                header,
                text: bits.text(40, 968),
            }))
        }
        17 => {
            need(80)?;
            Ok(AisMessage::DgnssBroadcast(DgnssBroadcast {
                header,
                position: r.position(40, 18, 58, 17, 600)?,
                data: r.rest(80, 736)?,
            }))
        }
        7 | 13 => {
            need(70)?;
            let mut acknowledged = Vec::new();
            // As many stations as the message has room for; unused places are zero.
            for start in [40, 72, 104, 136] {
                if bits.len() < start + 30 {
                    break;
                }
                let station = r.mmsi(start)?;
                if station.0 != 0 {
                    let sequence = bits.unsigned(start + 30, 2).unwrap_or(0);
                    acknowledged.push(Acknowledged {
                        station,
                        sequence: u8::try_from(sequence).map_err(|_| r.short())?,
                    });
                }
            }
            Ok(AisMessage::Acknowledge(Acknowledge {
                header,
                acknowledged,
            }))
        }
        15 => {
            need(88)?;
            let first = r.mmsi(40)?;
            let mut requests = vec![r.request(first, 70)?];
            if bits.len() >= 108 {
                requests.push(r.request(first, 90)?);
            }
            if bits.len() >= 158 {
                requests.push(r.request(r.mmsi(110)?, 140)?);
            }
            requests.retain(|request| request.message_type != 0);
            Ok(AisMessage::Interrogation(Interrogation {
                header,
                requests,
            }))
        }
        16 => {
            need(96)?;
            let assignment = |start: usize| -> Result<Assignment, AisError> {
                Ok(Assignment {
                    station: r.mmsi(start)?,
                    offset: r.word(start + 30, 12)?,
                    increment: r.word(start + 42, 10)?,
                })
            };
            let mut assignments = vec![assignment(40)?];
            if bits.len() >= 144 {
                assignments.push(assignment(92)?);
            }
            assignments.retain(|a| a.station.0 != 0);
            Ok(AisMessage::AssignmentCommand(AssignmentCommand {
                header,
                assignments,
            }))
        }
        20 => {
            need(70)?;
            let mut reservations = Vec::new();
            for start in [40, 70, 100, 130] {
                if bits.len() < start + 30 {
                    break;
                }
                let reservation = Reservation {
                    offset: r.word(start, 12)?,
                    slots: r.byte(start + 12, 4)?,
                    timeout_minutes: r.byte(start + 16, 3)?,
                    increment: r.word(start + 19, 11)?,
                };
                // An unused place is all zeros.
                if reservation.slots != 0 {
                    reservations.push(reservation);
                }
            }
            Ok(AisMessage::LinkManagement(LinkManagement {
                header,
                reservations,
            }))
        }
        22 => {
            need(145)?;
            let target = if r.flag(139)? {
                ChannelTarget::Stations([r.mmsi(69)?, r.mmsi(104)?])
            } else {
                ChannelTarget::Area(r.area(69)?)
            };
            Ok(AisMessage::ChannelManagement(ChannelManagement {
                header,
                channel_a: r.word(40, 12)?,
                channel_b: r.word(52, 12)?,
                tx_rx: r.byte(64, 4)?,
                high_power: !r.flag(68)?,
                target,
                narrow_band_a: r.flag(140)?,
                narrow_band_b: r.flag(141)?,
                transition_zone: r.byte(142, 3)?,
            }))
        }
        23 => {
            need(154)?;
            Ok(AisMessage::GroupAssignment(GroupAssignment {
                header,
                area: r.area(40)?,
                station_type: r.byte(110, 4)?,
                ship_type: r.byte(114, 8)?,
                tx_rx: r.byte(144, 2)?,
                interval: r.byte(146, 4)?,
                quiet_minutes: r.byte(150, 4)?,
            }))
        }
        25 | 26 => {
            need(40)?;
            let addressed = r.flag(38)?;
            let structured = r.flag(39)?;
            // Two spare bits follow the destination.
            let mut at = 40;
            let destination = if addressed {
                at = 72;
                Some(r.mmsi(40)?)
            } else {
                None
            };
            let application = if structured {
                let id = (r.word(at, 10)?, r.byte(at + 10, 6)?);
                at += 16;
                Some(id)
            } else {
                None
            };
            let (end, radio_status) = if header.message_type == 26 {
                let end = bits.len().saturating_sub(20);
                need(at + 20)?;
                let state = u32::try_from(r.u(end, 20)?).map_err(|_| r.short())?;
                // The data is whole bytes; four spare bits after them complete the message's last byte.
                let spare = if (end - at) % 8 == 4 { 4 } else { 0 };
                (end - spare, Some(state))
            } else {
                need(at)?;
                (bits.len(), None)
            };
            Ok(AisMessage::SlotBinary(SlotBinary {
                header,
                destination,
                application,
                data: r.rest(at, end - at)?,
                radio_status,
            }))
        }
        28 => {
            need(168)?;
            let number = u32::try_from(r.u(111, 17)?).map_err(|_| r.short())?;
            Ok(AisMessage::SlotAidToNavigation(SlotAidToNavigation {
                header,
                time_stamp: r.time_stamp(38)?,
                position: r.position(44, 28, 72, 27, 600_000)?,
                restricted_use: r.byte(99, 2)?,
                station: match r.byte(101, 3)? {
                    0 => AidStation::Floating,
                    1 => AidStation::Fixed,
                    2 => AidStation::SyntheticPredicted,
                    3 => AidStation::SyntheticMonitored,
                    4 => AidStation::Virtual,
                    5 => AidStation::Mobile,
                    other => AidStation::Reserved(other),
                },
                aid_type: r.byte(104, 7)?,
                resource_number: (number != 0).then_some(number),
                extent: r.aid_extent(128)?,
                more_extents: r.flag(152)?,
                charted: r.flag(153)?,
                status: match r.byte(154, 4)? {
                    0 | 1 => AidStatus::OnStation,
                    2 => AidStatus::NotProperlyVisible,
                    3 => AidStatus::IntendedPosition,
                    4 => AidStatus::OffStationUnknown,
                    5 => AidStatus::OffStation,
                    6 => AidStatus::Adrift,
                    7 => AidStatus::Removed,
                    8 => AidStatus::Temporary,
                    9 => AidStatus::UnmarkedHazard,
                    10 => AidStatus::UnmarkedObstruction,
                    other => AidStatus::Reserved(other),
                },
                status_bits: r.byte(158, 8)?,
                // One spare bit before the flag.
                authenticated: r.flag(167)?,
            }))
        }
        _ => Ok(AisMessage::Other(Other { header })),
    }
}

#[cfg(test)]
mod tests;
