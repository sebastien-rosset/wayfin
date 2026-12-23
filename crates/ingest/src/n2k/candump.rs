//! The text forms of the Linux `candump` tool: one CAN frame per line (SPEC-0087).

use std::fmt::Write as _;
use std::time::Duration;

use super::gateway::{Direction, LineError, MAX_LINE_LEN};
use super::{CanId, Frame, MAX_FRAME_LEN};

/// The longest interface name, as the kernel allows.
pub const MAX_INTERFACE_LEN: usize = 15;

/// One frame of a recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CandumpFrame<'a> {
    /// The line's time stamp, if it has one: since 1970, since the start or since the line before.
    pub time: Option<Duration>,
    /// The interface it was seen on; the old console form names none.
    pub interface: Option<&'a str>,
    /// Transmitted only where the line says so.
    pub direction: Direction,
    /// The frame.
    pub frame: Frame,
}

/// A line that is no fault of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandumpLine<'a> {
    /// An NMEA 2000 frame.
    Frame(CandumpFrame<'a>),
    /// A comment, a header, or a frame that is not NMEA 2000.
    Other,
}

/// Reads one line of any `candump` form (SPEC-0087, criteria 1 to 5).
pub fn parse_candump(line: &str) -> Result<CandumpLine<'_>, LineError> {
    if line.len() > MAX_LINE_LEN {
        return Err(LineError::TooLong);
    }
    let line = line.trim_ascii();
    // A comment, or the header that early versions wrote before the frames.
    if line.is_empty() || line.starts_with('#') || line.starts_with("interface = ") {
        return Ok(CandumpLine::Other);
    }
    if let Some(rest) = line.strip_prefix("<0x") {
        let (id, rest) = rest.split_once('>').ok_or(LineError::Invalid)?;
        return console(None, None, Direction::Received, id, rest.trim_ascii_start());
    }
    let (time, rest) = match line.strip_prefix('(') {
        Some(rest) => {
            let (time, rest) = rest.split_once(')').ok_or(LineError::NotThisFormat)?;
            (Some(time), rest.trim_ascii_start())
        }
        None => (None, line),
    };
    let (interface, rest) = token(rest);
    let (second, after) = token(rest);
    if let Some((id, data)) = second.split_once('#') {
        return log_frame(time, interface, id, data, after);
    }
    let (direction, id, after) = match second {
        "RX" => (
            Direction::Received,
            token(flags(after)).0,
            token(flags(after)).1,
        ),
        "TX" => (
            Direction::Transmitted,
            token(flags(after)).0,
            token(flags(after)).1,
        ),
        _ => (Direction::Received, second, after),
    };
    if after.starts_with('[') {
        return console(time, Some(interface), direction, id, after);
    }
    // A log line that lost its interface, its identifier or its `#`.
    if interface.contains('#') || (time.is_some() && !id.is_empty()) {
        return Err(LineError::Invalid);
    }
    Err(LineError::NotThisFormat)
}

/// The first word of `text` and what follows it.
fn token(text: &str) -> (&str, &str) {
    match text.split_once(|c: char| c.is_ascii_whitespace()) {
        Some((first, rest)) => (first, rest.trim_ascii_start()),
        None => (text, ""),
    }
}

/// Past the bit-rate switch and error state columns of `candump -x`.
fn flags(mut text: &str) -> &str {
    for _ in 0..2 {
        let (first, rest) = token(text);
        if matches!(first, "-" | "B" | "E") {
            text = rest;
        }
    }
    text
}

/// The rest of a log line: `ID#DATA`, then `R` or `T` if the direction was recorded.
fn log_frame<'a>(
    time: Option<&str>,
    interface: &'a str,
    id: &str,
    data: &str,
    after: &str,
) -> Result<CandumpLine<'a>, LineError> {
    let time = read_time(time.ok_or(LineError::Invalid)?)?;
    let direction = match after {
        "" | "R" => Direction::Received,
        "T" => Direction::Transmitted,
        _ => return Err(LineError::Invalid),
    };
    let Some(id) = identifier(id)? else {
        return Ok(CandumpLine::Other);
    };
    // A remote request, or CAN FD with its second `#`.
    if data.starts_with('R') || data.starts_with('#') {
        return Ok(CandumpLine::Other);
    }
    // Eight bytes may be followed by the length code that was on the wire.
    let data = match data.split_once('_') {
        Some((data, code)) if data.len() == 2 * MAX_FRAME_LEN && code.len() == 1 => data,
        _ => data,
    };
    let (pairs, odd) = data.as_bytes().as_chunks::<2>();
    if !odd.is_empty() || pairs.len() > MAX_FRAME_LEN {
        return Err(LineError::Invalid);
    }
    let mut bytes = [0u8; MAX_FRAME_LEN];
    for (slot, [high, low]) in bytes.iter_mut().zip(pairs) {
        *slot = byte(*high, *low)?;
    }
    found(
        Some(time),
        Some(interface),
        direction,
        id,
        &bytes[..pairs.len()],
    )
}

/// The rest of a console line, from its `[n]`: the bytes, then what `-a` or `-8` add.
fn console<'a>(
    time: Option<&str>,
    interface: Option<&'a str>,
    direction: Direction,
    id: &str,
    text: &str,
) -> Result<CandumpLine<'a>, LineError> {
    let time = time.map(read_time).transpose()?;
    let (count, mut rest) = text
        .strip_prefix('[')
        .and_then(|text| text.split_once(']'))
        .ok_or(LineError::Invalid)?;
    let Some(id) = identifier(id)? else {
        return Ok(CandumpLine::Other);
    };
    // Two digits are the length of a CAN FD frame.
    if count.len() == 2 && count.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(CandumpLine::Other);
    }
    let count = match count.as_bytes() {
        [digit @ b'0'..=b'8'] => usize::from(digit - b'0'),
        _ => return Err(LineError::Invalid),
    };
    rest = rest.trim_ascii_start();
    if rest.starts_with("remote request") {
        return Ok(CandumpLine::Other);
    }
    let mut bytes = [0u8; MAX_FRAME_LEN];
    for slot in bytes.iter_mut().take(count) {
        let (word, after) = token(rest);
        let &[high, low] = word.as_bytes() else {
            return Err(LineError::Invalid);
        };
        *slot = byte(high, low)?;
        rest = after;
    }
    if !(rest.is_empty() || rest.starts_with('\'') || rest.starts_with('{')) {
        return Err(LineError::Invalid);
    }
    found(time, interface, direction, id, &bytes[..count])
}

fn found<'a>(
    time: Option<Duration>,
    interface: Option<&'a str>,
    direction: Direction,
    id: CanId,
    data: &[u8],
) -> Result<CandumpLine<'a>, LineError> {
    Ok(CandumpLine::Frame(CandumpFrame {
        time,
        interface,
        direction,
        frame: Frame::new(id, data).ok_or(LineError::Invalid)?,
    }))
}

/// Eight hex digits are a 29-bit identifier. `None` for an 11-bit one (three digits) and for one with a
/// flag above the 29 bits, as error frames have.
fn identifier(text: &str) -> Result<Option<CanId>, LineError> {
    if !matches!(text.len(), 3 | 8) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(LineError::Invalid);
    }
    let raw = u32::from_str_radix(text, 16).map_err(|_| LineError::Invalid)?;
    Ok((text.len() == 8).then(|| CanId::new(raw)).flatten())
}

fn byte(high: u8, low: u8) -> Result<u8, LineError> {
    let digit = |b: u8| char::from(b).to_digit(16).ok_or(LineError::Invalid);
    Ok((digit(high)? * 16 + digit(low)?) as u8)
}

/// The most digits of whole seconds that are read: some 3000 years.
const MAX_SECOND_DIGITS: usize = 11;

/// `seconds.fraction`, or the date and time of `-t A`.
fn read_time(text: &str) -> Result<Duration, LineError> {
    let (whole, fraction) = text.split_once('.').ok_or(LineError::Invalid)?;
    if !(1..=9).contains(&fraction.len()) {
        return Err(LineError::Invalid);
    }
    let nanos = number(fraction, 9)? * 10u64.pow(9 - fraction.len() as u32);
    let seconds = match whole.split_once(' ') {
        Some((date, time)) => date_time(date, time)?,
        None => number(whole, MAX_SECOND_DIGITS)?,
    };
    Ok(Duration::new(seconds, nanos as u32))
}

/// A run of decimal digits, at most `most` of them.
fn number(text: &str, most: usize) -> Result<u64, LineError> {
    if text.is_empty() || text.len() > most || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(LineError::Invalid);
    }
    text.parse().map_err(|_| LineError::Invalid)
}

/// Seconds since 1970 of `yyyy-mm-dd hh:mm:ss`, taken as written: only differences are used.
fn date_time(date: &str, time: &str) -> Result<u64, LineError> {
    let mut date = date.split('-');
    let mut time = time.split(':');
    let next =
        |parts: &mut std::str::Split<'_, char>| number(parts.next().ok_or(LineError::Invalid)?, 4);
    let (year, month, day) = (next(&mut date)?, next(&mut date)?, next(&mut date)?);
    let (hour, minute, second) = (next(&mut time)?, next(&mut time)?, next(&mut time)?);
    let valid = year >= 1970
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && hour < 24
        && minute < 60
        && second <= 60
        && date.next().is_none()
        && time.next().is_none();
    if !valid {
        return Err(LineError::Invalid);
    }
    // Days from the civil date, with the year starting in March so that the leap day is last.
    let year = if month <= 2 { year - 1 } else { year };
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = year * 365 + year / 4 - year / 100 + year / 400 + of_year - 719_468;
    Ok(((days * 24 + hour) * 60 + minute) * 60 + second)
}

/// The time at the start of a line, for one that gives no frame: a replay keeps to it too.
pub fn line_time(line: &str) -> Option<Duration> {
    let (time, _) = line.trim_ascii_start().strip_prefix('(')?.split_once(')')?;
    read_time(time).ok()
}

/// One line of the log form, without a line end; `None` when `interface` cannot be written or `time`
/// is too far to be read (SPEC-0087, criteria 10 and 11).
pub fn write_line(time: Duration, interface: &str, frame: &Frame) -> Option<String> {
    let writable = time.as_secs() < 10u64.pow(MAX_SECOND_DIGITS as u32)
        && (1..=MAX_INTERFACE_LEN).contains(&interface.len())
        && !interface.contains(|c: char| c.is_whitespace() || c.is_control());
    if !writable {
        return None;
    }
    let mut line = format!(
        "({:010}.{:06}) {interface} {:08X}#",
        time.as_secs(),
        time.subsec_micros(),
        frame.id().raw()
    );
    for byte in frame.data() {
        // Writing to a String does not fail.
        let _ = write!(line, "{byte:02X}");
    }
    Some(line)
}

#[cfg(test)]
mod tests;
