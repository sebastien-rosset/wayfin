//! NMEA 0183 sentences to typed measurements.
//!
//! Spec: `specs/0005-nmea0183-sentences.md`. Everything here is a stub until the tests in
//! `parse/tests.rs` are approved and locked: [`parse`] returns a placeholder error, so the tests
//! fail by design. The types and the [`SUPPORTED`] table are the API the tests are written against.

use geodesy::{Angle, Position};

use super::SentenceError;

/// A two-letter talker identifier (`GP`, `GN`, `HE`, `II`, `SD`...), upper-case ASCII.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Talker([u8; 2]);

impl Talker {
    /// The identifier as text, for example `"GP"`.
    pub fn as_str(&self) -> &str {
        // Placeholder until SPEC-0005 is implemented.
        let _ = self.0;
        ""
    }
}

/// UTC time of day as sent in a sentence. Data only, never used for freshness (SPEC-0005 scope).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UtcTime {
    /// Hour, 0 to 23.
    pub hour: u8,
    /// Minute, 0 to 59.
    pub minute: u8,
    /// Seconds with any fraction, from 0 up to but not including 60.
    pub second: f64,
}

/// A calendar date from an RMC sentence, with the two-digit year already expanded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date {
    /// Year, 1980 to 2079.
    pub year: u16,
    /// Month, 1 to 12.
    pub month: u8,
    /// Day of the month, 1 to 31 and valid for the month.
    pub day: u8,
}

/// A sentence that is either void (the sender says its data is not valid) or carries values.
///
/// A void sentence carries no position, speed or course, whatever its fields contain.
#[derive(Debug, Clone, PartialEq)]
pub enum Validity<T> {
    /// The sender marked the data not valid (RMC status `V`, VTG mode `N`).
    Void,
    /// The data is valid; individual fields may still be absent.
    Valid(T),
}

/// The values of a valid RMC. Absent fields are `None`, never zero.
#[derive(Debug, Clone, PartialEq)]
pub struct RmcData {
    /// Position, or `None` if any of its four fields is empty.
    pub position: Option<Position>,
    /// Speed over ground in metres per second.
    pub speed_over_ground: Option<f64>,
    /// Course over ground, true, clockwise from north.
    pub course_over_ground: Option<Angle>,
    /// Magnetic variation, east positive (so 3.1° west is −3.1°).
    pub magnetic_variation: Option<Angle>,
}

/// Recommended minimum navigation data.
#[derive(Debug, Clone, PartialEq)]
pub struct Rmc {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time, if present.
    pub time: Option<UtcTime>,
    /// Date, if present.
    pub date: Option<Date>,
    /// Void, or the values.
    pub status: Validity<RmcData>,
}

/// GGA fix quality indicator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixQuality {
    /// 0: no fix.
    NoFix,
    /// 1: GPS.
    Gps,
    /// 2: differential GPS.
    Differential,
    /// 4: RTK fixed.
    RtkFixed,
    /// 5: RTK float.
    RtkFloat,
    /// 6: estimated (dead reckoning).
    Estimated,
    /// 7: manual input.
    Manual,
    /// 8: simulation.
    Simulation,
    /// Any other value, kept as sent.
    Other(u8),
}

/// GPS fix data.
#[derive(Debug, Clone, PartialEq)]
pub struct Gga {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time, if present.
    pub time: Option<UtcTime>,
    /// Position; always `None` when the quality is [`FixQuality::NoFix`].
    pub position: Option<Position>,
    /// Fix quality, if present.
    pub quality: Option<FixQuality>,
    /// Satellites in use.
    pub satellites: Option<u8>,
    /// Horizontal dilution of precision.
    pub hdop: Option<f64>,
    /// Antenna altitude above mean sea level, metres.
    pub altitude: Option<f64>,
    /// Geoid separation, metres.
    pub geoid_separation: Option<f64>,
}

/// The values of a valid VTG. Absent fields are `None`, never zero.
#[derive(Debug, Clone, PartialEq)]
pub struct VtgData {
    /// Course over ground, true.
    pub course_true: Option<Angle>,
    /// Course over ground, magnetic.
    pub course_magnetic: Option<Angle>,
    /// Speed over ground in metres per second.
    pub speed_over_ground: Option<f64>,
}

/// Course and speed over ground.
#[derive(Debug, Clone, PartialEq)]
pub struct Vtg {
    /// Who sent it.
    pub talker: Talker,
    /// Void (mode indicator `N`), or the values.
    pub status: Validity<VtgData>,
}

/// Heading, true.
#[derive(Debug, Clone, PartialEq)]
pub struct Hdt {
    /// Who sent it.
    pub talker: Talker,
    /// Heading in [0, 2π) rad.
    pub heading: Option<Angle>,
}

/// Depth with the transducer offset.
#[derive(Debug, Clone, PartialEq)]
pub struct Dpt {
    /// Who sent it.
    pub talker: Talker,
    /// Depth below the transducer, metres.
    pub depth: Option<f64>,
    /// Transducer offset, metres, as sent: positive to the waterline, negative to the keel.
    pub offset: Option<f64>,
}

/// Depth below the transducer.
#[derive(Debug, Clone, PartialEq)]
pub struct Dbt {
    /// Who sent it.
    pub talker: Talker,
    /// Depth below the transducer, metres: from the metres field, else feet, else fathoms.
    pub depth: Option<f64>,
}

/// A valid sentence of a type this decoder does not (yet) decode.
///
/// For a proprietary sentence (`$P...`) the talker is `"P"` and the sentence type is the rest of
/// the address field (for `$PGRMZ`, `"GRMZ"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unsupported {
    /// Talker identifier as sent.
    pub talker: String,
    /// Sentence formatter as sent (`GLL`, `VDM`...).
    pub sentence_type: String,
}

/// A decoded sentence.
#[derive(Debug, Clone, PartialEq)]
pub enum Sentence {
    /// RMC.
    Rmc(Rmc),
    /// GGA.
    Gga(Gga),
    /// VTG.
    Vtg(Vtg),
    /// HDT.
    Hdt(Hdt),
    /// DPT.
    Dpt(Dpt),
    /// DBT.
    Dbt(Dbt),
    /// Valid, but not a type in [`SUPPORTED`].
    Unsupported(Unsupported),
}

impl Sentence {
    /// The three-letter sentence type (`"RMC"`), also for [`Sentence::Unsupported`].
    pub fn sentence_type(&self) -> &str {
        // Placeholder until SPEC-0005 is implemented.
        ""
    }

    /// The talker identifier as text (`"GP"`), also for [`Sentence::Unsupported`].
    pub fn talker(&self) -> &str {
        // Placeholder until SPEC-0005 is implemented.
        ""
    }
}

/// The field a [`ParseError`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    /// UTC time.
    Time,
    /// Date.
    Date,
    /// Latitude.
    Latitude,
    /// Longitude.
    Longitude,
    /// Speed over ground (knots or km/h).
    Speed,
    /// Course over ground, true.
    Course,
    /// Course over ground, magnetic.
    MagneticCourse,
    /// Magnetic variation.
    MagneticVariation,
    /// Heading.
    Heading,
    /// GGA fix quality.
    Quality,
    /// Satellites in use.
    Satellites,
    /// Horizontal dilution of precision.
    Hdop,
    /// Antenna altitude.
    Altitude,
    /// Geoid separation.
    GeoidSeparation,
    /// Depth.
    Depth,
    /// Transducer offset.
    DepthOffset,
}

/// Why a sentence was rejected. A valid sentence that is merely not supported is not an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    /// Framing or checksum failed (SPEC-0002), passed through unchanged.
    Sentence(SentenceError),
    /// The address field is too short to hold a talker and a sentence type.
    InvalidAddress,
    /// Too few or too many fields for the sentence type.
    FieldCount {
        /// Number of data fields found after the address.
        found: usize,
    },
    /// Not a plain decimal number: non-numeric, `nan`, `inf`, or with an exponent.
    InvalidNumber(Field),
    /// A number outside the range allowed for the field. Never clamped.
    OutOfRange(Field),
    /// A hemisphere letter is missing or is not N or S (latitude) or E or W (longitude).
    InvalidHemisphere(Field),
    /// A unit letter is missing or is not the one the field requires.
    InvalidUnit(Field),
    /// The date is malformed or impossible.
    InvalidDate,
    /// The time is malformed or impossible.
    InvalidTime,
    /// A VTG whose knots and km/h speeds differ by more than 0.1 kn.
    InconsistentSpeed,
}

/// One sentence type the decoder supports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SupportedSentence {
    /// Three-letter sentence type, upper case.
    pub sentence_type: &'static str,
    /// The fields that may be empty, each by name. The test corpus needs a valid example with that
    /// field absent for every name listed here (SPEC-0005 criterion 15).
    pub absent_cases: &'static [&'static str],
}

/// The one table of supported sentence types. Adding an entry without tests fails
/// `every_supported_sentence_has_examples`.
pub const SUPPORTED: &[SupportedSentence] = &[
    SupportedSentence {
        sentence_type: "RMC",
        absent_cases: &["time", "date", "position", "speed", "course", "variation"],
    },
    SupportedSentence {
        sentence_type: "GGA",
        absent_cases: &[
            "time",
            "position",
            "quality",
            "satellites",
            "hdop",
            "altitude",
            "geoid_separation",
        ],
    },
    SupportedSentence {
        sentence_type: "VTG",
        absent_cases: &["course_true", "course_magnetic", "speed"],
    },
    SupportedSentence {
        sentence_type: "HDT",
        absent_cases: &["heading"],
    },
    SupportedSentence {
        sentence_type: "DPT",
        absent_cases: &["depth", "offset"],
    },
    SupportedSentence {
        sentence_type: "DBT",
        absent_cases: &["depth"],
    },
];

/// Decodes one sentence: applies the SPEC-0002 framing and checksum check, then the fields.
///
/// Pure: no I/O, no clock, no state. Never panics, whatever the input.
pub fn parse(sentence: &str) -> Result<Sentence, ParseError> {
    // Placeholder until SPEC-0005 is implemented; the tests fail against it by design.
    let _ = sentence;
    Err(ParseError::Sentence(SentenceError::NonAscii))
}

#[cfg(test)]
mod tests;
