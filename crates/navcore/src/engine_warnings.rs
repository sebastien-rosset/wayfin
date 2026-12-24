//! Engine and transmission warnings (SPEC-0112): from the status words that a device sends, and the
//! time, to what is to be raised or ended. Pure.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use engine_api::{Details, Identity, Monotonic, Origin, Priority, Subject};

use crate::alerts::{Alerts, Raise};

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

/// What a device's bit means: its kind and how urgent it is; `None` for one that raises nothing.
type Meaning = Option<(&'static str, Priority)>;

const fn alarm(kind: &'static str) -> Meaning {
    Some((kind, Priority::Alarm))
}

const fn warning(kind: &'static str) -> Meaning {
    Some((kind, Priority::Warning))
}

/// The bits of the two words of 127489, in order.
const ENGINE: [&[Meaning]; 2] = [
    &[
        alarm("engine.check-engine"),
        alarm("engine.over-temperature"),
        alarm("engine.low-oil-pressure"),
        alarm("engine.low-oil-level"),
        alarm("engine.low-fuel-pressure"),
        warning("engine.low-system-voltage"),
        alarm("engine.low-coolant-level"),
        alarm("engine.water-flow"),
        warning("engine.water-in-fuel"),
        alarm("engine.charge-indicator"),
        None, // preheat indicator
        warning("engine.high-boost-pressure"),
        warning("engine.rev-limit-exceeded"),
        warning("engine.egr-system"),
        warning("engine.throttle-position-sensor"),
        alarm("engine.emergency-stop"),
    ],
    &[
        warning("engine.warning-level-1"),
        warning("engine.warning-level-2"),
        warning("engine.power-reduction"),
        None, // maintenance needed
        warning("engine.communication-error"),
        None, // sub or secondary throttle
        None, // neutral start protect
        alarm("engine.shutting-down"),
    ],
];

/// The bits of the status of 127493.
const TRANSMISSION: [&[Meaning]; 2] = [
    &[
        warning("transmission.check"),
        alarm("transmission.over-temperature"),
        alarm("transmission.low-oil-pressure"),
        alarm("transmission.low-oil-level"),
        warning("transmission.sail-drive"),
    ],
    &[],
];

/// A word with every bit set is how one that is not given reads.
const NOT_GIVEN: u16 = u16::MAX;

#[derive(Debug)]
struct Heard {
    at: Monotonic,
    /// The alerts that this device's words have raised and not ended.
    live: BTreeSet<Identity>,
}

/// What is remembered of the devices that send a status.
#[derive(Debug, Default)]
pub struct EngineWarnings {
    heard: BTreeMap<(Arc<str>, Part, u8), Heard>,
}

fn unknown(heard: &Heard, alerts: &mut Alerts, now: Monotonic) {
    for identity in &heard.live {
        alerts.unknown(identity, now);
    }
}

impl EngineWarnings {
    /// Takes what `device` says at `at`.
    pub fn report(
        &mut self,
        device: &str,
        report: StatusReport,
        alerts: &mut Alerts,
        at: Monotonic,
    ) {
        let key = (Arc::<str>::from(device), report.part, report.instance);
        if !self.heard.contains_key(&key) && self.heard.len() >= MAX_FOLLOWED {
            let oldest = self
                .heard
                .iter()
                .min_by_key(|(_, heard)| heard.at)
                .map(|(key, _)| key.clone());
            if let Some(dropped) = oldest.and_then(|key| self.heard.remove(&key)) {
                unknown(&dropped, alerts, at);
            }
        }
        let heard = self.heard.entry(key).or_insert(Heard {
            at,
            live: BTreeSet::new(),
        });
        heard.at = at;
        let table = match report.part {
            Part::Engine => ENGINE,
            Part::Transmission => TRANSMISSION,
        };
        let subject = Subject::Instance(format!("engine{}", report.instance).into());
        for ((word, bits), first) in report.words.into_iter().zip(table).zip([0_u32, 16]) {
            let Some(word) = word.filter(|&word| word != NOT_GIVEN) else {
                continue;
            };
            for (meaning, bit) in bits.iter().zip(0_u32..) {
                let Some((kind, priority)) = *meaning else {
                    continue;
                };
                let identity = Identity {
                    kind: kind.into(),
                    subject: subject.clone(),
                    origin: Origin::Device {
                        source: device.into(),
                        id: first + bit,
                    },
                };
                if u32::from(word) & (1 << bit) != 0 {
                    heard.live.insert(identity.clone());
                    let raise = Raise {
                        identity,
                        priority,
                        details: Details::default(),
                    };
                    // What there is no room for is counted by the manager.
                    let _ = alerts.raise(raise, at);
                } else if heard.live.remove(&identity) {
                    alerts.end(&identity, at);
                }
            }
        }
    }

    /// Does what is due at `now`.
    pub fn tick(&mut self, alerts: &mut Alerts, now: Monotonic) {
        for heard in self.heard.values() {
            if now.since(heard.at) >= SILENT_AFTER {
                unknown(heard, alerts, now);
            }
        }
    }
}

#[cfg(test)]
mod tests;
