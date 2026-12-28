//! Fast-packet reassembly (SPEC-0024 criteria 5 to 12).

use std::time::Duration;

use super::transport::{self, TransportAssembler};
use super::{CanId, Frame, MAX_FRAME_LEN, MAX_PAYLOAD_LEN, Message};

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

/// A message being assembled.
#[derive(Debug)]
struct Open {
    key: Key,
    sequence: u8,
    total: usize,
    next_counter: u8,
    data: Vec<u8>,
    since: Duration,
}

/// Which messages are apart: the sender, the group and who it is for.
type Key = (u8, u32, Option<u8>);

/// Joins the frames of fast-packet messages, and of transport protocol transfers (SPEC-0192), into
/// whole messages; one per input.
#[derive(Debug)]
pub struct FastPacketAssembler {
    limits: Limits,
    is_fast: fn(u32) -> bool,
    open: Vec<Open>,
    counters: Counters,
    transport: TransportAssembler,
}

impl FastPacketAssembler {
    /// An assembler; `is_fast` says whether a PGN is sent as a fast packet (Decision 3).
    pub fn new(limits: Limits, is_fast: fn(u32) -> bool) -> Self {
        Self {
            limits,
            is_fast,
            open: Vec::new(),
            counters: Counters::default(),
            transport: TransportAssembler::new(limits.max_messages),
        }
    }

    /// Takes one frame, received at `now`.
    pub fn push(&mut self, now: Duration, frame: Frame) -> Reassembled {
        self.expire(now);
        let id = frame.id();
        let pgn = id.pgn();
        if pgn == transport::CONNECTION || pgn == transport::DATA {
            return self.transport.push(now, frame);
        }
        let whole = |data: Vec<u8>| Message {
            pgn,
            priority: id.priority(),
            source: id.source(),
            destination: id.destination(),
            time: None,
            data,
        };
        if !(self.is_fast)(pgn) {
            return Reassembled::Message(whole(frame.data().to_vec()));
        }
        let key: Key = (id.source(), pgn, id.destination());
        let data = frame.data();
        let [head, rest @ ..] = data else {
            return self.invalid(key);
        };
        if rest.is_empty() {
            return self.invalid(key);
        }
        let (sequence, counter) = (head >> 5, head & 0x1F);
        if counter == 0 {
            let total = usize::from(rest[0]);
            if total == 0 || total > MAX_PAYLOAD_LEN {
                return self.invalid(key);
            }
            let payload = &rest[1..];
            let last = payload.len() >= total;
            if !last && data.len() != MAX_FRAME_LEN {
                return self.invalid(key);
            }
            if self.remove(key).is_some() {
                self.counters.restarted += 1;
            }
            if last {
                return Reassembled::Message(whole(payload[..total].to_vec()));
            }
            // The count never exceeds the limit, so one eviction makes room.
            if self.open.len() >= self.limits.max_messages.max(1) {
                self.evict_oldest();
            }
            self.open.push(Open {
                key,
                sequence,
                total,
                next_counter: 1,
                data: payload.to_vec(),
                since: now,
            });
            return Reassembled::Pending;
        }
        let Some(index) = self.open.iter().position(|open| open.key == key) else {
            self.counters.orphans += 1;
            return Reassembled::Rejected(Reject::Orphan);
        };
        let open = &mut self.open[index];
        if sequence != open.sequence || counter != open.next_counter {
            self.open.remove(index);
            self.counters.out_of_order += 1;
            return Reassembled::Rejected(Reject::OutOfOrder);
        }
        let remaining = open.total - open.data.len();
        let last = rest.len() >= remaining;
        if !last && data.len() != MAX_FRAME_LEN {
            self.open.remove(index);
            self.counters.invalid += 1;
            return Reassembled::Rejected(Reject::Invalid);
        }
        open.data
            .extend_from_slice(&rest[..rest.len().min(remaining)]);
        open.next_counter += 1;
        if last {
            let done = self.open.remove(index);
            return Reassembled::Message(whole(done.data));
        }
        Reassembled::Pending
    }

    /// Drops the messages open for longer than the timeout; the number dropped.
    pub fn expire(&mut self, now: Duration) -> usize {
        let before = self.open.len();
        let timeout = self.limits.timeout;
        self.open
            .retain(|open| now.saturating_sub(open.since) <= timeout);
        let dropped = before - self.open.len();
        self.counters.expired += dropped as u64;
        dropped + self.transport.expire(now)
    }

    /// How many transport protocol transfers are open.
    pub fn transport_open(&self) -> usize {
        self.transport.open()
    }

    /// How many fast-packet messages are open.
    pub fn open(&self) -> usize {
        self.open.len()
    }

    /// The counters.
    pub fn counters(&self) -> Counters {
        let transport = self.transport.counters();
        Counters {
            restarted: self.counters.restarted + transport.restarted,
            out_of_order: self.counters.out_of_order + transport.out_of_order,
            orphans: self.counters.orphans + transport.orphans,
            invalid: self.counters.invalid + transport.invalid,
            expired: self.counters.expired + transport.expired,
            evicted: self.counters.evicted + transport.evicted,
        }
    }

    fn remove(&mut self, key: Key) -> Option<Open> {
        let index = self.open.iter().position(|open| open.key == key)?;
        Some(self.open.remove(index))
    }

    fn invalid(&mut self, key: Key) -> Reassembled {
        self.remove(key);
        self.counters.invalid += 1;
        Reassembled::Rejected(Reject::Invalid)
    }

    fn evict_oldest(&mut self) {
        let oldest = self
            .open
            .iter()
            .enumerate()
            .min_by_key(|(_, open)| open.since)
            .map(|(index, _)| index);
        if let Some(index) = oldest {
            self.open.remove(index);
            self.counters.evicted += 1;
        }
    }
}

/// The frames that carry this message, as [`FastPacketAssembler`] reads them back: what a gateway that
/// gives whole messages did not pass on. `sequence` tells one message of a group from the next. `None`
/// when no frames can carry it: too long, or a priority, group or destination that no identifier has.
pub fn split(message: &Message, is_fast: fn(u32) -> bool, sequence: u8) -> Option<Vec<Frame>> {
    let id = CanId::from_parts(
        message.priority,
        message.pgn,
        message.source,
        message.destination,
    )?;
    let data = &message.data;
    if !is_fast(message.pgn) {
        return Some(vec![Frame::new(id, data)?]);
    }
    if data.is_empty() || data.len() > MAX_PAYLOAD_LEN {
        return None;
    }
    let (first, rest) = data.split_at(data.len().min(6));
    let mut payloads = vec![[&[data.len() as u8][..], first].concat()];
    payloads.extend(rest.chunks(7).map(<[u8]>::to_vec));
    (0u8..)
        .zip(payloads)
        .map(|(counter, payload)| {
            let mut bytes = vec![(sequence & 7) << 5 | counter];
            bytes.extend(payload);
            // Unused bytes of a frame are all ones.
            bytes.resize(MAX_FRAME_LEN, 0xFF);
            Frame::new(id, &bytes)
        })
        .collect()
}

#[cfg(test)]
mod tests;
