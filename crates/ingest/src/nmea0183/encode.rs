//! Encoders for the sentences a plotter says to an autopilot (SPEC-0022).

use geodesy::{Angle, Position};

use super::checksum;
use super::parse::{
    Apb, Bearing, BearingReference, Bod, Bwc, Bwr, CrossTrack, KNOT, PositionMode, Rmb, Steer,
    Talker, UtcTime, Validity, WaypointBearingData, WaypointId, Wpl, Xte,
};

const NAUTICAL_MILE: f64 = 1852.0;
const LONGEST_NAME: usize = 8;
/// Characters that frame, separate or escape in a sentence, and so may not be in a name.
const RESERVED: &str = ",*$!\\^~";

/// The longest sentence written, `$` to the checksum: 82 characters less `\r\n` (SPEC-0022, Decision 4).
pub const MAX_OUTPUT_LEN: usize = 80;

/// Why a sentence was not written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncodeError {
    /// The sentence is void: the engine does not say "no data" with a sentence.
    Void,
    /// The mode is not a live fix; the decoder would read the sentence as void.
    ModeNotLive,
    /// A number is not finite, or a distance is negative.
    InvalidNumber(&'static str),
    /// A position, angle or time that cannot be written.
    OutOfRange(&'static str),
    /// A waypoint name that is empty, too long or holds a character that may not be in one.
    InvalidName,
    /// The sentence would be longer than [`MAX_OUTPUT_LEN`].
    TooLong,
    /// A cross-track error that is not zero has no side to steer to.
    NoDirection,
}

// --- Formats --------------------------------------------------------------------------------------------------

fn finite(value: f64, field: &'static str) -> Result<f64, EncodeError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(EncodeError::InvalidNumber(field))
    }
}

/// Degrees from 0 up to but not including 360, to a tenth, after rounding.
fn degrees(angle: Angle, field: &'static str) -> Result<String, EncodeError> {
    let degrees = finite(angle.degrees(), field)?.rem_euclid(360.0);
    // A value that rounds up to 360.0 is 0.0.
    let tenths = (degrees * 10.0).round() as u32 % 3600;
    Ok(format!("{}.{}", tenths / 10, tenths % 10))
}

/// The largest number of thousandths or tenths written: far beyond any real distance or speed (10^9
/// nautical miles), small enough for an `f64` to count exactly and for the sentence to hold.
const LARGEST_COUNT: f64 = 1.0e12;

/// A distance in nautical miles to a thousandth, from metres; never negative.
fn miles(metres: f64, field: &'static str) -> Result<String, EncodeError> {
    let metres = finite(metres, field)?;
    if metres < 0.0 {
        return Err(EncodeError::InvalidNumber(field));
    }
    let thousandths = (metres / NAUTICAL_MILE * 1000.0).round();
    if thousandths >= LARGEST_COUNT {
        return Err(EncodeError::OutOfRange(field));
    }
    let thousandths = thousandths as u64;
    Ok(format!("{}.{:03}", thousandths / 1000, thousandths % 1000))
}

/// A speed in knots to a tenth, from metres per second; negative when moving away.
fn knots(metres_per_second: f64, field: &'static str) -> Result<String, EncodeError> {
    let tenths = (finite(metres_per_second, field)? / KNOT * 10.0).round();
    if tenths.abs() >= LARGEST_COUNT {
        return Err(EncodeError::OutOfRange(field));
    }
    let tenths = tenths as i64;
    let sign = if tenths < 0 { "-" } else { "" };
    let tenths = tenths.unsigned_abs();
    Ok(format!("{sign}{}.{}", tenths / 10, tenths % 10))
}

/// One coordinate as `ddmm.mmmm` (or `dddmm.mmmm`) and its hemisphere letter. The rounding is done on
/// the whole number of ten-thousandths of a minute, so that it carries into the degree.
fn coordinate(
    degrees: f64,
    width: usize,
    positive: &'static str,
    negative: &'static str,
) -> [String; 2] {
    let units = (degrees.abs() * 60.0 * 10_000.0).round() as u64;
    let (whole, rest) = (units / 600_000, units % 600_000);
    // No hemisphere at zero, and 180 degrees west is 180 degrees east.
    let either = units == 0 || units == 180 * 600_000;
    let letter = if !either && degrees.is_sign_negative() {
        negative
    } else {
        positive
    };
    [
        format!("{whole:0width$}{:02}.{:04}", rest / 10_000, rest % 10_000),
        letter.to_string(),
    ]
}

/// Latitude, `N` or `S`, longitude and `E` or `W`; four empty fields for no position.
fn position(position: Option<Position>) -> Vec<String> {
    match position {
        Some(position) => {
            let [lat, ns] = coordinate(position.latitude_degrees(), 2, "N", "S");
            let [lon, ew] = coordinate(position.longitude_degrees(), 3, "E", "W");
            vec![lat, ns, lon, ew]
        }
        None => vec![String::new(); 4],
    }
}

/// `hhmmss.ss`, rounded to a hundredth of a second and carried into the minute, hour and day.
fn utc(time: Option<UtcTime>) -> Result<String, EncodeError> {
    let Some(time) = time else {
        return Ok(String::new());
    };
    let second = finite(time.second, "time")?;
    if time.hour > 23 || time.minute > 59 || !(0.0..60.0).contains(&second) {
        return Err(EncodeError::OutOfRange("time"));
    }
    let hundredths = (second * 100.0).round() as u32;
    let day = 24 * 60 * 6000;
    let total = ((u32::from(time.hour) * 60 + u32::from(time.minute)) * 6000 + hundredths) % day;
    let (hour, minute, rest) = (total / 360_000, total / 6000 % 60, total % 6000);
    Ok(format!(
        "{hour:02}{minute:02}{:02}.{:02}",
        rest / 100,
        rest % 100
    ))
}

/// Whether a name may be written: 1 to 8 printable ASCII characters, none of them reserved.
pub(super) fn check_name(text: &str) -> Result<(), EncodeError> {
    let printable = |b: u8| (0x20..0x7F).contains(&b);
    let fine = (1..=LONGEST_NAME).contains(&text.len())
        && text.bytes().all(printable)
        && !text.contains(|c| RESERVED.contains(c));
    if fine {
        Ok(())
    } else {
        Err(EncodeError::InvalidName)
    }
}

fn name(name: Option<&WaypointId>) -> Result<String, EncodeError> {
    match name {
        Some(name) => {
            check_name(name.as_str())?;
            Ok(name.as_str().to_string())
        }
        None => Ok(String::new()),
    }
}

/// A live mode as its letter; none when absent. Anything the decoder reads as void is an error.
fn mode(mode: Option<PositionMode>) -> Result<Option<String>, EncodeError> {
    let letter = match mode {
        None => return Ok(None),
        Some(PositionMode::Autonomous) => 'A',
        Some(PositionMode::Differential) => 'D',
        Some(PositionMode::RtkFloat) => 'F',
        Some(PositionMode::Precise) => 'P',
        Some(PositionMode::RtkInteger) => 'R',
        Some(_) => return Err(EncodeError::ModeNotLive),
    };
    Ok(Some(letter.to_string()))
}

fn flag(flag: Option<bool>) -> String {
    match flag {
        Some(true) => "A",
        Some(false) => "V",
        None => "",
    }
    .to_string()
}

/// A cross-track error as its magnitude and the direction to steer.
fn cross_track(error: Option<CrossTrack>) -> Result<[String; 2], EncodeError> {
    let Some(error) = error else {
        return Ok([String::new(), String::new()]);
    };
    let distance = miles(error.distance, "cross-track error")?;
    let steer = match error.steer {
        Some(Steer::Left) => "L",
        Some(Steer::Right) => "R",
        // No side is needed for no error; for any other an autopilot would have to choose one.
        None if distance == "0.000" => "",
        None => return Err(EncodeError::NoDirection),
    };
    Ok([distance, steer.to_string()])
}

/// A bearing and its reference letter.
fn bearing(bearing: Option<Bearing>) -> Result<[String; 2], EncodeError> {
    let Some(bearing) = bearing else {
        return Ok([String::new(), String::new()]);
    };
    let reference = match bearing.reference {
        BearingReference::True => "T",
        BearingReference::Magnetic => "M",
    };
    Ok([degrees(bearing.angle, "bearing")?, reference.to_string()])
}

/// A bearing whose reference letter the sentence fixes.
fn fixed_bearing(angle: Option<Angle>, letter: &str) -> Result<[String; 2], EncodeError> {
    let value = match angle {
        Some(angle) => degrees(angle, "bearing")?,
        None => String::new(),
    };
    Ok([value, letter.to_string()])
}

/// `$` talker, formatter, the fields, `*` and the checksum.
fn sentence(talker: Talker, formatter: &str, fields: &[String]) -> Result<String, EncodeError> {
    let body = format!("{}{formatter},{}", talker.as_str(), fields.join(","));
    let text = format!("${body}*{:02X}", checksum(&body));
    if text.len() > MAX_OUTPUT_LEN {
        return Err(EncodeError::TooLong);
    }
    Ok(text)
}

// --- Sentences -------------------------------------------------------------------------------------------------

/// APB: status, cycle-lock status, cross-track error, direction to steer, unit, arrival circle,
/// perpendicular, bearing origin to destination, destination, bearing to destination, heading to steer,
/// mode when there is one.
pub fn apb(talker: Talker, sentence_in: &Apb) -> Result<String, EncodeError> {
    let Validity::Valid(data) = &sentence_in.status else {
        return Err(EncodeError::Void);
    };
    let mut fields = vec!["A".to_string(), "A".to_string()];
    fields.extend(cross_track(data.cross_track)?);
    fields.push("N".to_string());
    fields.push(flag(data.arrival_circle_entered));
    fields.push(flag(data.perpendicular_passed));
    fields.extend(bearing(data.bearing_origin_to_destination)?);
    fields.push(name(data.destination.as_ref())?);
    fields.extend(bearing(data.bearing_to_destination)?);
    fields.extend(bearing(data.heading_to_steer)?);
    fields.extend(mode(data.mode)?);
    sentence(talker, "APB", &fields)
}

/// RMB: status, cross-track error and direction, origin, destination, destination position, range,
/// bearing, closing velocity, arrival, mode.
pub fn rmb(talker: Talker, sentence_in: &Rmb) -> Result<String, EncodeError> {
    let Validity::Valid(data) = &sentence_in.status else {
        return Err(EncodeError::Void);
    };
    let mut fields = vec!["A".to_string()];
    fields.extend(cross_track(data.cross_track)?);
    fields.push(name(data.origin.as_ref())?);
    fields.push(name(data.destination.as_ref())?);
    fields.extend(position(data.destination_position));
    fields.push(match data.range {
        Some(range) => miles(range, "range")?,
        None => String::new(),
    });
    fields.push(match data.bearing {
        Some(angle) => degrees(angle, "bearing")?,
        None => String::new(),
    });
    fields.push(match data.closing_velocity {
        Some(speed) => knots(speed, "closing velocity")?,
        None => String::new(),
    });
    fields.push(flag(data.arrival));
    fields.extend(mode(data.mode)?);
    sentence(talker, "RMB", &fields)
}

/// XTE: status, cycle-lock status, cross-track error, direction to steer, unit, mode.
pub fn xte(talker: Talker, sentence_in: &Xte) -> Result<String, EncodeError> {
    let Validity::Valid(data) = &sentence_in.status else {
        return Err(EncodeError::Void);
    };
    let mut fields = vec!["A".to_string(), "A".to_string()];
    fields.extend(cross_track(data.cross_track)?);
    fields.push("N".to_string());
    fields.extend(mode(data.mode)?);
    sentence(talker, "XTE", &fields)
}

/// The fields of BWC and BWR, which are the same.
fn waypoint_bearing(
    talker: Talker,
    formatter: &str,
    status: &Validity<WaypointBearingData>,
) -> Result<String, EncodeError> {
    let Validity::Valid(data) = status else {
        return Err(EncodeError::Void);
    };
    let mut fields = vec![utc(data.time)?];
    fields.extend(position(data.position));
    fields.extend(fixed_bearing(data.bearing_true, "T")?);
    fields.extend(fixed_bearing(data.bearing_magnetic, "M")?);
    fields.push(match data.distance {
        Some(distance) => miles(distance, "distance")?,
        None => String::new(),
    });
    fields.push("N".to_string());
    fields.push(name(data.waypoint.as_ref())?);
    fields.extend(mode(data.mode)?);
    sentence(talker, formatter, &fields)
}

/// BWC: bearing and distance to a waypoint along a great circle.
pub fn bwc(talker: Talker, sentence_in: &Bwc) -> Result<String, EncodeError> {
    waypoint_bearing(talker, "BWC", &sentence_in.status)
}

/// BWR: the same along a rhumb line.
pub fn bwr(talker: Talker, sentence_in: &Bwr) -> Result<String, EncodeError> {
    waypoint_bearing(talker, "BWR", &sentence_in.status)
}

/// BOD: true bearing, magnetic bearing, destination and origin.
pub fn bod(talker: Talker, sentence_in: &Bod) -> Result<String, EncodeError> {
    let mut fields = Vec::new();
    fields.extend(fixed_bearing(sentence_in.bearing_true, "T")?);
    fields.extend(fixed_bearing(sentence_in.bearing_magnetic, "M")?);
    fields.push(name(sentence_in.destination.as_ref())?);
    fields.push(name(sentence_in.origin.as_ref())?);
    sentence(talker, "BOD", &fields)
}

/// WPL: position and name of a waypoint.
pub fn wpl(talker: Talker, sentence_in: &Wpl) -> Result<String, EncodeError> {
    let mut fields = position(sentence_in.position);
    fields.push(name(sentence_in.name.as_ref())?);
    sentence(talker, "WPL", &fields)
}

#[cfg(test)]
mod tests;
