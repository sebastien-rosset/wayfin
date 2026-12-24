//! The senders of one connection (SPEC-0115): each is read on its own, so that two devices with one
//! talker or one bus address stay two sources. Pure: no I/O, no clock, never panics.

use std::net::IpAddr;
use std::time::Duration;

use crate::mapping::{Origin, sender_prefixes};

/// How many senders of one connection are remembered.
pub const MAX_SENDERS: usize = 8;

/// A sender that has been silent this long gives up the plain name and, when the places are all
/// taken, its place. It is the longest timeout of a mapped value (SPEC-0031), so what it said is
/// stale by then.
pub const SENDER_SILENCE: Duration = Duration::from_secs(60);

#[derive(Debug)]
struct Sender<R> {
    address: Option<IpAddr>,
    origin: Origin,
    plain: bool,
    last: Duration,
    reader: R,
}

impl<R> Sender<R> {
    fn silent(&self, at: Duration) -> bool {
        at.saturating_sub(self.last) >= SENDER_SILENCE
    }
}

/// Whose line it is.
#[derive(Debug)]
pub struct Turn<'a, R> {
    /// What reads this sender's lines.
    pub reader: &'a mut R,
    /// How the names of the sources of a sender that lost its place start: their values are to be
    /// taken out.
    pub withdraw: Vec<String>,
    /// The reader of a sender that gave up its place, for what it counted.
    pub retired: Option<R>,
}

/// The readers of one connection, one for each sender.
#[derive(Debug)]
pub struct Senders<R> {
    origin: Origin,
    senders: Vec<Sender<R>>,
    dropped: u64,
}

impl<R> Senders<R> {
    /// No sender yet, on the connection of `origin`.
    pub fn new(origin: Origin) -> Self {
        Self {
            origin,
            senders: Vec::new(),
            dropped: 0,
        }
    }

    /// The reader for a line of `address` that arrived at `at`; `make` builds the one of a sender
    /// that is new, from the origin its sources are named after. `None` when there is no room, and
    /// the line is counted as dropped.
    pub fn turn(
        &mut self,
        at: Duration,
        address: Option<IpAddr>,
        make: impl FnOnce(Origin) -> R,
    ) -> Option<Turn<'_, R>> {
        let address = address.map(|address| address.to_canonical());
        let mut withdraw = Vec::new();
        let mut retired = None;
        let index = match self.senders.iter().position(|s| s.address == address) {
            Some(index) => index,
            None => {
                let holder = self.senders.iter().position(|s| s.plain);
                // A silent holder of the plain name hands it on.
                let plain = match holder {
                    Some(holder) if self.senders.get(holder)?.silent(at) => {
                        retired = Some(self.senders.remove(holder).reader);
                        true
                    }
                    Some(_) => false,
                    None => true,
                };
                if self.senders.len() >= MAX_SENDERS {
                    let longest = (0..self.senders.len())
                        .min_by_key(|&index| self.senders.get(index).map(|s| s.last))?;
                    if !self.senders.get(longest)?.silent(at) {
                        self.dropped = self.dropped.saturating_add(1);
                        return None;
                    }
                    let gone = self.senders.remove(longest);
                    withdraw = sender_prefixes(&gone.origin);
                    retired = Some(gone.reader);
                }
                let origin = match address {
                    Some(address) if !plain => self.origin.from_sender(address),
                    _ => self.origin.clone(),
                };
                self.senders.push(Sender {
                    address,
                    reader: make(origin.clone()),
                    origin,
                    plain,
                    last: at,
                });
                self.senders.len() - 1
            }
        };
        let sender = self.senders.get_mut(index)?;
        sender.last = at;
        Some(Turn {
            reader: &mut sender.reader,
            withdraw,
            retired,
        })
    }

    /// Every reader there is.
    pub fn readers_mut(&mut self) -> impl Iterator<Item = &mut R> {
        self.senders.iter_mut().map(|sender| &mut sender.reader)
    }

    /// How many senders are remembered.
    pub fn len(&self) -> usize {
        self.senders.len()
    }

    /// Whether no sender is remembered.
    pub fn is_empty(&self) -> bool {
        self.senders.is_empty()
    }

    /// Lines dropped because there was no room for their sender.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }
}

#[cfg(test)]
mod tests;
