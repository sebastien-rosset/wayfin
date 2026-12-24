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
    /// When the device last said anything.
    at: Monotonic,
    /// When each word was last given.
    words: [Monotonic; 2],
    /// The alerts that each word has raised and not ended.
    live: [BTreeSet<Identity>; 2],
}

type Sender = (Arc<str>, Part, u8);

/// What is remembered of the devices that send a status.
#[derive(Debug, Default)]
pub struct EngineWarnings {
    heard: BTreeMap<Sender, Heard>,
    /// What devices that lost their name had raised, until one of the same connection speaks for the
    /// same part.
    orphans: BTreeMap<Sender, [BTreeSet<Identity>; 2]>,
}

/// The connection of a device `nmea2000:<connection>:<device>`. A further sender of a connection,
/// `nmea2000:<connection>:<sender>/<device>`, counts as its own (SPEC-0115): another gateway's
/// engine does not speak for this one's.
fn connection(device: &str) -> &str {
    device
        .rsplit_once('/')
        .or_else(|| device.rsplit_once(':'))
        .map_or(device, |(connection, _)| connection)
}

fn unknown(live: &[BTreeSet<Identity>; 2], alerts: &mut Alerts, now: Monotonic) {
    for identity in live.iter().flatten() {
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
            self.make_room(alerts, at);
        }
        let heard = self.heard.entry(key).or_insert_with(|| Heard {
            at,
            words: [at; 2],
            live: Default::default(),
        });
        heard.at = at;
        let table = match report.part {
            Part::Engine => ENGINE,
            Part::Transmission => TRANSMISSION,
        };
        let subject = Subject::Instance(format!("engine{}", report.instance).into());
        let given = report
            .words
            .map(|word| word.filter(|&word| word != NOT_GIVEN));
        let words = heard.words.iter_mut().zip(&mut heard.live);
        for (((word, bits), (when, live)), first) in
            given.into_iter().zip(table).zip(words).zip([0_u32, 16])
        {
            let Some(word) = word else {
                continue;
            };
            *when = at;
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
                    live.insert(identity.clone());
                    let raise = Raise {
                        identity,
                        priority,
                        details: Details::default(),
                    };
                    // What there is no room for is counted by the manager.
                    let _ = alerts.raise(raise, at);
                } else {
                    // Also one that is no longer remembered here.
                    live.remove(&identity);
                    alerts.end(&identity, at);
                }
            }
        }
        // Whoever speaks for this part now has said what is so, word by word.
        let here = connection(device);
        self.orphans.retain(|(old, part, instance), live| {
            if connection(old) != here || (*part, *instance) != (report.part, report.instance) {
                return true;
            }
            for (identities, word) in live.iter_mut().zip(given) {
                if word.is_some() {
                    for identity in std::mem::take(identities) {
                        alerts.end(&identity, at);
                    }
                }
            }
            live.iter().any(|identities| !identities.is_empty())
        });
    }

    /// Takes note that the devices whose names start like `prefixes` are nobody's now: an address
    /// claim renamed them. What they raised is unknown until their successor speaks.
    pub fn withdraw(&mut self, prefixes: &[String], alerts: &mut Alerts, at: Monotonic) {
        let gone: Vec<Sender> = self
            .heard
            .keys()
            .filter(|(device, ..)| {
                prefixes.iter().any(|prefix| {
                    prefix
                        .strip_suffix([':', '.'])
                        .is_some_and(|name| name == &**device)
                })
            })
            .cloned()
            .collect();
        for key in gone {
            if let Some(heard) = self.heard.remove(&key)
                && heard.live.iter().any(|identities| !identities.is_empty())
            {
                unknown(&heard.live, alerts, at);
                if self.orphans.len() < MAX_FOLLOWED {
                    self.orphans.insert(key, heard.live);
                }
            }
        }
    }

    /// Drops the device heard longest ago, one with nothing raised if there is such a one.
    fn make_room(&mut self, alerts: &mut Alerts, at: Monotonic) {
        let oldest = self
            .heard
            .iter()
            .min_by_key(|(_, heard)| {
                let raised = heard.live.iter().any(|identities| !identities.is_empty());
                (raised, heard.at)
            })
            .map(|(key, _)| key.clone());
        if let Some(dropped) = oldest.and_then(|key| self.heard.remove(&key)) {
            unknown(&dropped.live, alerts, at);
        }
    }

    /// Does what is due at `now`.
    pub fn tick(&mut self, alerts: &mut Alerts, now: Monotonic) {
        for heard in self.heard.values() {
            for (when, live) in heard.words.iter().zip(&heard.live) {
                if now.since(*when) >= SILENT_AFTER {
                    for identity in live {
                        alerts.unknown(identity, now);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
