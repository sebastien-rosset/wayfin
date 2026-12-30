//! The warning for a transponder that sends another MMSI than the one that was set (SPEC-0113). Pure.

use std::borrow::Cow;
use std::collections::BTreeMap;

use engine_api::{
    Details, DistressBeacon, Identity, Monotonic, Origin, Priority, SourceId, Subject,
};

use crate::alerts::{Alerts, Raise};
use crate::targets::OWN_FOR;

/// The kind of the alert.
pub const KIND: &str = "ais.own-mmsi-mismatch";
/// Its producer.
pub const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("ais"));
/// Most transponders that are remembered.
pub const MAX_HEARD: usize = 64;

/// What the transponders said.
#[derive(Debug, Default)]
pub struct Check {
    set: Option<u32>,
    /// The last number of each source, and when.
    heard: BTreeMap<String, (u32, Monotonic)>,
    /// Whether the warning may be live.
    raised: bool,
}

impl Check {
    /// Takes the number as the skipper set it.
    pub fn set(&mut self, mmsi: Option<u32>) {
        self.set = mmsi;
    }

    /// Takes an own transmission.
    pub fn said(&mut self, source: &SourceId, mmsi: u32, at: Monotonic) {
        if mmsi == 0 || DistressBeacon::of(mmsi).is_some() {
            return;
        }
        let name = source.as_str();
        if !self.heard.contains_key(name) && self.heard.len() >= MAX_HEARD {
            // One that agrees makes room first, then the one heard longest ago.
            let goes = self
                .heard
                .iter()
                .min_by_key(|(_, (mmsi, at))| (Some(*mmsi) != self.set, *at))
                .map(|(name, _)| name.clone());
            if let Some(goes) = goes {
                self.heard.remove(&goes);
            }
        }
        self.heard.insert(name.to_owned(), (mmsi, at));
    }

    /// Forgets the sources whose names start like these.
    pub fn withdraw(&mut self, prefixes: &[String]) {
        self.heard
            .retain(|name, _| !prefixes.iter().any(|p| name.starts_with(p.as_str())));
    }

    /// Raises or ends what is due.
    pub fn step(&mut self, alerts: &mut Alerts, now: Monotonic) {
        let identity = Identity {
            kind: KIND.into(),
            subject: Subject::OwnVessel,
            origin: ORIGIN,
        };
        let restored = alerts.restored(&identity);
        self.raised |= restored;
        let set = self.set;
        // Restored, and no transponder has said anything yet: nothing to judge by.
        if restored && set.is_some() && self.heard.is_empty() {
            return;
        }
        let mut others = self
            .heard
            .values()
            .filter(|(mmsi, _)| set.is_some_and(|set| set != *mmsi))
            .peekable();
        let Some(set) = set.filter(|_| others.peek().is_some()) else {
            if std::mem::take(&mut self.raised) {
                alerts.end(&identity, now);
            }
            return;
        };
        // What a silent transponder said is not taken back by another one.
        let Some((sent, _)) = others.find(|(_, at)| now.since(*at) <= OWN_FOR) else {
            if self.raised {
                alerts.unknown(&identity, now);
            }
            return;
        };
        let raise = Raise {
            identity,
            priority: Priority::Warning,
            details: Details {
                values: vec![
                    ("set".into(), f64::from(set)),
                    ("sent".into(), f64::from(*sent)),
                ],
                ..Details::default()
            },
        };
        self.raised |= alerts.raise(raise, now).is_some();
    }
}

#[cfg(test)]
mod tests;
