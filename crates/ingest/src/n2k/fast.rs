//! Fast-packet reassembly (SPEC-0024 criteria 5 to 12).

use std::time::Duration;

use super::{Frame, Message};

/// Bounds of an assembler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Most messages open at once.
    pub max_messages: usize,
    /// How long a message may stay open.
    pub timeout: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_messages: 64,
            timeout: Duration::from_secs(1),
        }
    }
}

/// Why a frame was not accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    /// A frame that cannot be one: too short, a bad total, a short frame that is not the last.
    Invalid,
    /// The counter is not the next one, or the sequence changed.
    OutOfOrder,
    /// A frame that is not a first one, and no message is open for it.
    Orphan,
}

/// What a frame did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reassembled {
    /// A whole message.
    Message(Message),
    /// The frame was kept; more are expected.
    Pending,
    /// The frame was not accepted.
    Rejected(Reject),
}

/// What an assembler has counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counters {
    /// Messages dropped because a new first frame came.
    pub restarted: u64,
    /// Frames rejected as out of order.
    pub out_of_order: u64,
    /// Frames rejected as orphans.
    pub orphans: u64,
    /// Frames rejected as invalid.
    pub invalid: u64,
    /// Messages that timed out.
    pub expired: u64,
    /// Messages dropped for a new one when the assembler was full.
    pub evicted: u64,
}

/// Joins the frames of fast-packet messages into whole messages; one per input.
#[derive(Debug)]
pub struct FastPacketAssembler {
    limits: Limits,
    is_fast: fn(u32) -> bool,
    counters: Counters,
}

impl FastPacketAssembler {
    /// An assembler; `is_fast` says whether a PGN is sent as a fast packet (Decision 3).
    pub fn new(limits: Limits, is_fast: fn(u32) -> bool) -> Self {
        Self {
            limits,
            is_fast,
            counters: Counters::default(),
        }
    }

    /// Takes one frame, received at `now`.
    pub fn push(&mut self, now: Duration, frame: Frame) -> Reassembled {
        let _ = (now, frame, self.limits, self.is_fast);
        Reassembled::Pending
    }

    /// Drops the messages open for longer than the timeout; the number dropped.
    pub fn expire(&mut self, now: Duration) -> usize {
        let _ = now;
        0
    }

    /// How many messages are open.
    pub fn open(&self) -> usize {
        0
    }

    /// The counters.
    pub fn counters(&self) -> Counters {
        self.counters
    }
}

#[cfg(test)]
mod tests;
