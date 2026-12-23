//! Assembly of messages that span several sentences (GSV, AIS, TXT, RTE).
//!
//! Spec: `specs/0014-nmea0183-tag-blocks-and-fragments.md`. Pure: time is an argument, nothing is
//! read or written, nothing panics. Use one [`Assembler`] per input (SPEC-0014, Decision 1).

use std::time::Duration;

/// Most fragments one message may have (SPEC-0014, Decision 6), except a TXT message.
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
    /// A total of 0 or above the limit ([`MAX_FRAGMENTS`], or what the assembler was given), or a number of 0 or above the total.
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

/// A message that is waiting for its next fragment.
#[derive(Debug)]
struct Group<T> {
    key: GroupKey,
    total: u8,
    parts: Vec<T>,
    /// When the last fragment arrived; never goes back, whatever the caller's clock does.
    last: Duration,
}

/// Collects fragments into messages, within the bounds of its [`Limits`].
#[derive(Debug)]
pub struct Assembler<T> {
    limits: Limits,
    counters: Counters,
    /// Most fragments one message may have.
    max_fragments: u8,
    /// The waiting groups, in the order they were started.
    groups: Vec<Group<T>>,
}

/// Adds one to a counter, stopping at the top instead of wrapping.
fn bump(counter: &mut u64) {
    *counter = counter.saturating_add(1);
}

impl<T> Assembler<T> {
    /// An assembler with the given bounds.
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            counters: Counters::default(),
            max_fragments: MAX_FRAGMENTS,
            groups: Vec::new(),
        }
    }

    /// The same assembler for messages of up to `max_fragments` fragments.
    #[must_use]
    pub fn with_max_fragments(mut self, max_fragments: u8) -> Self {
        self.max_fragments = max_fragments;
        self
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
        self.expire(now);
        if total == 0 || total > self.max_fragments || number == 0 || number > total {
            return self.reject(Reject::InvalidFragment);
        }
        if total == 1 {
            return Outcome::Complete(vec![part]);
        }
        let position = self.groups.iter().position(|group| group.key == key);

        if number == 1 {
            match position {
                Some(index) => {
                    self.groups.remove(index);
                    bump(&mut self.counters.replaced);
                }
                None => {
                    if self.groups.len() >= self.limits.max_groups.max(1) {
                        self.evict_oldest();
                    }
                }
            }
            self.groups.push(Group {
                key,
                total,
                parts: vec![part],
                last: now,
            });
            return Outcome::Pending;
        }

        let Some(index) = position else {
            return self.reject(Reject::Orphan);
        };
        let Some(group) = self.groups.get_mut(index) else {
            return self.reject(Reject::Orphan);
        };
        let broken = if group.total != total {
            Some(Reject::TotalChanged)
        } else if usize::from(number) != group.parts.len() + 1 {
            Some(Reject::OutOfOrder)
        } else {
            None
        };
        if let Some(reason) = broken {
            self.groups.remove(index);
            bump(&mut self.counters.broken);
            return self.reject(reason);
        }
        group.parts.push(part);
        group.last = group.last.max(now);
        if number < total {
            return Outcome::Pending;
        }
        bump(&mut self.counters.completed);
        Outcome::Complete(self.groups.remove(index).parts)
    }

    /// Discards the groups that have waited too long at `now`; returns how many.
    pub fn expire(&mut self, now: Duration) -> usize {
        let timeout = self.limits.timeout;
        let before = self.groups.len();
        self.groups
            .retain(|group| now.saturating_sub(group.last) <= timeout);
        let expired = before - self.groups.len();
        for _ in 0..expired {
            bump(&mut self.counters.expired);
        }
        expired
    }

    /// The talkers of the waiting groups of one sentence type.
    pub(crate) fn talkers<'a>(&'a self, sentence_type: &'a str) -> impl Iterator<Item = &'a str> {
        self.groups
            .iter()
            .filter(move |group| group.key.sentence_type == sentence_type)
            .map(|group| group.key.talker.as_str())
    }

    /// Counts and reports a fragment that its caller could not offer.
    pub(crate) fn refuse(&mut self, now: Duration, reason: Reject) -> Outcome<T> {
        self.expire(now);
        self.reject(reason)
    }

    /// The number of groups waiting for their next fragment.
    pub fn pending(&self) -> usize {
        self.groups.len()
    }

    /// The cumulative counters.
    pub fn counters(&self) -> Counters {
        self.counters
    }

    /// Counts a rejected fragment and says why.
    fn reject(&mut self, reason: Reject) -> Outcome<T> {
        bump(&mut self.counters.rejected);
        Outcome::Rejected(reason)
    }

    /// Drops the group whose last fragment is oldest; the one started first if several are.
    fn evict_oldest(&mut self) {
        let mut oldest: Option<(usize, Duration)> = None;
        for (index, group) in self.groups.iter().enumerate() {
            if oldest.is_none_or(|(_, last)| group.last < last) {
                oldest = Some((index, group.last));
            }
        }
        if let Some((index, _)) = oldest {
            self.groups.remove(index);
            bump(&mut self.counters.evicted);
        }
    }
}

#[cfg(test)]
mod tests;
