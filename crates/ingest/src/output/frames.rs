//! A message as the CAN frames of a gateway that takes frames (SPEC-0190): the engine is a device on
//! the bus there, and writes its own address.

use core::fmt::Write as _;

use crate::n2k::fast::split;
use crate::n2k::pgn::is_fast;
use crate::n2k::{Frame, Message};

use super::OutputMessage;

/// What a device says to keep its address and be known: acknowledgement, request, claim, the lists
/// of PGNs, heartbeat and product information. None of them says anything of the boat.
const MANAGEMENT: [u32; 6] = [59_392, 59_904, 60_928, 126_464, 126_993, 126_996];

/// The frames of one message, made only from a message that the guard allowed or from one that
/// manages an address, so that nothing else reaches a wire.
#[derive(Debug, PartialEq, Eq)]
pub struct Frames(Vec<Frame>);

impl OutputMessage {
    /// The message as frames from `source` to every device; `sequence` tells one long message from
    /// the next.
    pub fn framed(self, source: u8, sequence: u8) -> Option<Frames> {
        let message = Message {
            pgn: self.pgn,
            priority: self.priority,
            source,
            destination: None,
            time: None,
            data: self.data,
        };
        split(&message, is_fast, sequence).map(Frames)
    }
}

impl Frames {
    /// The frames of a message that manages an address; `None` for any other.
    pub fn management(message: &Message, sequence: u8) -> Option<Self> {
        if !MANAGEMENT.contains(&message.pgn) {
            return None;
        }
        split(message, is_fast, sequence).map(Frames)
    }

    /// Them.
    pub fn frames(&self) -> &[Frame] {
        &self.0
    }

    /// The lines that ask a Yacht Devices gateway to send them: identifier and bytes in hexadecimal,
    /// ending `CR LF`.
    pub fn raw_lines(&self) -> Vec<u8> {
        let mut text = String::new();
        for frame in &self.0 {
            // Writing to a string does not fail.
            let _ = write!(text, "{:08X}", frame.id().raw());
            for byte in frame.data() {
                let _ = write!(text, " {byte:02X}");
            }
            text.push_str("\r\n");
        }
        text.into_bytes()
    }
}
