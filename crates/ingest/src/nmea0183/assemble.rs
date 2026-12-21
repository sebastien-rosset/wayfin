//! Assembly of messages that span several sentences (GSV, AIS, TXT, RTE).
//!
//! Spec: `specs/0014-nmea0183-tag-blocks-and-fragments.md`. Pure: time is an argument, nothing is
//! read or written, nothing panics. Use one [`Assembler`] per input (SPEC-0014, Decision 1).

use std::time::Duration;

/// Most fragments one message may have (SPEC-0014, Decision 6).
pub const MAX_FRAGMENTS: u8 = 9;

/// What identifies the fragments of one message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupKey {
    /// Two-letter talker, `"GP"`.
    pub talker: String,
    /// Three-letter sentence type, `"GSV"`.
    pub sentence_type: String,
    /// The sequence id that ties fragments together, when the sentence has one (AIS, TXT).
    pub sequence: Option<u8>,
}

/// The bounds of an [`Assembler`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Most groups pending at once; 0 is treated as 1.
    pub max_groups: usize,
    /// How long a group may wait for its next fragment.
    pub timeout: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_groups: 16,
            timeout: Duration::from_secs(3),
        }
    }
}

/// Why a fragment was not accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    /// A total of 0 or above [`MAX_FRAGMENTS`], or a number of 0 or above the total.
    InvalidFragment,
    /// A fragment after the first, with no group waiting.
    Orphan,
    /// Not the fragment the group expects next (a repeat or a skip).
    OutOfOrder,
    /// A total that differs from the group's.
    TotalChanged,
}

/// What a [`Assembler::push`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome<T> {
    /// The message is complete: its parts, in order.
    Complete(Vec<T>),
    /// The fragment was kept; more are expected.
    Pending,
    /// The fragment was not accepted.
    Rejected(Reject),
}

/// How many groups ended each way, and how many fragments were rejected. Cumulative.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counters {
    /// Groups of more than one fragment that were completed.
    pub completed: u64,
    /// Groups discarded because their next fragment did not arrive in time.
    pub expired: u64,
    /// Groups discarded because a new first fragment with the same key arrived.
    pub replaced: u64,
    /// Groups discarded to stay within `max_groups`.
    pub evicted: u64,
    /// Groups discarded because a fragment was out of order or changed the total.
    pub broken: u64,
    /// Fragments that were rejected.
    pub rejected: u64,
}

/// Collects fragments into messages, within the bounds of its [`Limits`].
#[derive(Debug)]
pub struct Assembler<T> {
    limits: Limits,
    counters: Counters,
    _parts: std::marker::PhantomData<T>,
}

impl<T> Assembler<T> {
    /// An assembler with the given bounds.
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            counters: Counters::default(),
            _parts: std::marker::PhantomData,
        }
    }

    /// Offers fragment `number` of `total`. `now` is a time since any fixed start, never going
    /// backwards for a well-behaved caller; if it does, no time is taken to have passed.
    pub fn push(
        &mut self,
        now: Duration,
        key: GroupKey,
        total: u8,
        number: u8,
        part: T,
    ) -> Outcome<T> {
        let _ = (now, key, total, number, part, self.limits);
        Outcome::Pending
    }

    /// Discards the groups that have waited too long at `now`; returns how many.
    pub fn expire(&mut self, now: Duration) -> usize {
        let _ = now;
        0
    }

    /// The number of groups waiting for their next fragment.
    pub fn pending(&self) -> usize {
        0
    }

    /// The cumulative counters.
    pub fn counters(&self) -> Counters {
        self.counters
    }
}

#[cfg(test)]
mod tests;
