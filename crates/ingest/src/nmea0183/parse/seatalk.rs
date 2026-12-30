//! SeaTalk datagrams that a converter carries in `$STALK` or `$PSMDST` (SPEC-0215). The layouts
//! are those Signal K's parser reads, after Thomas Knauf's reference.

use super::*;

/// The data of one datagram: what its command says, everything else empty. SI units.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SeaTalk {
    /// Depth below the transducer, metres.
    pub depth: Option<f64>,
    /// The transducer says that it is defective.
    pub depth_void: bool,
    /// Apparent wind angle, radians, positive to starboard.
    pub wind_angle: Option<f64>,
    /// Apparent wind speed.
    pub wind_speed: Option<f64>,
    /// Speed through the water.
    pub speed_through_water: Option<f64>,
    /// The trip log, metres.
    pub trip: Option<f64>,
    /// The total log, metres.
    pub log: Option<f64>,
    /// Water temperature, kelvin.
    pub water_temperature: Option<f64>,
    /// Speed over the ground.
    pub speed_over_ground: Option<f64>,
    /// Course over the ground, magnetic, radians.
    pub course_magnetic: Option<f64>,
    /// Magnetic heading, radians.
    pub heading_magnetic: Option<f64>,
    /// Rudder angle, radians, positive to starboard.
    pub rudder: Option<f64>,
    /// Magnetic variation, radians, positive east.
    pub variation: Option<f64>,
}

/// Metres in a nautical mile.
const MILE: f64 = 1852.0;

/// The count of data bytes after the first that a command which is read has.
fn extra(command: u8) -> Option<u8> {
    Some(match command {
        0x53 | 0x99 => 0,
        0x10 | 0x11 | 0x20 | 0x27 | 0x52 | 0x9C => 1,
        0x00 | 0x21 | 0x22 => 2,
        0x25 | 0x26 => 4,
        0x84 => 6,
        _ => return None,
    })
}

/// A byte of one or two hexadecimal digits; none for an empty field.
fn byte(text: &str) -> Result<Option<u8>, ParseError> {
    if text.is_empty() {
        return Ok(None);
    }
    let digits = text.len() <= 2 && text.bytes().all(|b| b.is_ascii_hexdigit());
    digits
        .then(|| u8::from_str_radix(text, 16).ok())
        .flatten()
        .map(Some)
        .ok_or(ParseError::InvalidNumber(Field::Datagram))
}

/// Two bytes, the low one first.
fn word(low: u8, high: u8) -> u32 {
    u32::from(low) + (u32::from(high) << 8)
}

/// The heading of `84` and `9C`: `u` is the upper half of the attribute.
fn heading(u: u8, vw: u8) -> f64 {
    let halves = match u & 0x0C {
        0x0C => 2,
        0 => 0,
        _ => 1,
    };
    let degrees = u32::from(u & 3) * 90 + u32::from(vw & 0x3F) * 2 + halves;
    f64::from(degrees % 360).to_radians()
}

/// Signed whole degrees, as radians.
fn signed(value: u8) -> f64 {
    f64::from(value.cast_signed()).to_radians()
}

/// Decodes the fields of a `STALK` or `PSMDST`: command, attribute and data.
pub(super) fn decode(fields: &[&str]) -> Result<Sentence, ParseError> {
    let bytes = fields
        .iter()
        .take(MAX_BYTES + 1)
        .map(|field| byte(field))
        .collect::<Result<Vec<_>, _>>()?;
    let count = || ParseError::FieldCount {
        found: fields.len(),
    };
    // The command and the attribute say what the rest is, so neither may be left out.
    let [Some(command), Some(attribute), data @ ..] = bytes.as_slice() else {
        return Err(count());
    };
    let (command, attribute) = (*command, *attribute);
    let Some(extra) = extra(command) else {
        return Ok(Sentence::Unsupported(Unsupported {
            talker: TALKER.to_string(),
            sentence_type: SENTENCE_TYPE.to_string(),
        }));
    };
    if attribute & 0x0F != extra || data.len() != usize::from(extra) + 1 {
        return Err(count());
    }
    // A value whose bytes are not all there is not there.
    let d = |index: usize| data.get(index).copied().flatten();
    let le = |at: usize| Some(word(d(at)?, d(at + 1)?));
    let u = attribute >> 4;
    let mut read = SeaTalk::default();
    match command {
        0x00 => {
            read.depth_void = d(0).is_some_and(|flags| flags & 0x04 != 0);
            // The reference reads fifteen bits; the top one would make a depth of a kilometre.
            let feet = d(0).and(le(1)).filter(|_| !read.depth_void);
            let feet = feet.map(|tenths| tenths & 0x7FFF);
            read.depth = feet.map(|tenths| f64::from(tenths) / 10.0 * FOOT);
        }
        0x10 => {
            if let (Some(high), Some(low)) = (d(0), d(1)) {
                read.wind_angle = Some(angle_off_the_bow(word(low, high))?);
            }
        }
        0x11 => {
            read.wind_speed = d(0).zip(d(1)).and_then(|(whole, tenths)| {
                let knots = f64::from(whole & 0x7F) + f64::from(tenths & 0x0F) / 10.0;
                (whole & 0x80 == 0).then_some(knots * KNOT)
            });
        }
        0x20 => read.speed_through_water = le(0).map(|v| f64::from(v) / 10.0 * KNOT),
        0x21 => {
            read.trip = le(0)
                .zip(d(2))
                .map(|(low, high)| f64::from(low + (u32::from(high & 0x0F) << 16)) / 100.0 * MILE);
        }
        0x22 => read.log = le(0).map(|v| f64::from(v) / 10.0 * MILE),
        0x25 => {
            read.log = le(0).map(|low| f64::from(low + (u32::from(u) << 16)) / 10.0 * MILE);
            read.trip = le(2)
                .zip(d(4))
                .map(|(low, high)| f64::from(low + (u32::from(high & 0x0F) << 16)) / 100.0 * MILE);
        }
        0x26 => {
            let valid = d(4).is_some_and(|flags| flags & 0x40 != 0);
            read.speed_through_water = le(0).filter(|_| valid).map(|v| f64::from(v) / 100.0 * KNOT);
        }
        0x27 => {
            read.water_temperature = le(0).map(|v| (f64::from(v) - 100.0) / 10.0 + 273.15);
        }
        0x52 => read.speed_over_ground = le(0).map(|v| f64::from(v) / 10.0 * KNOT),
        0x53 => {
            read.course_magnetic = d(0).map(|vw| {
                let whole = u32::from(u & 3) * 90 + u32::from(vw & 0x3F) * 2;
                let degrees = f64::from(whole) + f64::from(u & 0x0C) / 8.0;
                (degrees % 360.0).to_radians()
            });
        }
        0x84 => {
            read.heading_magnetic = d(0).map(|vw| heading(u, vw));
            read.rudder = d(4).map(signed);
        }
        0x9C => {
            read.heading_magnetic = d(0).map(|vw| heading(u, vw));
            read.rudder = d(1).map(signed);
        }
        // 99, the last command that `extra` knows.
        _ => read.variation = d(0).map(|west| -signed(west)),
    }
    Ok(Sentence::SeaTalk(read))
}

/// The wind angle of `10`, in halves of a degree clockwise from the bow.
fn angle_off_the_bow(halves: u32) -> Result<f64, ParseError> {
    if halves >= 720 {
        return Err(ParseError::OutOfRange(Field::Datagram));
    }
    let degrees = f64::from(halves) / 2.0;
    let degrees = if degrees > 180.0 {
        degrees - 360.0
    } else {
        degrees
    };
    Ok(degrees.to_radians())
}

/// The talker and type that the sources of both wrappers are named by.
pub(super) const TALKER: &str = "ST";
pub(super) const SENTENCE_TYPE: &str = "ALK";

/// The most bytes a datagram has: command, attribute and 16 of data.
const MAX_BYTES: usize = 18;
