//! The caution for a sender whose positions are not in WGS84 (SPEC-0126). Pure.

use engine_api::DatumReport;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::time::Duration;

use engine_api::{
    Alert, Condition, Details, Identity, Monotonic, Origin, Priority, SourceId, Subject,
};

use crate::alerts::{Alerts, Raise};
use crate::targets::named;

/// The kind of the alert.
pub const KIND: &str = "gnss.datum-not-wgs84";
/// Its producer.
pub const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("datum"));
/// Most senders of another datum that are remembered.
pub const MAX_SENDERS: usize = 64;
/// How long a sender may name no datum before the condition is unknown.
pub const UNKNOWN_AFTER: Duration = Duration::from_secs(300);

/// The senders that named another datum, and when they last did.
#[derive(Debug, Default)]
pub struct Datums {
    heard: BTreeMap<String, Monotonic>,
}

impl Datums {
    /// Takes up the restored cautions (SPEC-0214).
    pub fn take_up(&mut self, alerts: &[Alert], now: Monotonic) {
        for alert in alerts {
            if let Subject::Source(source) = &alert.identity.subject
                && alert.identity.origin == ORIGIN
                && alert.condition != Condition::Ended
                && self.heard.len() < MAX_SENDERS
            {
                self.heard.insert(source.to_string(), now);
            }
        }
    }

    /// Takes what a sender says.
    pub fn take(&mut self, report: DatumReport, alerts: &mut Alerts, at: Monotonic) {
        let Some(wgs84) = is_wgs84(&report.name) else {
            return;
        };
        let source = report.source.as_str();
        if wgs84 {
            if self.heard.remove(source).is_some() {
                alerts.end(&identity(source), at);
            }
            return;
        }
        if !self.heard.contains_key(source) && self.heard.len() >= MAX_SENDERS {
            return;
        }
        self.heard.insert(source.to_owned(), at);
        let values = [
            ("latitudeOffset", report.latitude_offset),
            ("longitudeOffset", report.longitude_offset),
            ("altitudeOffset", report.altitude_offset),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((Cow::Borrowed(name), value?)))
        .collect();
        // What there is no room for is counted by the manager, and tried again with the next message.
        let _ = alerts.raise(
            Raise {
                identity: identity(source),
                priority: Priority::Caution,
                details: Details {
                    values,
                    text: Some(report.name),
                    ..Details::default()
                },
            },
            at,
        );
    }

    /// Ends the cautions of the sources whose names start like these, and forgets them.
    pub fn withdraw(&mut self, prefixes: &[String], alerts: &mut Alerts, at: Monotonic) {
        self.heard.retain(|source, _| {
            let gone = named(&SourceId::new(source), prefixes);
            if gone {
                alerts.end(&identity(source), at);
            }
            !gone
        });
    }

    /// Says which senders can no longer be told about.
    pub fn tick(&self, alerts: &mut Alerts, now: Monotonic) {
        for (source, at) in &self.heard {
            if now.since(*at) > UNKNOWN_AFTER {
                alerts.unknown(&identity(source), now);
            }
        }
    }
}

fn identity(source: &str) -> Identity {
    Identity {
        kind: KIND.into(),
        subject: Subject::Source(source.into()),
        origin: ORIGIN,
    }
}

/// Whether a datum's code or name is WGS84: `WGS84` with or without spaces, or the code `W84` with
/// at most a subdivision character. `None` for an empty name, which says nothing.
fn is_wgs84(name: &str) -> Option<bool> {
    let name: String = name
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (!name.is_empty())
        .then(|| name == "WGS84" || (name.starts_with("W84") && name.chars().count() <= 4))
}

#[cfg(test)]
mod tests;
