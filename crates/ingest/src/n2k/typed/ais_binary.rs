//! The binary AIS messages of the bus, PGNs 129795 and 129797 (SPEC-0088).
//!
//! Their last field has a variable length, which the generated tables do not describe, so the
//! payload is read by hand. Anything absent, unknown or cut off is `None`, never zero.

use crate::nmea0183::ais::application::{Application, Carrier, read};
use crate::nmea0183::ais::{Bits, Mmsi};

use super::ais::{AisTransceiver, transceiver_of};
use super::ais_static::AisHeader;

/// The area code and the function number in front of the data.
const ID_BITS: usize = 16;

/// PGN 129795 (message 6) or 129797 (message 8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AisBinary {
    /// The header.
    pub header: AisHeader,
    /// Who it is for; `None` for the broadcast, 129797.
    pub addressed: Option<AisBinaryAddressee>,
    /// The application data; `None` when the stated number of bits does not fit what was sent.
    pub application: Option<AisApplicationData>,
}

/// What only an addressed binary message says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AisBinaryAddressee {
    /// The sequence number as sent.
    pub sequence_id: Option<u8>,
    /// The station the message is for.
    pub destination: Option<Mmsi>,
    /// True when the message is a retransmission.
    pub retransmit: Option<bool>,
}

/// The data of a binary message, as sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AisApplicationData {
    /// Designated area code, 10 bits.
    pub area_code: u16,
    /// Function identifier, 6 bits.
    pub function: u8,
    /// The data after the identifier.
    pub data: Bits,
}

impl AisBinary {
    /// What SPEC-0070 knows of the data. It is read at each call.
    pub fn content(&self) -> Option<Application> {
        let application = self.application.as_ref()?;
        let carrier = Carrier {
            addressed: self.addressed.is_some(),
            slot: false,
        };
        read(
            carrier,
            application.area_code,
            application.function,
            &application.data,
        )
    }
}

/// 129795.
pub(super) fn addressed(payload: &[u8]) -> AisBinary {
    let flags = payload.get(10).copied();
    AisBinary {
        header: header(payload),
        addressed: Some(AisBinaryAddressee {
            sequence_id: payload.get(5).map(|b| b >> 6),
            destination: mmsi(payload, 6),
            retransmit: flags.map(|b| b & 0x40 != 0),
        }),
        application: application(payload, 11),
    }
}

/// 129797.
pub(super) fn broadcast(payload: &[u8]) -> AisBinary {
    AisBinary {
        header: header(payload),
        addressed: None,
        application: application(payload, 6),
    }
}

fn header(payload: &[u8]) -> AisHeader {
    let first = payload.first().copied();
    AisHeader {
        // 62 is out of range and 63 unknown.
        message_type: first.map(|b| b & 0x3F).filter(|t| *t < 62),
        repeat: first.map(|b| b >> 6),
        mmsi: mmsi(payload, 1),
        transceiver: transceiver(payload),
    }
}

/// How the message came.
pub(super) fn transceiver(payload: &[u8]) -> Option<AisTransceiver> {
    transceiver_of(u64::from((payload.get(5)? >> 1) & 0x1F))
}

/// Four bytes, little-endian. The three highest values are reserved, out of range and unknown.
fn mmsi(payload: &[u8], at: usize) -> Option<Mmsi> {
    let bytes = payload.get(at..at + 4)?;
    let value = u32::from_le_bytes(bytes.try_into().ok()?);
    (value < u32::MAX - 2).then_some(Mmsi(value))
}

/// The number of bits at `at`, and the data after it.
fn application(payload: &[u8], at: usize) -> Option<AisApplicationData> {
    let stated = payload.get(at..at + 2)?;
    let stated = u16::from_le_bytes(stated.try_into().ok()?);
    // All ones is unknown.
    if stated == u16::MAX {
        return None;
    }
    let length = usize::from(stated);
    let bytes = payload.get(at + 2..)?;
    if length < ID_BITS || length > bytes.len() * 8 {
        return None;
    }
    // The data is in the order of the AIS bits: the first is the highest of the first byte.
    let bits = Bits::from_bits(
        bytes
            .iter()
            .flat_map(|byte| (0..8).map(move |i| byte & (0x80 >> i) != 0))
            .take(length),
    );
    Some(AisApplicationData {
        area_code: u16::try_from(bits.unsigned(0, 10)?).ok()?,
        function: u8::try_from(bits.unsigned(10, 6)?).ok()?,
        data: bits.slice(ID_BITS, length - ID_BITS)?,
    })
}

#[cfg(test)]
mod tests;
