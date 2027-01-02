//! The text lines of three gateways (SPEC-0024 criteria 13 to 16).

use crate::output::OutputMessage;
use std::time::Duration;

use super::{CanId, Frame, MAX_PAYLOAD_LEN as MAX_MESSAGE_LEN, Message};

/// The longest line the parsers accept, as the framer's limit.
pub const MAX_LINE_LEN: usize = 512;

/// The longest message of the ISO 11783 transport protocol.
const MAX_JOINED_LEN: usize = 1785;

/// Why a line was not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineError {
    /// The line is longer than [`MAX_LINE_LEN`].
    TooLong,
    /// The line is not of this format.
    NotThisFormat,
    /// The line is of this format and a field is not valid.
    Invalid,
}

/// Whether a Yacht Devices line is a message received from the network or one the gateway sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// `R`: received from NMEA 2000.
    Received,
    /// `T`: sent to NMEA 2000.
    Transmitted,
}

/// A line of the Yacht Devices RAW format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawLine {
    /// The gateway's time stamp, as a time of day or since start (Decision 7).
    pub time: Duration,
    /// Received or transmitted.
    pub direction: Direction,
    /// The frame.
    pub frame: Frame,
}

/// A line of an iKonvert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IkonvertLine {
    /// A message from the network.
    Message(Message),
    /// Any other `PDGY` sentence (status, acknowledgement, error).
    Other,
}

/// Cuts the line end off.
fn without_line_end(line: &str) -> &str {
    line.trim_end_matches(['\r', '\n'])
}

/// A hex digit's value.
fn nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// A whole token of hex digits as a number, at most `max_digits` of them.
fn hex_number(token: &str, max_digits: usize) -> Option<u32> {
    if token.is_empty() || token.len() > max_digits {
        return None;
    }
    token
        .bytes()
        .try_fold(0u32, |acc, b| Some(acc * 16 + u32::from(nibble(b)?)))
}

/// A token of exactly `digits` decimal digits.
fn decimal_digits(token: &str, digits: usize) -> Option<u64> {
    if token.len() != digits {
        return None;
    }
    token.bytes().try_fold(0u64, |acc, b| {
        b.is_ascii_digit().then(|| acc * 10 + u64::from(b - b'0'))
    })
}

/// A non-empty token of decimal digits, `None` when it has anything else or is above `max`.
fn decimal_up_to(token: &str, max: u64) -> Option<u64> {
    if token.is_empty() || !token.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Leading zeros can make a token long; saturate rather than overflow.
    let value = token
        .bytes()
        .fold(0u64, |acc, b| (acc * 10 + u64::from(b - b'0')).min(max + 1));
    (value <= max).then_some(value)
}

/// A time of day from its hours, minutes, seconds and milliseconds.
fn time_of_day(hours: u64, minutes: u64, seconds: u64, millis: u64) -> Option<Duration> {
    (hours < 24 && minutes < 60 && seconds < 60)
        .then(|| Duration::from_millis(((hours * 60 + minutes) * 60 + seconds) * 1000 + millis))
}

/// Reads a Yacht Devices RAW line (criterion 13).
pub fn parse_yacht_devices_raw(line: &str) -> Result<RawLine, LineError> {
    if line.len() > MAX_LINE_LEN {
        return Err(LineError::TooLong);
    }
    let mut tokens = without_line_end(line).split(' ');
    let (Some(time), Some(direction), Some(id)) = (tokens.next(), tokens.next(), tokens.next())
    else {
        return Err(LineError::Invalid);
    };
    let time = raw_time(time).ok_or(LineError::Invalid)?;
    let direction = match direction {
        "R" => Direction::Received,
        "T" => Direction::Transmitted,
        _ => return Err(LineError::Invalid),
    };
    let id = hex_number(id, 8)
        .and_then(CanId::new)
        .ok_or(LineError::Invalid)?;
    let mut data = Vec::with_capacity(super::MAX_FRAME_LEN);
    for token in tokens {
        let [high, low] = token.as_bytes() else {
            return Err(LineError::Invalid);
        };
        let (Some(high), Some(low)) = (nibble(*high), nibble(*low)) else {
            return Err(LineError::Invalid);
        };
        data.push(high * 16 + low);
    }
    if data.is_empty() {
        return Err(LineError::Invalid);
    }
    let frame = Frame::new(id, &data).ok_or(LineError::Invalid)?;
    Ok(RawLine {
        time,
        direction,
        frame,
    })
}

/// `hh:mm:ss.ddd`.
fn raw_time(token: &str) -> Option<Duration> {
    let bytes = token.as_bytes();
    if bytes.len() != 12 || bytes[2] != b':' || bytes[5] != b':' || bytes[8] != b'.' {
        return None;
    }
    time_of_day(
        decimal_digits(token.get(0..2)?, 2)?,
        decimal_digits(token.get(3..5)?, 2)?,
        decimal_digits(token.get(6..8)?, 2)?,
        decimal_digits(token.get(9..12)?, 3)?,
    )
}

/// The bytes that ask an Actisense gateway to send a message that the output guard allowed (SPEC-0151).
pub fn actisense_send_frame(message: &OutputMessage) -> Vec<u8> {
    const DLE: u8 = 0x10;
    const STX: u8 = 0x02;
    const ETX: u8 = 0x03;
    /// "Send this message".
    const SEND: u8 = 0x94;
    /// To every device.
    const EVERYONE: u8 = 0xFF;
    let data = message.data();
    let pgn = message.pgn().to_le_bytes();
    // A guarded message is at most one fast packet, so both lengths fit a byte.
    let length = data.len() as u8;
    let mut body = vec![
        SEND,
        length.wrapping_add(6),
        message.priority(),
        pgn[0],
        pgn[1],
        pgn[2],
        EVERYONE,
        length,
    ];
    body.extend_from_slice(data);
    let sum = body.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
    body.push(sum.wrapping_neg());
    let mut frame = vec![DLE, STX];
    for byte in body {
        if byte == DLE {
            frame.push(DLE);
        }
        frame.push(byte);
    }
    frame.extend([DLE, ETX]);
    frame
}

/// What a binary frame of an Actisense gateway is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActisenseFrame {
    /// A message from the bus.
    Received(Message),
    /// A CAN frame from the bus, which may be a part of a fast packet.
    Raw(Frame),
    /// A message or a frame that was sent to the bus.
    Sent,
    /// The gateway talking about itself.
    Other,
}

/// Reads a frame of an Actisense binary stream: command, length, body and checksum, without the
/// marks around them (SPEC-0096 criteria 2 and 3, SPEC-0107 criteria 1 to 5).
pub fn parse_actisense_binary(frame: &[u8]) -> Result<ActisenseFrame, LineError> {
    const NGT_RECEIVED: u8 = 0x93;
    const NGT_SENT: u8 = 0x94;
    const RAW_RECEIVED: u8 = 0x95;
    const RAW_SENT: u8 = 0x96;
    const N2K_RECEIVED: u8 = 0xD0;
    const N2K_SENT: u8 = 0xD1;
    // Every frame ends in a checksum, and all of it adds up to zero.
    let sum = frame.iter().fold(0u8, |sum, b| sum.wrapping_add(*b));
    let [command, rest @ .., _] = frame else {
        return Err(LineError::Invalid);
    };
    if sum != 0 {
        return Err(LineError::Invalid);
    }
    if matches!(*command, N2K_RECEIVED | N2K_SENT) {
        // Two bytes of length, which counts everything but the checksum.
        let [low, high, body @ ..] = rest else {
            return Err(LineError::Invalid);
        };
        if usize::from(u16::from_le_bytes([*low, *high])) != frame.len() - 1 {
            return Err(LineError::Invalid);
        }
        return match *command {
            N2K_RECEIVED => n2k_message(body).map(ActisenseFrame::Received),
            _ => Ok(ActisenseFrame::Sent),
        };
    }
    // One byte of length, which counts what is between it and the checksum.
    let [length, body @ ..] = rest else {
        return Err(LineError::Invalid);
    };
    if body.len() != usize::from(*length) {
        return Err(LineError::Invalid);
    }
    match *command {
        NGT_RECEIVED => ngt_message(body).map(ActisenseFrame::Received),
        RAW_RECEIVED => raw_can_frame(body).map(ActisenseFrame::Raw),
        NGT_SENT | RAW_SENT => Ok(ActisenseFrame::Sent),
        _ => Ok(ActisenseFrame::Other),
    }
}

/// The body of a `0x93` frame.
fn ngt_message(body: &[u8]) -> Result<Message, LineError> {
    let [
        priority,
        low,
        middle,
        high,
        destination,
        source,
        _,
        _,
        _,
        _,
        count,
        data @ ..,
    ] = body
    else {
        return Err(LineError::Invalid);
    };
    let pgn = u32::from_le_bytes([*low, *middle, *high, 0]);
    if *priority > 7 || pgn > 0x3FFFF || data.len() != usize::from(*count) {
        return Err(LineError::Invalid);
    }
    binary_message(pgn, *priority, *source, *destination, data, MAX_MESSAGE_LEN)
}

/// The body of a `0xD0` frame: the identifier's parts, a control byte, a time and the data.
fn n2k_message(body: &[u8]) -> Result<Message, LineError> {
    let [
        destination,
        source,
        specific,
        format,
        page_and_priority,
        _,
        _,
        _,
        _,
        _,
        data @ ..,
    ] = body
    else {
        return Err(LineError::Invalid);
    };
    // Below 240 the specific byte is an address, which is not a part of the PGN.
    let extension = if *format >= 240 { *specific } else { 0 };
    let pgn = u32::from_le_bytes([extension, *format, page_and_priority & 3, 0]);
    let priority = page_and_priority >> 2 & 7;
    // The gateway hands over a message it has already joined, whatever sent it (SPEC-0192).
    binary_message(pgn, priority, *source, *destination, data, MAX_JOINED_LEN)
}

/// The body of a `0x95` frame: a time, the identifier and the data.
fn raw_can_frame(body: &[u8]) -> Result<Frame, LineError> {
    let [_, _, a, b, c, d, data @ ..] = body else {
        return Err(LineError::Invalid);
    };
    let id = CanId::new(u32::from_le_bytes([*a, *b, *c, *d])).ok_or(LineError::Invalid)?;
    Frame::new(id, data).ok_or(LineError::Invalid)
}

fn binary_message(
    pgn: u32,
    priority: u8,
    source: u8,
    destination: u8,
    data: &[u8],
    longest: usize,
) -> Result<Message, LineError> {
    if data.len() > longest {
        return Err(LineError::Invalid);
    }
    Ok(Message {
        pgn,
        priority,
        source,
        destination: (destination != 255).then_some(destination),
        time: None,
        data: data.to_vec(),
    })
}

/// Reads an Actisense N2K ASCII line (criterion 14).
pub fn parse_actisense_ascii(line: &str) -> Result<Message, LineError> {
    if line.len() > MAX_LINE_LEN {
        return Err(LineError::TooLong);
    }
    let Some(rest) = line.strip_prefix('A') else {
        return Err(LineError::NotThisFormat);
    };
    let mut parts = rest.splitn(4, ' ');
    let (Some(time), Some(address), Some(pgn), Some(payload)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(LineError::Invalid);
    };
    let time = actisense_time(time).ok_or(LineError::Invalid)?;
    if address.len() != 5 || pgn.len() != 5 {
        return Err(LineError::Invalid);
    }
    let address = hex_number(address, 5).ok_or(LineError::Invalid)?;
    let pgn = hex_number(pgn, 5).ok_or(LineError::Invalid)?;
    let destination = (address >> 4 & 0xFF) as u8;
    Ok(Message {
        pgn: pgn & 0x3FFFF,
        priority: (address & 7) as u8,
        source: (address >> 12) as u8,
        destination: (destination != 255).then_some(destination),
        time: Some(time),
        data: actisense_payload(payload)?,
    })
}

/// `hhmmss` with an optional `.ddd`.
fn actisense_time(token: &str) -> Option<Duration> {
    let (whole, millis) = match token.split_once('.') {
        Some((whole, millis)) => (whole, decimal_digits(millis, 3)?),
        None => (token, 0),
    };
    time_of_day(
        decimal_digits(whole.get(0..2)?, 2)?,
        decimal_digits(whole.get(2..4)?, 2)?,
        decimal_digits(whole.get(4..)?, 2)?,
        millis,
    )
}

/// The hex payload: whole bytes, white space only between them, ending at the first other character.
fn actisense_payload(text: &str) -> Result<Vec<u8>, LineError> {
    let mut data = Vec::new();
    let mut high = None;
    for byte in text.bytes() {
        if let Some(value) = nibble(byte) {
            match high.take() {
                None => high = Some(value),
                Some(high) => {
                    if data.len() == MAX_MESSAGE_LEN {
                        return Err(LineError::Invalid);
                    }
                    data.push(high * 16 + value);
                }
            }
        } else if byte.is_ascii_whitespace() && high.is_none() {
            continue;
        } else if byte.is_ascii_whitespace() {
            return Err(LineError::Invalid);
        } else {
            break;
        }
    }
    if high.is_some() || data.is_empty() {
        return Err(LineError::Invalid);
    }
    Ok(data)
}

/// Reads an iKonvert line (criterion 15).
pub fn parse_ikonvert(line: &str) -> Result<IkonvertLine, LineError> {
    if line.len() > MAX_LINE_LEN {
        return Err(LineError::TooLong);
    }
    let line = without_line_end(line);
    let Some(body) = line
        .strip_prefix("!PDGY")
        .or_else(|| line.strip_prefix("$PDGY"))
    else {
        return Err(LineError::NotThisFormat);
    };
    if !body.is_empty() && !body.starts_with(',') {
        return Err(LineError::NotThisFormat);
    }
    if !line.starts_with('!') {
        return Ok(IkonvertLine::Other);
    }
    let body = without_checksum(body);
    let fields: Vec<&str> = body.split(',').skip(1).collect();
    let numeric = fields
        .first()
        .is_some_and(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()));
    if !numeric {
        return Ok(IkonvertLine::Other);
    }
    let [pgn, priority, source, destination, timer, data] = fields.as_slice() else {
        return Err(LineError::Invalid);
    };
    let invalid = || LineError::Invalid;
    let destination = decimal_up_to(destination, 255).ok_or_else(invalid)? as u8;
    Ok(IkonvertLine::Message(Message {
        pgn: decimal_up_to(pgn, 0x3FFFF).ok_or_else(invalid)? as u32,
        priority: decimal_up_to(priority, 7).ok_or_else(invalid)? as u8,
        source: decimal_up_to(source, 251).ok_or_else(invalid)? as u8,
        destination: (destination != 255).then_some(destination),
        time: Some(ikonvert_timer(timer).ok_or_else(invalid)?),
        data: base64(data)?,
    }))
}

/// Removes a trailing `*hh`.
fn without_checksum(body: &str) -> &str {
    match body
        .len()
        .checked_sub(3)
        .and_then(|at| body.split_at_checked(at))
    {
        Some((rest, tail))
            if tail.starts_with('*') && tail.bytes().skip(1).all(|b| b.is_ascii_hexdigit()) =>
        {
            rest
        }
        _ => body,
    }
}

/// Seconds with up to three decimals, 0 to 99999.999.
fn ikonvert_timer(token: &str) -> Option<Duration> {
    let (seconds, fraction) = match token.split_once('.') {
        Some((seconds, fraction)) => (seconds, fraction),
        None => (token, ""),
    };
    if fraction.len() > 3 || (token.contains('.') && fraction.is_empty()) {
        return None;
    }
    let seconds = decimal_up_to(seconds, 99_999)?;
    let millis = if fraction.is_empty() {
        0
    } else {
        decimal_digits(fraction, fraction.len())? * 10u64.pow(3 - fraction.len() as u32)
    };
    Some(Duration::from_millis(seconds * 1000 + millis))
}

/// Standard base64, with or without padding; at most 223 bytes.
fn base64(text: &str) -> Result<Vec<u8>, LineError> {
    let digits = text.trim_end_matches('=');
    let padding = text.len() - digits.len();
    let valid_padding = match digits.len() % 4 {
        0 => padding == 0,
        2 => padding == 0 || padding == 2,
        3 => padding == 0 || padding == 1,
        _ => false,
    };
    if !valid_padding || digits.is_empty() {
        return Err(LineError::Invalid);
    }
    let mut data = Vec::with_capacity(digits.len() * 3 / 4);
    let (mut bits, mut count) = (0u32, 0u32);
    for byte in digits.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(LineError::Invalid),
        };
        bits = bits * 64 + u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            if data.len() == MAX_MESSAGE_LEN {
                return Err(LineError::Invalid);
            }
            data.push((bits >> count & 0xFF) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Ok(data)
}

#[cfg(test)]
mod tests;
