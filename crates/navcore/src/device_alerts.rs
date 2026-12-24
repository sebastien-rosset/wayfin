//! Alerts that other devices raise (SPEC-0111): from what a device says of its alerts, and the time,
//! to what is to be raised or ended. Pure.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use engine_api::{Details, Identity, Monotonic, Origin, Priority, Subject};

use crate::alerts::{Alerts, Raise};

/// The kind of every alert of a device.
pub const KIND: &str = "device.alert";
/// How long a device goes without an alert message before what it raised is unknown.
pub const SILENT_AFTER: Duration = Duration::from_secs(60);
/// Most live alerts of one device.
pub const MAX_LIVE: usize = 32;
/// Most alerts that are remembered, live or not.
pub const MAX_FOLLOWED: usize = 512;
/// The most characters of a text that are kept.
pub const MAX_TEXT: usize = 200;

/// What a device says of one of its alerts.
#[derive(Debug, Clone, PartialEq)]
pub enum Says {
    /// It is so.
    Active {
        /// How urgent.
        priority: Priority,
        /// In the device's words, if this message has them.
        text: Option<String>,
        /// Whether the device says someone there has acknowledged it.
        acknowledged: bool,
    },
    /// It is over.
    Over,
    /// Its words.
    Text(String),
    /// Nothing that changes it, such as a test.
    Nothing,
}

/// One message about an alert.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceReport {
    /// The device, as the names of its sources start.
    pub device: String,
    /// What of the device it is about.
    pub about: String,
    /// The device's number for the alert.
    pub number: u32,
    /// What it says.
    pub says: Says,
}

/// What is remembered of one alert.
#[derive(Debug)]
struct Followed {
    /// When its device last sent an alert message.
    heard: Monotonic,
    priority: Priority,
    text: Option<String>,
    acknowledged: bool,
    /// Whether it is raised and not ended.
    live: bool,
}

/// A device, what of it, and its number.
type Named = (String, String, u32);

/// What is remembered of the alerts of devices.
#[derive(Debug, Default)]
pub struct DeviceAlerts {
    followed: BTreeMap<Named, Followed>,
    /// Devices that were named for having too many.
    full: BTreeSet<String>,
    /// What was raised by a device that has since lost its name.
    orphans: BTreeSet<Named>,
}

fn identity((device, about, number): &Named) -> Identity {
    Identity {
        kind: KIND.into(),
        subject: Subject::Instance(about.as_str().into()),
        origin: Origin::Device {
            source: device.as_str().into(),
            id: *number,
        },
    }
}

/// A text of a device as it is kept.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .take(MAX_TEXT)
        .collect()
}

/// The connection of a device, `nmea2000:<connection>` of `nmea2000:<connection>:<device>`.
fn connection(device: &str) -> &str {
    device
        .rsplit_once(':')
        .map_or(device, |(connection, _)| connection)
}

impl DeviceAlerts {
    /// Takes one message. Returns the device when it has one alert too many, the first time.
    pub fn report(
        &mut self,
        report: DeviceReport,
        alerts: &mut Alerts,
        at: Monotonic,
    ) -> Option<String> {
        let DeviceReport {
            device,
            about,
            number,
            says,
        } = report;
        // Anything the device says of its alerts shows that it is there.
        for (_, followed) in self
            .followed
            .iter_mut()
            .filter(|(named, _)| named.0 == device)
        {
            followed.heard = at;
        }
        let key = (device, about, number);
        let (priority, text, acknowledged) = match says {
            Says::Nothing => return None,
            Says::Over => {
                if let Some(followed) = self.followed.get_mut(&key) {
                    followed.live = false;
                }
                alerts.end(&identity(&key), at);
                self.end_orphans(&key, alerts, at);
                return None;
            }
            Says::Text(text) => {
                let text = clean(&text);
                let followed = self.follow(&key, at)?;
                followed.text = Some(text);
                if followed.live {
                    Self::raise(&key, followed, alerts, at);
                }
                return None;
            }
            Says::Active {
                priority,
                text,
                acknowledged,
            } => (priority, text, acknowledged),
        };
        let live = self.followed.get(&key).is_some_and(|f| f.live);
        if !live {
            let held = self
                .followed
                .iter()
                .filter(|(named, f)| named.0 == key.0 && f.live)
                .count();
            if held >= MAX_LIVE {
                return self.full.insert(key.0.clone()).then_some(key.0);
            }
        }
        self.end_orphans(&key, alerts, at);
        let followed = self.follow(&key, at)?;
        followed.priority = priority;
        followed.acknowledged = acknowledged;
        if let Some(text) = text {
            followed.text = Some(clean(&text));
        }
        followed.live = Self::raise(&key, followed, alerts, at) || followed.live;
        None
    }

    /// The entry for an alert, made if there is room.
    fn follow(&mut self, key: &Named, at: Monotonic) -> Option<&mut Followed> {
        if !self.followed.contains_key(key) && self.followed.len() >= MAX_FOLLOWED {
            let goes = self
                .followed
                .iter()
                .filter(|(_, f)| !f.live)
                .min_by_key(|(_, f)| f.heard)
                .map(|(key, _)| key.clone())?;
            self.followed.remove(&goes);
        }
        Some(self.followed.entry(key.clone()).or_insert(Followed {
            heard: at,
            priority: Priority::Warning,
            text: None,
            acknowledged: false,
            live: false,
        }))
    }

    fn raise(key: &Named, followed: &Followed, alerts: &mut Alerts, at: Monotonic) -> bool {
        let raise = Raise {
            identity: identity(key),
            priority: followed.priority,
            details: Details {
                values: vec![
                    ("number".into(), f64::from(key.2)),
                    (
                        "device_acknowledged".into(),
                        f64::from(u8::from(followed.acknowledged)),
                    ),
                ],
                text: followed.text.clone(),
                ..Details::default()
            },
        };
        // What there is no room for is counted by the manager.
        alerts.raise(raise, at).is_some()
    }

    /// Whoever speaks for this alert now has it; what the old name raised is over.
    fn end_orphans(&mut self, key: &Named, alerts: &mut Alerts, at: Monotonic) {
        let here = connection(&key.0);
        self.orphans.retain(|old| {
            let same = connection(&old.0) == here && old.1 == key.1 && old.2 == key.2;
            if same && old.0 != key.0 {
                alerts.end(&identity(old), at);
            }
            !same
        });
    }

    /// Takes note that the devices whose names start like these cannot be heard: their connection
    /// dropped or was taken away, or an address claim renamed them.
    pub fn lost(&mut self, prefixes: &[String], alerts: &mut Alerts, at: Monotonic) {
        for (key, followed) in &self.followed {
            // A prefix is that of a connection, or the whole name of a device and a separator.
            let gone = prefixes.iter().any(|prefix| {
                key.0.starts_with(prefix.as_str())
                    || prefix.strip_suffix([':', '.']) == Some(key.0.as_str())
            });
            if gone && followed.live {
                alerts.unknown(&identity(key), at);
                if self.orphans.len() < MAX_FOLLOWED {
                    self.orphans.insert(key.clone());
                }
            }
        }
    }

    /// Does what is due at `now`.
    pub fn tick(&mut self, alerts: &mut Alerts, now: Monotonic) {
        for (key, followed) in &self.followed {
            if followed.live && now.since(followed.heard) >= SILENT_AFTER {
                alerts.unknown(&identity(key), now);
            }
        }
    }
}

#[cfg(test)]
mod tests;
