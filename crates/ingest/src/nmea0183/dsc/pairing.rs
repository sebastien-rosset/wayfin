//! A DSC call and the DSE expansion that follows it.
//!
//! Spec: `specs/0078-dsc-pairing-and-names.md`. Pure: time is an argument, nothing is read or written,
//! nothing panics. Use one [`DscAssembler`] per input. Nothing here reaches an alarm or the autopilot.

use std::time::Duration;

use super::{Dsc, Dse};
use crate::nmea0183::assemble::Limits;
use crate::nmea0183::parse::Talker;

/// What happened to a call.
#[derive(Debug, Clone, PartialEq)]
pub enum CallEvent {
    /// A call arrived. It is reported at once, whether or not more is to come.
    Received {
        /// The call.
        call: Dsc,
        /// Whether the call says an expansion follows.
        expansion_expected: bool,
    },
    /// The whole expansion of a call arrived.
    Expanded {
        /// The call.
        call: Dsc,
        /// The DSE sentences of the set, in order.
        expansions: Vec<Dse>,
    },
    /// The expansion of a call did not come.
    ExpansionMissing {
        /// The call.
        call: Dsc,
    },
    /// A DSE that belongs to no waiting call.
    Unmatched(Dse),
}

/// A call whose expansion has not all arrived.
#[derive(Debug)]
struct Waiting {
    call: Dsc,
    expansions: Vec<Dse>,
    /// When the call or its last accepted DSE arrived.
    last: Duration,
}

/// Pairs each DSC that expects an expansion with its DSE.
#[derive(Debug, Default)]
pub struct DscAssembler {
    limits: Limits,
    /// Oldest first.
    waiting: Vec<Waiting>,
}

impl DscAssembler {
    /// An assembler with the given bounds.
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            waiting: Vec::new(),
        }
    }

    /// Calls waiting for their expansion.
    pub fn pending(&self) -> usize {
        self.waiting.len()
    }

    /// Offers a call.
    pub fn push_call(&mut self, now: Duration, call: Dsc) -> Vec<CallEvent> {
        let mut events = self.expire(now);
        let same = self.position_of(call.talker, call.address.as_deref());
        // A repeat of a waiting call keeps what has arrived of its expansion.
        let mut expansions = Vec::new();
        let mut last = now;
        if let Some(index) = same {
            let old = self.waiting.remove(index);
            if old.call == call {
                expansions = old.expansions;
                last = now.max(old.last);
            } else {
                events.push(CallEvent::ExpansionMissing { call: old.call });
            }
        }
        let received = CallEvent::Received {
            call: call.clone(),
            expansion_expected: call.expansion,
        };
        if !call.expansion {
            events.push(received);
            return events;
        }
        if call.address.is_none() {
            events.push(received);
            events.push(CallEvent::ExpansionMissing { call });
            return events;
        }
        while !self.waiting.is_empty() && self.waiting.len() >= self.limits.max_groups.max(1) {
            // The one that has waited longest: a repeat or a DSE moves a call to the back.
            let oldest = self.waiting.remove(0);
            events.push(CallEvent::ExpansionMissing { call: oldest.call });
        }
        self.waiting.push(Waiting {
            call,
            expansions,
            last,
        });
        events.push(received);
        events
    }

    /// Offers one sentence of an expansion.
    pub fn push_expansion(&mut self, now: Duration, expansion: Dse) -> Vec<CallEvent> {
        let mut events = self.expire(now);
        let next = self
            .position_of(expansion.talker, expansion.address.as_deref())
            .filter(|&index| {
                self.waiting.get(index).is_some_and(|waiting| {
                    usize::from(expansion.number) == waiting.expansions.len() + 1
                        && waiting
                            .expansions
                            .first()
                            .is_none_or(|first| first.total == expansion.total)
                })
            });
        let Some(index) = next else {
            events.push(CallEvent::Unmatched(expansion));
            return events;
        };
        let mut waiting = self.waiting.remove(index);
        let done = expansion.number >= expansion.total;
        waiting.expansions.push(expansion);
        if done {
            events.push(CallEvent::Expanded {
                call: waiting.call,
                expansions: waiting.expansions,
            });
        } else {
            waiting.last = now.max(waiting.last);
            self.waiting.push(waiting);
        }
        events
    }

    /// Reports the calls whose expansion has not come in time.
    pub fn expire(&mut self, now: Duration) -> Vec<CallEvent> {
        let timeout = self.limits.timeout;
        let (kept, late): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|waiting| now.saturating_sub(waiting.last) <= timeout);
        self.waiting = kept;
        late.into_iter()
            .map(|waiting| CallEvent::ExpansionMissing { call: waiting.call })
            .collect()
    }

    /// The waiting call of a talker and an address; a missing address matches nothing.
    fn position_of(&self, talker: Talker, address: Option<&str>) -> Option<usize> {
        let address = address?;
        self.waiting.iter().position(|waiting| {
            waiting.call.talker == talker && waiting.call.address.as_deref() == Some(address)
        })
    }
}

#[cfg(test)]
mod tests;
