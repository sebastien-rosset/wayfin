//! NMEA 2000: the CAN identifier, frames and whole messages.
//!
//! Spec: `specs/0024-nmea2000-frames-and-gateway-lines.md`. Pure: time is an argument, nothing is
//! read or written, nothing panics. What a PGN means is #81; the transports are #82.

use std::time::Duration;

pub mod candump;
pub mod claim;
pub mod course;
pub mod fast;
pub mod gateway;
pub mod pgn;
pub mod rules;
pub mod stream;
pub mod transport;
pub mod typed;
pub mod wrapped;

/// The most data bytes a CAN frame carries.
pub const MAX_FRAME_LEN: usize = 8;

/// The most payload bytes of a fast-packet message: 6 in the first frame and 7 in each of the
/// 31 that follow.
pub const MAX_PAYLOAD_LEN: usize = 223;

/// A 29-bit CAN identifier as NMEA 2000 uses it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CanId(u32);

impl CanId {
    /// The largest identifier.
    pub const MAX: u32 = 0x1FFF_FFFF;

    /// An identifier from its 29 bits; `None` when `raw` has more.
    pub fn new(raw: u32) -> Option<Self> {
        (raw <= Self::MAX).then_some(Self(raw))
    }

    /// The 29 bits.
    pub fn raw(self) -> u32 {
        self.0
    }

    /// An identifier from its parts (SPEC-0024 criterion 3).
    pub fn from_parts(priority: u8, pgn: u32, source: u8, destination: Option<u8>) -> Option<Self> {
        if priority > 7 || pgn > 0x3FFFF {
            return None;
        }
        let low = if is_addressed(pgn >> 8 & 0xFF) {
            if pgn & 0xFF != 0 {
                return None;
            }
            u32::from(destination.unwrap_or(255))
        } else {
            if destination.is_some() {
                return None;
            }
            pgn & 0xFF
        };
        let group = (pgn & 0x3FF00) + low;
        Some(Self(
            (u32::from(priority) << 26) + (group << 8) + u32::from(source),
        ))
    }

    /// Priority, 0 (highest) to 7.
    pub fn priority(self) -> u8 {
        (self.0 >> 26 & 7) as u8
    }

    /// The parameter group number; for an addressed (PDU1) group the destination is not in it.
    pub fn pgn(self) -> u32 {
        let group = self.0 >> 8 & 0x3FFFF;
        if is_addressed(group >> 8 & 0xFF) {
            group & 0x3FF00
        } else {
            group
        }
    }

    /// The sending device's address.
    pub fn source(self) -> u8 {
        (self.0 & 0xFF) as u8
    }

    /// The destination of an addressed group, 255 being every device; `None` for a broadcast group.
    pub fn destination(self) -> Option<u8> {
        is_addressed(self.0 >> 16 & 0xFF).then_some((self.0 >> 8 & 0xFF) as u8)
    }
}

/// A PDU format below 240 is addressed (PDU1): the byte after it is the destination.
fn is_addressed(pdu_format: u32) -> bool {
    pdu_format < 240
}

/// One CAN frame: an identifier and up to 8 data bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    id: CanId,
    data: [u8; MAX_FRAME_LEN],
    len: u8,
}

impl Frame {
    /// A frame; `None` when `data` is longer than 8 bytes.
    pub fn new(id: CanId, data: &[u8]) -> Option<Self> {
        if data.len() > MAX_FRAME_LEN {
            return None;
        }
        let mut bytes = [0u8; MAX_FRAME_LEN];
        bytes[..data.len()].copy_from_slice(data);
        Some(Self {
            id,
            data: bytes,
            len: data.len() as u8,
        })
    }

    /// The identifier.
    pub fn id(&self) -> CanId {
        self.id
    }

    /// The data bytes.
    pub fn data(&self) -> &[u8] {
        &self.data[..usize::from(self.len)]
    }
}

/// A whole NMEA 2000 message: what one device sent as one parameter group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// The parameter group number.
    pub pgn: u32,
    /// Priority, 0 (highest) to 7.
    pub priority: u8,
    /// The sender's address.
    pub source: u8,
    /// The destination of an addressed message; `None` for a broadcast (or every device).
    pub destination: Option<u8>,
    /// The gateway's time stamp, as it gives it (SPEC-0024, Decision 7).
    pub time: Option<Duration>,
    /// The payload bytes.
    pub data: Vec<u8>,
}

#[cfg(test)]
mod tests;
