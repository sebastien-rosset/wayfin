//! Engine and transmission warnings (SPEC-0112) and fault codes (SPEC-0196): from the status words and
//! the codes that a device sends, and the time, to what is to be raised or ended. Pure.

use engine_api::{EnginePart, FaultReport, StatusReport};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use engine_api::{Alert, Condition, Details, Identity, Monotonic, Origin, Priority, Subject};

use crate::alerts::{Alerts, Raise};

/// How long a device goes without a status before its warnings are unknown.
pub const SILENT_AFTER: Duration = Duration::from_secs(30);

/// Most devices, parts and instances followed at once; the one heard longest ago makes room.
pub const MAX_FOLLOWED: usize = 64;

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
    /// When each word, and the list of fault codes, was last given.
    words: [Monotonic; SAID],
    /// The alerts that each has raised and not ended.
    live: [BTreeSet<Identity>; SAID],
}

/// What a device says of a part: two status words and a list of fault codes (SPEC-0196).
const SAID: usize = 3;
/// Which of them is the list.
const CODES: usize = 2;

type Sender = (Arc<str>, EnginePart, u8);

/// What is remembered of the devices that send a status.
#[derive(Debug, Default)]
pub struct EngineWarnings {
    heard: BTreeMap<Sender, Heard>,
    /// What devices that lost their name had raised, until one of the same connection speaks for the
    /// same part.
    orphans: BTreeMap<Sender, [BTreeSet<Identity>; SAID]>,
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

fn unknown(live: &[BTreeSet<Identity>; SAID], alerts: &mut Alerts, now: Monotonic) {
    for identity in live.iter().flatten() {
        alerts.unknown(identity, now);
    }
}

impl EngineWarnings {
    /// Takes up the restored warnings and faults (SPEC-0214): each is its device's to say or end.
    pub fn take_up(&mut self, alerts: &[Alert], now: Monotonic) {
        for alert in alerts {
            let identity = &alert.identity;
            let (Origin::Device { source, id }, Subject::Instance(name)) =
                (&identity.origin, &identity.subject)
            else {
                continue;
            };
            let part = if identity.kind.starts_with("engine.") {
                EnginePart::Engine
            } else if identity.kind.starts_with("transmission.") {
                EnginePart::Transmission
            } else {
                continue;
            };
            let number = name.strip_prefix("engine").and_then(|n| n.parse().ok());
            let Some(instance) = number.filter(|_| alert.condition != Condition::Ended) else {
                continue;
            };
            let said = if identity.kind.ends_with(".fault") {
                CODES
            } else {
                usize::from(*id >= 16)
            };
            let key = (Arc::clone(source), part, instance);
            if !self.heard.contains_key(&key) && self.heard.len() >= MAX_FOLLOWED {
                continue;
            }
            let heard = self.heard.entry(key).or_insert_with(|| Heard {
                at: now,
                words: [now; SAID],
                live: Default::default(),
            });
            if let Some(live) = heard.live.get_mut(said) {
                live.insert(identity.clone());
            }
        }
    }

    /// Takes what `device` says at `at`.
    pub fn report(
        &mut self,
        device: &str,
        report: StatusReport,
        alerts: &mut Alerts,
        at: Monotonic,
    ) {
        let heard = self.hear(
            (Arc::<str>::from(device), report.part, report.instance),
            alerts,
            at,
        );
        let table = match report.part {
            EnginePart::Engine => ENGINE,
            EnginePart::Transmission => TRANSMISSION,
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
        let given = [given[0].is_some(), given[1].is_some(), false];
        self.settle_orphans(device, report.part, report.instance, given, alerts, at);
    }

    /// Takes the fault codes that `device` lists at `at`: all that are active (SPEC-0196).
    pub fn faults(
        &mut self,
        device: &str,
        report: &FaultReport,
        alerts: &mut Alerts,
        at: Monotonic,
    ) {
        // The list is all the device's codes, so none stays under an engine it was taken for.
        for ((from, part, instance), heard) in &mut self.heard {
            if &**from == device && *part == report.part && *instance != report.instance {
                for gone in std::mem::take(&mut heard.live[CODES]) {
                    alerts.end(&gone, at);
                }
            }
        }
        let heard = self.hear(
            (Arc::<str>::from(device), report.part, report.instance),
            alerts,
            at,
        );
        let kind = match report.part {
            EnginePart::Engine => "engine.fault",
            EnginePart::Transmission => "transmission.fault",
        };
        let subject = Subject::Instance(format!("engine{}", report.instance).into());
        let mut listed = BTreeSet::new();
        for fault in &report.faults {
            let identity = Identity {
                kind: kind.into(),
                subject: subject.clone(),
                origin: Origin::Device {
                    source: device.into(),
                    id: fault.code,
                },
            };
            listed.insert(identity.clone());
            let raise = Raise {
                identity,
                priority: report.priority,
                details: Details {
                    text: Some(fault.text.clone()),
                    ..Details::default()
                },
            };
            // What there is no room for is counted by the manager.
            let _ = alerts.raise(raise, at);
        }
        heard.words[CODES] = at;
        for gone in heard.live[CODES].difference(&listed) {
            alerts.end(gone, at);
        }
        heard.live[CODES] = listed;
        let given = [false, false, true];
        self.settle_orphans(device, report.part, report.instance, given, alerts, at);
    }

    /// The memory of a sender, heard now.
    fn hear(&mut self, key: Sender, alerts: &mut Alerts, at: Monotonic) -> &mut Heard {
        if !self.heard.contains_key(&key) && self.heard.len() >= MAX_FOLLOWED {
            self.make_room(alerts, at);
        }
        let heard = self.heard.entry(key).or_insert_with(|| Heard {
            at,
            words: [at; SAID],
            live: Default::default(),
        });
        heard.at = at;
        heard
    }

    /// Whoever speaks for this part now has said what is so, of what it gave.
    fn settle_orphans(
        &mut self,
        device: &str,
        part: EnginePart,
        instance: u8,
        given: [bool; SAID],
        alerts: &mut Alerts,
        at: Monotonic,
    ) {
        let here = connection(device);
        self.orphans.retain(|(old, old_part, old_instance), live| {
            if connection(old) != here || (*old_part, *old_instance) != (part, instance) {
                return true;
            }
            for (identities, given) in live.iter_mut().zip(given) {
                if given {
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
