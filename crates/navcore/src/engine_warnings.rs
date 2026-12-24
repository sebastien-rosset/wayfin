//! Engine and transmission warnings (SPEC-0112): from the status words that a device sends, and the
//! time, to what is to be raised or ended. Pure.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use engine_api::Monotonic;

use crate::alerts::Alerts;

/// How long a device goes without a status before its warnings are unknown.
pub const SILENT_AFTER: Duration = Duration::from_secs(30);

/// Most devices, parts and instances followed at once; the one heard longest ago makes room.
pub const MAX_FOLLOWED: usize = 64;

/// What a status is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// An engine (PGN 127489): two words.
    Engine,
    /// Its transmission (PGN 127493): one word, the first.
    Transmission,
}

/// The status that one message gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusReport {
    /// What it is about.
    pub part: Part,
    /// Which one.
    pub instance: u8,
    /// The status words; `None` for one that the message does not give.
    pub words: [Option<u16>; 2],
}

/// What is remembered of the devices that send a status.
#[derive(Debug, Default)]
pub struct EngineWarnings {
    heard: BTreeMap<(Arc<str>, Part, u8), Monotonic>,
}

impl EngineWarnings {
    /// Takes what `device` says at `at`.
    pub fn report(
        &mut self,
        _device: &str,
        _report: StatusReport,
        _alerts: &mut Alerts,
        at: Monotonic,
    ) {
        let _ = (&self.heard, at);
    }

    /// Does what is due at `now`.
    pub fn tick(&mut self, _alerts: &mut Alerts, _now: Monotonic) {}
}

#[cfg(test)]
mod tests;
