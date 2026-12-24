//! NMEA 2000 carried in NMEA 0183 sentences (SPEC-0094).

use super::gateway::LineError;
use super::{CanId, Frame, MAX_FRAME_LEN, MAX_PAYLOAD_LEN, Message};
use crate::nmea0183::checksum;

/// The longest sentence: a `$PCDIN` of the longest message, its fields and a line end.
const MAX_LINE_LEN: usize = 2 * MAX_PAYLOAD_LEN + 40;

/// What a sentence carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wrapped {
    /// One received CAN frame.
    Frame(Frame),
    /// One whole message.
    Message(Message),
    /// A frame that the multiplexer sent, which is not news from the bus.
    Transmitted,
}

/// Reads a `$MXPGN` or `$PCDIN` sentence. `None` for any other line.
pub fn parse_wrapped(line: &str) -> Option<Result<Wrapped, LineError>> {
    let read: fn(&[&str]) -> Option<Wrapped> = if line.starts_with("$MXPGN,") {
        mxpgn
    } else if line.starts_with("$PCDIN,") {
        pcdin
    } else {
        return None;
    };
    let fields = fields(line.trim_end_matches(['\r', '\n']));
    Some(
        fields
            .and_then(|fields| read(&fields))
            .ok_or(LineError::Invalid),
    )
}

/// The fields after the address, when the line's checksum is right.
fn fields(line: &str) -> Option<Vec<&str>> {
    if line.len() > MAX_LINE_LEN {
        return None;
    }
    let (body, digits) = line.strip_prefix('$')?.rsplit_once('*')?;
    (digits.len() == 2 && u8::try_from(hex(digits, 2)?).ok()? == checksum(body))
        .then(|| body.split(',').skip(1).collect())
}

/// A number of exactly `digits` hexadecimal digits.
fn hex(text: &str, digits: usize) -> Option<u32> {
    let all = text.len() == digits && text.bytes().all(|b| b.is_ascii_hexdigit());
    all.then(|| u32::from_str_radix(text, 16).ok()).flatten()
}

/// One to `most` bytes of two hexadecimal digits each.
fn bytes(text: &str, most: usize) -> Option<Vec<u8>> {
    if text.is_empty() || !text.len().is_multiple_of(2) || text.len() > most * 2 || !text.is_ascii()
    {
        return None;
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| u8::try_from(hex(std::str::from_utf8(pair).ok()?, 2)?).ok())
        .collect()
}

/// A parameter group number, which has 18 bits.
fn number(text: &str) -> Option<u32> {
    hex(text, 6).filter(|pgn| *pgn <= 0x3_FFFF)
}

fn mxpgn(fields: &[&str]) -> Option<Wrapped> {
    let [pgn, attribute, data] = fields else {
        return None;
    };
    let pgn = number(pgn)?;
    let attribute = hex(attribute, 4)?;
    let priority = (attribute >> 12) & 7;
    let length = usize::try_from((attribute >> 8) & 0xF).ok()?;
    let address = attribute & 0xFF;
    let mut data = bytes(data, MAX_FRAME_LEN)?;
    if data.len() != length {
        return None;
    }
    if attribute & 0x8000 != 0 {
        return Some(Wrapped::Transmitted);
    }
    data.reverse();
    // Below 240, the low byte of an identifier is the destination, which a received frame does not
    // name here: it is read as sent to everybody.
    let group = if (pgn >> 8) & 0xFF < 240 {
        (pgn & !0xFF) | 0xFF
    } else {
        pgn
    };
    let id = CanId::new((priority << 26) | (group << 8) | address)?;
    Frame::new(id, &data).map(Wrapped::Frame)
}

fn pcdin(fields: &[&str]) -> Option<Wrapped> {
    let [pgn, _time, source, data] = fields else {
        return None;
    };
    Some(Wrapped::Message(Message {
        pgn: number(pgn)?,
        priority: 6,
        source: u8::try_from(hex(source, 2)?).ok()?,
        destination: None,
        time: None,
        data: bytes(data, MAX_PAYLOAD_LEN)?,
    }))
}

#[cfg(test)]
mod tests;
