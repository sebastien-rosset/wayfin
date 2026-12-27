//! Writing a relayed record to another network (SPEC-0164): an AIS report of another station, or a
//! DSC call that was received. The engine writes a message of its own from what it decoded and fills
//! in nothing: what the other protocol cannot carry is left out, and a report or call that would be
//! misread without it is not written.

mod ais;
mod dsc;

use std::time::Duration;

use engine_api::{Call, TargetReport};

use super::{Held, Notice, Outgoing, OutputGuard, OutputKind, Protocol, RelayKind, StopReason};

/// A record to pass on.
#[derive(Debug, Clone, Copy)]
pub enum RelayRecord<'a> {
    /// A report of another station.
    Station {
        /// Its MMSI.
        mmsi: u32,
        /// What it said.
        report: &'a TargetReport,
    },
    /// A call a radio received.
    Call {
        /// The call.
        call: &'a Call,
        /// Whether its expansion arrived, with the finer position.
        expanded: bool,
    },
}

impl RelayRecord<'_> {
    /// Which kind it is.
    pub fn kind(&self) -> RelayKind {
        match self {
            RelayRecord::Station { .. } => RelayKind::Ais,
            RelayRecord::Call { .. } => RelayKind::Dsc,
        }
    }
}

/// What the guard wrote of a record.
#[derive(Debug)]
pub struct Written {
    /// What to send, in order; empty when nothing is to be sent.
    pub outgoing: Vec<Outgoing>,
    /// Why nothing is sent, when the output is off or the report is too old.
    pub held: Option<Held>,
    /// What the engine must tell the user.
    pub notice: Option<Notice>,
}

impl OutputGuard {
    /// Writes a relayed record that arrived `age` ago, if its kind is switched on. The caller sends
    /// each report once; `sequence` numbers the sentences of a message in several parts.
    pub fn submit_record(
        &mut self,
        now: Duration,
        protocol: Protocol,
        age: Duration,
        record: RelayRecord<'_>,
        sequence: u8,
    ) -> Written {
        let kind = OutputKind::Relay(record.kind());
        let talker = self.policy.talker;
        let max_age = self.policy.max_age;
        let channel = &mut self.channels[kind.index()];
        let none = |held, notice| Written {
            outgoing: Vec::new(),
            held: Some(held),
            notice,
        };
        if !channel.enabled {
            return none(Held::Disabled, None);
        }
        if age > max_age {
            return none(Held::Stale, channel.stop(kind, StopReason::Stale));
        }
        let outgoing = match record {
            RelayRecord::Station { mmsi, report } => ais::write(protocol, mmsi, report, sequence),
            RelayRecord::Call { call, expanded } => dsc::write(protocol, talker, call, expanded),
        };
        // A record the protocol cannot carry is no failure of the output.
        if outgoing.is_empty() {
            return none(Held::Unwritable, None);
        }
        let decision = channel.sent(now, kind, super::Decision::Hold(Held::TooSoon));
        Written {
            outgoing,
            held: None,
            notice: decision.notice,
        }
    }
}

#[cfg(test)]
mod tests;
