//! The binary AIS messages of the bus, PGNs 129795 and 129797 (SPEC-0088).
//!
//! Their last field has a variable length: as many bits as the field before it says. Anything absent, unknown or cut off is `None`, never zero.

use crate::nmea0183::ais::application::{Application, Carrier, read};
use crate::nmea0183::ais::{Bits, Mmsi};

use super::Typed;
use super::ais_static::{AisHeader, header, mmsi};
use super::messages::Message;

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

/// PGNs 129795 and 129797. The rules have refused a number of bits under 16.
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(Typed::AisBinary(match message {
        Message::AisAddressedBinaryMessage(m) => AisBinary {
            header: header(
                m.message_id,
                m.repeat_indicator,
                m.source_id,
                m.ais_transceiver_information,
            )
            .known_type(),
            addressed: Some(AisBinaryAddressee {
                sequence_id: m.sequence_number.and_then(|n| u8::try_from(n).ok()),
                destination: mmsi(m.destination_id),
                retransmit: m.retransmit_flag.map(|flag| flag.code != 0),
            }),
            application: application(
                m.number_of_bits_in_binary_data_field,
                m.binary_data.as_deref(),
            ),
        },
        Message::AisBinaryBroadcastMessage(m) => AisBinary {
            header: header(
                m.message_id,
                m.repeat_indicator,
                m.source_id,
                m.ais_transceiver_information,
            )
            .known_type(),
            addressed: None,
            application: application(
                m.number_of_bits_in_binary_data_field,
                m.binary_data.as_deref(),
            ),
        },
        _ => return None,
    }))
}

/// The application data: the identifier and the bits after it, as many as the message states.
fn application(stated: Option<u64>, bytes: Option<&[u8]>) -> Option<AisApplicationData> {
    let length = usize::try_from(stated?).ok()?;
    let bytes = bytes?;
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
