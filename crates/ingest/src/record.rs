//! Received lines in the forms a recording keeps them (SPEC-0095). Pure: time is an argument, nothing
//! is read or written, nothing panics.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::time::Duration;

use crate::n2k::candump::{CandumpLine, parse_candump, write_line};
use crate::n2k::fast::split;
use crate::n2k::gateway::{
    ActisenseFrame, Direction, IkonvertLine, parse_actisense_ascii, parse_actisense_binary,
    parse_ikonvert, parse_yacht_devices_raw,
};
use crate::n2k::pgn::is_fast;
use crate::n2k::stream::GatewayFormat;
use crate::n2k::{Frame, MAX_PAYLOAD_LEN, Message, transport};
use crate::nmea0183::checksum;
use crate::nmea0183::tag::MAX_TAG_BLOCK_LEN;

/// A received message that no `candump` line can hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unrecorded;

/// Turns the lines of one gateway connection into the lines of a `candump` log.
#[derive(Debug)]
pub struct Candump {
    format: GatewayFormat,
    /// The one interface of a `candump` input that the connection reads.
    interface: Option<String>,
    /// The next fast-packet sequence of each sender and group, for messages that are split.
    sequences: BTreeMap<(u8, u32), u8>,
}

impl Candump {
    /// The recorder of a connection with this format.
    pub fn new(format: GatewayFormat, interface: Option<String>) -> Self {
        Self {
            format,
            interface,
            sequences: BTreeMap::new(),
        }
    }

    /// The log lines for one received line, at `time` since 1970, under the name `name`. None for a
    /// line that carries no frame.
    ///
    /// # Errors
    ///
    /// [`Unrecorded`] for a message that no frames can carry.
    pub fn lines(
        &mut self,
        time: Duration,
        name: &str,
        line: &[u8],
    ) -> Result<Vec<String>, Unrecorded> {
        // The one binary input: its line is a frame of an Actisense gateway, not text.
        if self.format == GatewayFormat::ActisenseBinary {
            return match parse_actisense_binary(line) {
                Ok(ActisenseFrame::Received(message)) => self.split(time, name, &message),
                Ok(ActisenseFrame::Raw(frame)) => {
                    written(time, name, &frame, Direction::Received).map(|line| vec![line])
                }
                _ => Ok(Vec::new()),
            };
        }
        let Ok(text) = std::str::from_utf8(line) else {
            return Ok(Vec::new());
        };
        let (frame, direction) = match self.format {
            // Read above.
            GatewayFormat::ActisenseBinary => return Ok(Vec::new()),
            GatewayFormat::YachtDevicesRaw => match parse_yacht_devices_raw(text) {
                Ok(raw) => (raw.frame, raw.direction),
                Err(_) => return Ok(Vec::new()),
            },
            GatewayFormat::Candump => match parse_candump(text) {
                Ok(CandumpLine::Frame(found))
                    if self
                        .interface
                        .as_deref()
                        .is_none_or(|wanted| found.interface == Some(wanted)) =>
                {
                    (found.frame, found.direction)
                }
                _ => return Ok(Vec::new()),
            },
            GatewayFormat::ActisenseAscii => {
                return match parse_actisense_ascii(text) {
                    Ok(message) => self.split(time, name, &message),
                    Err(_) => Ok(Vec::new()),
                };
            }
            GatewayFormat::Ikonvert => {
                return match parse_ikonvert(text) {
                    Ok(IkonvertLine::Message(message)) => self.split(time, name, &message),
                    _ => Ok(Vec::new()),
                };
            }
        };
        written(time, name, &frame, direction).map(|line| vec![line])
    }

    /// The lines of a message that came whole.
    fn split(
        &mut self,
        time: Duration,
        name: &str,
        message: &Message,
    ) -> Result<Vec<String>, Unrecorded> {
        let length = message.data.len();
        let frames = if length > MAX_PAYLOAD_LEN {
            transport::frames(message).ok_or(Unrecorded)?
        } else {
            let sequence = self
                .sequences
                .entry((message.source, message.pgn))
                .or_default();
            let frames = split(message, is_fast, *sequence).ok_or(Unrecorded)?;
            *sequence = sequence.wrapping_add(1) & 7;
            frames
        };
        frames
            .iter()
            .map(|frame| written(time, name, frame, Direction::Received))
            .collect()
    }
}

fn written(
    time: Duration,
    name: &str,
    frame: &Frame,
    direction: Direction,
) -> Result<String, Unrecorded> {
    let mut line = write_line(time, name, frame).ok_or(Unrecorded)?;
    if direction == Direction::Transmitted {
        line.push_str(" T");
    }
    Ok(line)
}

/// A sentence behind a tag block with the time it was received and its connection, byte for byte. A
/// line that has a tag block keeps it and gets no second one: the sender's address is added to it.
pub fn tagged(time: Duration, source: &str, sender: Option<IpAddr>, line: &[u8]) -> Vec<u8> {
    if line.starts_with(b"\\") {
        return sender
            .and_then(|address| addressed(line, address))
            .unwrap_or_else(|| line.to_vec());
    }
    let mut block = format!("s:{source},c:{}", time.as_millis());
    if let Some(address) = sender {
        block.push_str(&format!(",a:{address}"));
    }
    let mut out = format!("\\{block}*{:02X}\\", checksum(&block)).into_bytes();
    out.extend_from_slice(line);
    out
}

/// A line with `a:` added to the tag block it came with, or `None` to keep it as it is: a block that
/// is not sound, that has an `a` already, or that would get too long.
fn addressed(line: &[u8], address: IpAddr) -> Option<Vec<u8>> {
    let mut parts = line.strip_prefix(b"\\")?.splitn(2, |&byte| byte == b'\\');
    let (block, sentence) = (std::str::from_utf8(parts.next()?).ok()?, parts.next()?);
    let (content, digits) = block.rsplit_once('*')?;
    if u8::from_str_radix(digits, 16).ok()? != checksum(content)
        || content.split(',').any(|entry| entry.starts_with("a:"))
    {
        return None;
    }
    let comma = if content.is_empty() { "" } else { "," };
    let content = format!("{content}{comma}a:{address}");
    let block = format!("{content}*{:02X}", checksum(&content));
    if block.len() > MAX_TAG_BLOCK_LEN {
        return None;
    }
    let mut out = format!("\\{block}\\").into_bytes();
    out.extend_from_slice(sentence);
    Some(out)
}

/// A line of a recording with its time moved by `shift` milliseconds (SPEC-0156): the time of a
/// `candump` line, or of the tag block that [`tagged`] added. The caller knows which lines came with
/// a tag block of their own and leaves those. `None` when there is nothing to change.
pub fn retimed(line: &[u8], shift: i64) -> Option<Vec<u8>> {
    match line.first()? {
        b'(' => retimed_candump(line, shift),
        b'\\' => retimed_tagged(line, shift),
        _ => None,
    }
}

/// `millis` moved by `shift`, not before 1970.
fn moved(millis: u64, shift: i64) -> u64 {
    millis.saturating_add_signed(shift)
}

fn number(text: &str) -> Option<u64> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse().ok())?
}

fn retimed_candump(line: &[u8], shift: i64) -> Option<Vec<u8>> {
    let close = line.iter().position(|&b| b == b')')?;
    let (time, rest) = (line.get(1..close)?, line.get(close + 1..)?);
    let (seconds, micros) = std::str::from_utf8(time).ok()?.split_once('.')?;
    if micros.len() != 6 {
        return None;
    }
    let time = number(seconds)?
        .checked_mul(1_000_000)?
        .checked_add(number(micros)?)?
        .saturating_add_signed(shift.saturating_mul(1000));
    let mut out = format!("({:010}.{:06})", time / 1_000_000, time % 1_000_000).into_bytes();
    out.extend_from_slice(rest);
    Some(out)
}

fn retimed_tagged(line: &[u8], shift: i64) -> Option<Vec<u8>> {
    let inner = line.get(1..)?;
    let close = inner.iter().position(|&b| b == b'\\')?;
    let block = std::str::from_utf8(inner.get(..close)?).ok()?;
    let sentence = inner.get(close + 1..)?;
    let (fields, sum) = block.rsplit_once('*')?;
    let (source, rest) = fields.strip_prefix("s:")?.rsplit_once(",c:")?;
    let (time, sender) = match rest.split_once(",a:") {
        Some((time, address)) => (time, Some(address.parse().ok()?)),
        None => (rest, None),
    };
    let time = number(time)?;
    let ours = sum == format!("{:02X}", checksum(fields)) && !source.contains(',');
    if !ours {
        return None;
    }
    Some(tagged(
        Duration::from_millis(moved(time, shift)),
        source,
        sender,
        sentence,
    ))
}

#[cfg(test)]
mod tests;
