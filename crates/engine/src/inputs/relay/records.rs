//! Passing AIS reports and received DSC calls to another network (SPEC-0164): which go where, each
//! once, and what comes back is left out.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use engine_api::{Call, CallNews, Monotonic, Record, SourceId, TargetReport};
use ingest::output::{OutputKind, Protocol, RelayKind, RelayRecord};
use transport::ConnectionId;

use super::{Channel, ECHO, note};
use crate::inputs::course_output::Ready;

/// How long the same report, as two receivers hear it, counts as one.
const SAME: Duration = Duration::from_secs(5);
/// The most reports and calls waiting for the next tick, so that a flood cannot fill the memory.
const WAITING: usize = 500;

/// Something to pass on, or that was.
#[derive(Debug, Clone, PartialEq)]
enum What {
    Station(u32, Box<TargetReport>),
    Call(Call, bool),
}

impl What {
    fn kind(&self) -> RelayKind {
        match self {
            What::Station(..) => RelayKind::Ais,
            What::Call(..) => RelayKind::Dsc,
        }
    }

    /// Whose it is.
    fn sender(&self) -> Option<u32> {
        match self {
            What::Station(mmsi, _) => Some(*mmsi),
            What::Call(call, _) => call.caller,
        }
    }

    fn record(&self) -> RelayRecord<'_> {
        match self {
            What::Station(mmsi, report) => RelayRecord::Station {
                mmsi: *mmsi,
                report,
            },
            What::Call(call, expanded) => RelayRecord::Call {
                call,
                expanded: *expanded,
            },
        }
    }
}

fn what(record: &Record) -> Option<What> {
    match record {
        Record::Station { mmsi, report } => Some(What::Station(*mmsi, report.clone())),
        Record::Call(news) => match news.as_ref() {
            CallNews::Received(call) => Some(What::Call(call.clone(), false)),
            CallNews::Expanded(call) => Some(What::Call(call.clone(), true)),
            // The radio reports nothing new.
            CallNews::Missing(_) => None,
        },
        _ => None,
    }
}

#[derive(Debug)]
struct Waiting {
    from: usize,
    at: Monotonic,
    from_2000: bool,
    what: What,
}

/// The records of the relay.
#[derive(Debug, Default)]
pub(super) struct Records {
    waiting: Vec<Waiting>,
    /// What was written where, and when: for what comes back and for a second receiver.
    written: BTreeMap<(ConnectionId, u32), Vec<(Monotonic, What)>>,
    /// The connections that have given a call: radios, which are never sent one.
    radios: BTreeSet<usize>,
    sequence: u8,
}

impl Records {
    pub(super) fn clear(&mut self) {
        self.waiting.clear();
        self.written.clear();
    }

    pub(super) fn removed(&mut self, connection: ConnectionId) {
        let index = usize::from(connection);
        self.waiting.retain(|waiting| waiting.from != index);
        self.written.retain(|&(to, _), _| to != connection);
        self.radios.remove(&index);
    }

    /// Returns whether the record is to be kept.
    pub(super) fn hear(
        &mut self,
        channels: &[Channel],
        from: usize,
        at: Monotonic,
        source: &SourceId,
        record: &Record,
    ) -> bool {
        if matches!(record, Record::Call(_)) {
            self.radios.insert(from);
        }
        let Some(what) = what(record) else {
            return true;
        };
        let echo = what.sender().is_some_and(|sender| {
            channels
                .iter()
                .filter(|channel| channel.target.hearers.contains(&from))
                .filter_map(|channel| self.written.get(&(channel.target.connection, sender)))
                .flatten()
                .any(|(when, sent)| sent.kind() == what.kind() && at.since(*when) <= ECHO)
        });
        if echo {
            return false;
        }
        let kind = what.kind();
        let wanted = channels.iter().any(|c| c.target.kinds.contains(&kind));
        if wanted && self.waiting.len() < WAITING {
            self.waiting.push(Waiting {
                from,
                at,
                from_2000: source.as_str().starts_with("nmea2000:"),
                what,
            });
        }
        true
    }

    pub(super) fn pass(
        &mut self,
        channels: &mut [Channel],
        ready: &mut Vec<Ready>,
        own: impl Fn(u32) -> bool,
        replaying: bool,
        now: Monotonic,
    ) {
        self.written.retain(|_, sent| {
            sent.retain(|(when, _)| now.since(*when) <= SAME);
            !sent.is_empty()
        });
        let waiting = std::mem::take(&mut self.waiting);
        if replaying {
            return;
        }
        let at = Duration::from_nanos(now.as_nanos());
        for new in waiting {
            // Reports of the own vessel are not relayed (ADR-0013 rule 7).
            if matches!(new.what, What::Station(mmsi, _) if own(mmsi)) {
                continue;
            }
            let kind = new.what.kind();
            let age = now.since(new.at);
            for channel in channels.iter_mut() {
                let target = &channel.target;
                let connection = target.connection;
                if !target.kinds.contains(&kind)
                    || target.hearers.contains(&new.from)
                    || (new.from_2000 && target.protocol == Protocol::Nmea2000)
                    || (kind == RelayKind::Dsc && self.radios.contains(&usize::from(connection)))
                {
                    continue;
                }
                let protocol = target.protocol;
                let key = (connection, new.what.sender().unwrap_or(0));
                let sent = self.written.entry(key).or_default();
                if sent.iter().any(|(_, what)| *what == new.what) {
                    continue;
                }
                let Some(guard) = &mut channel.guard else {
                    continue;
                };
                self.sequence = (self.sequence + 1) % 10;
                let written =
                    guard.submit_record(at, protocol, age, new.what.record(), self.sequence);
                if let Some(notice) = written.notice {
                    note(&mut channel.stopped, notice);
                }
                if written.outgoing.is_empty() {
                    continue;
                }
                sent.push((now, new.what.clone()));
                if !channel.sent.contains(&OutputKind::Relay(kind)) {
                    channel.sent.push(OutputKind::Relay(kind));
                }
                ready.extend(written.outgoing.into_iter().map(|outgoing| Ready {
                    connection,
                    outgoing,
                }));
            }
        }
    }
}
