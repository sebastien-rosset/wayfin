//! The ISO 11783 transport protocol, heard and joined, never answered (SPEC-0192).

use std::time::Duration;

use super::fast::{Counters, Reassembled, Reject};
use super::{CanId, Frame, MAX_FRAME_LEN, Message};

/// The connection management messages.
pub const CONNECTION: u32 = 60_416;
/// The data frames.
pub const DATA: u32 = 60_160;
/// The longest message the protocol carries: 255 frames of 7 bytes.
pub const MAX_TRANSPORT_LEN: usize = 1785;

/// How long a transfer may be quiet: the longest wait the protocol has between two of its frames.
const TIMEOUT: Duration = Duration::from_millis(1250);

/// The control codes of the connection management messages.
const REQUEST_TO_SEND: u8 = 16;
const CLEAR_TO_SEND: u8 = 17;
const END_OF_MESSAGE: u8 = 19;
const ANNOUNCE: u8 = 32;
const ABORT: u8 = 255;

/// The destination that means every device.
const EVERYBODY: u8 = 255;

/// The frames that carry this message as a transport protocol transfer, as [`TransportAssembler`]
/// joins them back: a broadcast announcement, or a request to send to its one destination, and the
/// data frames. For a message that a gateway gave whole and that no fast packet or single frame holds.
/// `None` when it is too short or too long for the protocol, or no identifier has its parts.
pub(crate) fn frames(message: &Message) -> Option<Vec<Frame>> {
    let size = u16::try_from(message.data.len()).ok()?;
    if message.data.len() <= MAX_FRAME_LEN || message.data.len() > MAX_TRANSPORT_LEN {
        return None;
    }
    let count = u8::try_from(message.data.len().div_ceil(7)).ok()?;
    let to = message.destination.unwrap_or(EVERYBODY);
    let id = |pgn| CanId::from_parts(message.priority, pgn, message.source, Some(to));
    let control = if to == EVERYBODY {
        ANNOUNCE
    } else {
        REQUEST_TO_SEND
    };
    let [low, high] = size.to_le_bytes();
    let [a, b, c, _] = message.pgn.to_le_bytes();
    let mut frames = vec![Frame::new(
        id(CONNECTION)?,
        &[control, low, high, count, 0xFF, a, b, c],
    )?];
    let data = id(DATA)?;
    for (number, chunk) in (1..=count).zip(message.data.chunks(7)) {
        let mut bytes = [0xFF; MAX_FRAME_LEN];
        bytes[0] = number;
        bytes[1..=chunk.len()].copy_from_slice(chunk);
        frames.push(Frame::new(data, &bytes)?);
    }
    Some(frames)
}

/// A transfer being joined.
#[derive(Debug)]
struct Transfer {
    /// Who sends and who to, [`EVERYBODY`] for a broadcast.
    from: u8,
    to: u8,
    pgn: u32,
    priority: u8,
    data: Vec<u8>,
    /// Which data frames have been heard.
    heard: Vec<bool>,
    missing: usize,
    last: Duration,
}

/// Joins the frames of transport protocol transfers; one per input.
#[derive(Debug, Default)]
pub(crate) struct TransportAssembler {
    max_transfers: usize,
    open: Vec<Transfer>,
    counters: Counters,
}

impl TransportAssembler {
    pub(crate) fn new(max_transfers: usize) -> Self {
        Self {
            max_transfers,
            ..Self::default()
        }
    }

    /// Takes one frame of [`CONNECTION`] or [`DATA`].
    pub(crate) fn push(&mut self, now: Duration, frame: Frame) -> Reassembled {
        self.expire(now);
        let id = frame.id();
        let (source, destination) = (id.source(), id.destination().unwrap_or(EVERYBODY));
        let Ok(bytes) = <[u8; 8]>::try_from(frame.data()) else {
            self.remove(source, destination);
            return self.invalid();
        };
        if id.pgn() == DATA {
            return self.data(now, source, destination, bytes);
        }
        let [control, low, high, packets, _, a, b, c] = bytes;
        let pgn = u32::from_le_bytes([a, b, c, 0]);
        match control {
            REQUEST_TO_SEND | ANNOUNCE => {
                self.remove(source, destination)
                    .then(|| self.counters.restarted += 1);
                let size = usize::from(u16::from_le_bytes([low, high]));
                let valid = (MAX_FRAME_LEN + 1..=MAX_TRANSPORT_LEN).contains(&size)
                    && usize::from(packets) == size.div_ceil(7)
                    && (control == ANNOUNCE) == (destination == EVERYBODY)
                    && joinable(pgn);
                if !valid {
                    return self.invalid();
                }
                // The count never exceeds the limit, so one eviction makes room.
                if self.open.len() >= self.max_transfers.max(1) {
                    self.evict_quietest();
                }
                self.open.push(Transfer {
                    from: source,
                    to: destination,
                    pgn,
                    priority: id.priority(),
                    data: vec![0; size],
                    heard: vec![false; usize::from(packets)],
                    missing: usize::from(packets),
                    last: now,
                });
            }
            // The receiver speaks: it keeps the transfer the other way alive or ends it.
            CLEAR_TO_SEND => {
                if let Some(index) = self.find(destination, source) {
                    self.open[index].last = now;
                }
            }
            END_OF_MESSAGE => self.end(destination, source, pgn),
            ABORT => {
                self.end(source, destination, pgn);
                self.end(destination, source, pgn);
            }
            _ => return self.invalid(),
        }
        Reassembled::Pending
    }

    fn data(&mut self, now: Duration, from: u8, to: u8, bytes: [u8; 8]) -> Reassembled {
        let Some(index) = self.find(from, to) else {
            self.counters.orphans += 1;
            return Reassembled::Rejected(Reject::Orphan);
        };
        let transfer = &mut self.open[index];
        let [number, rest @ ..] = bytes;
        let Some(slot) = usize::from(number)
            .checked_sub(1)
            .filter(|slot| *slot < transfer.heard.len())
        else {
            self.open.remove(index);
            return self.invalid();
        };
        // A broadcast is never sent again, so a skipped number is a lost frame. Waiting for it
        // would let a later broadcast, whose announcement was lost too, fill the hole.
        if to == EVERYBODY && slot > transfer.heard.len() - transfer.missing {
            self.open.remove(index);
            self.counters.out_of_order += 1;
            return Reassembled::Rejected(Reject::OutOfOrder);
        }
        for (target, byte) in transfer.data.iter_mut().skip(slot * 7).zip(rest) {
            *target = byte;
        }
        transfer.last = now;
        if !std::mem::replace(&mut transfer.heard[slot], true) {
            transfer.missing -= 1;
        }
        if transfer.missing > 0 {
            return Reassembled::Pending;
        }
        let done = self.open.remove(index);
        // An addressed group is one whose second byte is below 240 (PDU1).
        let addressed = (done.pgn >> 8 & 0xFF) < 240;
        Reassembled::Message(Message {
            pgn: done.pgn,
            priority: done.priority,
            source: done.from,
            destination: addressed.then_some(done.to),
            time: None,
            data: done.data,
        })
    }

    /// Drops the transfers that have been quiet too long; the number dropped.
    pub(crate) fn expire(&mut self, now: Duration) -> usize {
        let before = self.open.len();
        self.open
            .retain(|transfer| now.saturating_sub(transfer.last) <= TIMEOUT);
        let dropped = before - self.open.len();
        self.counters.expired += dropped as u64;
        dropped
    }

    pub(crate) fn open(&self) -> usize {
        self.open.len()
    }

    pub(crate) fn counters(&self) -> Counters {
        self.counters
    }

    fn find(&self, from: u8, to: u8) -> Option<usize> {
        self.open
            .iter()
            .position(|transfer| transfer.from == from && transfer.to == to)
    }

    fn remove(&mut self, from: u8, to: u8) -> bool {
        self.find(from, to)
            .map(|index| self.open.remove(index))
            .is_some()
    }

    /// Drops the transfer from `from` to `to` if it is of this group.
    fn end(&mut self, from: u8, to: u8, pgn: u32) {
        self.open
            .retain(|transfer| (transfer.from, transfer.to, transfer.pgn) != (from, to, pgn));
    }

    fn invalid(&mut self) -> Reassembled {
        self.counters.invalid += 1;
        Reassembled::Rejected(Reject::Invalid)
    }

    fn evict_quietest(&mut self) {
        let quietest = self
            .open
            .iter()
            .enumerate()
            .min_by_key(|(_, transfer)| transfer.last)
            .map(|(index, _)| index);
        if let Some(index) = quietest {
            self.open.remove(index);
            self.counters.evicted += 1;
        }
    }
}

/// Whether a transfer can carry this group: a PGN, not one of the protocol's own.
fn joinable(pgn: u32) -> bool {
    let addressed = (pgn >> 8 & 0xFF) < 240;
    pgn <= 0x3FFFF && !(addressed && pgn & 0xFF != 0) && pgn != CONNECTION && pgn != DATA
}

#[cfg(test)]
mod tests;
