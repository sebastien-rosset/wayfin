//! The ISO 11783 transport protocol, heard and joined, never answered (SPEC-0192).

use std::time::Duration;

use super::Frame;
use super::fast::{Counters, Reassembled};

/// The connection management messages.
pub const CONNECTION: u32 = 60_416;
/// The data frames.
pub const DATA: u32 = 60_160;
/// The longest message the protocol carries: 255 frames of 7 bytes.
pub const MAX_TRANSPORT_LEN: usize = 1785;

/// Joins the frames of transport protocol transfers; one per input.
#[derive(Debug, Default)]
pub(crate) struct TransportAssembler {
    max_transfers: usize,
}

impl TransportAssembler {
    pub(crate) fn new(max_transfers: usize) -> Self {
        Self { max_transfers }
    }

    pub(crate) fn push(&mut self, _now: Duration, _frame: Frame) -> Reassembled {
        Reassembled::Pending
    }

    pub(crate) fn expire(&mut self, _now: Duration) -> usize {
        0
    }

    pub(crate) fn open(&self) -> usize {
        0
    }

    pub(crate) fn counters(&self) -> Counters {
        Counters::default()
    }
}

#[cfg(test)]
mod tests;
