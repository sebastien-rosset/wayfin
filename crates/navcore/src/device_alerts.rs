//! Alerts that other devices raise (SPEC-0111): from what a device says of its alerts, and the time,
//! to what is to be raised or ended. Pure.

use engine_api::{DeviceReport, DeviceSays};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use engine_api::{Alert, Condition, Details, Identity, Monotonic, Origin, Priority, Subject};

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
    /// Whether it cannot be told since the device was last heard about it.
    unknown: bool,
}

/// A device, what of it, and its number.
type Named = (String, String, u32);

/// One thing too many, to be said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The device has as many live alerts as one may; said once until it has room again.
    Device(String),
    /// The list of alerts is full.
    List(String),
}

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

/// Whether a device is one of a connection, or is the device, that a prefix names.
fn is_under(device: &str, prefixes: &[String]) -> bool {
    prefixes.iter().any(|prefix| {
        // A prefix is that of a connection, or the whole name of a device and a separator.
        device.starts_with(prefix.as_str()) || prefix.strip_suffix([':', '.']) == Some(device)
    })
}

/// The connection of a device, `nmea2000:<connection>` of `nmea2000:<connection>:<device>`. A
/// further sender of a connection, `nmea2000:<connection>:<sender>/<device>`, counts as its own
/// (SPEC-0115): another gateway's device is not this one's successor.
fn connection(device: &str) -> &str {
    device
        .rsplit_once('/')
        .or_else(|| device.rsplit_once(':'))
        .map_or(device, |(connection, _)| connection)
}

impl DeviceAlerts {
    /// Takes up the restored alerts (SPEC-0214): each cannot be told until its device speaks of it.
    pub fn take_up(&mut self, alerts: &[Alert], now: Monotonic) {
        for alert in alerts {
            let (Origin::Device { source, id }, Subject::Instance(about)) =
                (&alert.identity.origin, &alert.identity.subject)
            else {
                continue;
            };
            if alert.identity.kind != KIND
                || alert.condition == Condition::Ended
                || self.followed.len() >= MAX_FOLLOWED
            {
                continue;
            }
            let acknowledged = alert
                .details
                .values
                .iter()
                .any(|(name, value)| name == "device_acknowledged" && *value > 0.0);
            self.followed.insert(
                (source.to_string(), about.to_string(), *id),
                Followed {
                    heard: now,
                    priority: alert.priority,
                    text: alert.details.text.clone(),
                    acknowledged,
                    live: true,
                    unknown: true,
                },
            );
        }
    }

    /// Takes one message. Returns what there was no room for.
    pub fn report(
        &mut self,
        report: DeviceReport,
        alerts: &mut Alerts,
        at: Monotonic,
    ) -> Option<Refused> {
        let DeviceReport {
            device,
            about,
            number,
            says,
        } = report;
        if says == DeviceSays::Listed {
            self.listed(&(device, about, number), alerts, at);
            return None;
        }
        // Anything else the device says of its alerts shows that it is there.
        for (_, followed) in self
            .followed
            .iter_mut()
            .filter(|(named, _)| named.0 == device)
        {
            followed.heard = at;
        }
        let key = (device, about, number);
        let (priority, text, acknowledged) = match says {
            DeviceSays::Nothing | DeviceSays::Listed => return None,
            DeviceSays::Over => {
                if let Some(followed) = self.followed.get_mut(&key) {
                    followed.live = false;
                }
                alerts.end(&identity(&key), at);
                return None;
            }
            DeviceSays::Text(text) => {
                let text = clean(&text);
                let followed = self.follow(&key, at)?;
                followed.text = Some(text);
                // Words say nothing of the state: what cannot be told stays so.
                if followed.live && !followed.unknown {
                    Self::raise(&key, followed, alerts, at);
                }
                return None;
            }
            DeviceSays::Active {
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
            if held >= MAX_LIVE && !self.give_up_one(&key.0, alerts, at) {
                return self
                    .full
                    .insert(key.0.clone())
                    .then_some(Refused::Device(key.0));
            }
            self.full.remove(&key.0);
        }
        self.end_orphans(&key, alerts, at);
        let followed = self.follow(&key, at)?;
        followed.priority = priority;
        followed.acknowledged = acknowledged;
        if let Some(text) = text {
            followed.text = Some(clean(&text));
        }
        followed.unknown = false;
        let raised = Self::raise(&key, followed, alerts, at);
        followed.live |= raised;
        (!raised).then_some(Refused::List(key.0))
    }

    /// A list names one of the device's alerts: that one is heard, and nothing is raised by it.
    fn listed(&mut self, key: &Named, alerts: &mut Alerts, at: Monotonic) {
        let Some(followed) = self.followed.get_mut(key) else {
            return;
        };
        followed.heard = at;
        if followed.live && followed.unknown {
            followed.unknown = false;
            Self::raise(key, followed, alerts, at);
        }
    }

    /// Makes room for another alert of a device: one that cannot be told and that a person has
    /// acknowledged goes.
    fn give_up_one(&mut self, device: &str, alerts: &mut Alerts, at: Monotonic) -> bool {
        let listed = alerts.cell().load();
        let goes = self
            .followed
            .iter()
            .filter(|(key, f)| key.0 == device && f.live && f.unknown)
            .filter(|(key, _)| {
                let wanted = identity(key);
                listed
                    .iter()
                    .any(|a| a.identity == wanted && a.acknowledged.is_some())
            })
            .min_by_key(|(_, f)| f.heard)
            .map(|(key, _)| key.clone());
        let Some(goes) = goes else {
            return false;
        };
        self.followed.remove(&goes);
        // Acknowledged, an end removes it from the list.
        alerts.end(&identity(&goes), at);
        true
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
            unknown: false,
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

    /// What a device that lost its name raised is its successor's to say. The data source in `about`
    /// is what tells that it is the same alert: with none, nothing is taken as the same.
    fn end_orphans(&mut self, key: &Named, alerts: &mut Alerts, at: Monotonic) {
        if key.1.ends_with("/-") {
            return;
        }
        let here = connection(&key.0);
        let followed = &mut self.followed;
        self.orphans.retain(|old| {
            let same = connection(&old.0) == here && old.1 == key.1 && old.2 == key.2;
            if same && old.0 != key.0 {
                followed.remove(old);
                alerts.end(&identity(old), at);
            }
            !same
        });
    }

    /// Takes note that the devices whose names start like these cannot be heard: their connection
    /// dropped or was taken away.
    pub fn lost(&mut self, prefixes: &[String], alerts: &mut Alerts, at: Monotonic) {
        for (key, followed) in &mut self.followed {
            if followed.live && is_under(&key.0, prefixes) {
                followed.unknown = true;
                alerts.unknown(&identity(key), at);
            }
        }
    }

    /// Takes note that an address claim renamed these devices.
    pub fn renamed(&mut self, prefixes: &[String], alerts: &mut Alerts, at: Monotonic) {
        self.lost(prefixes, alerts, at);
        for (key, followed) in &self.followed {
            if followed.live && is_under(&key.0, prefixes) && self.orphans.len() < MAX_FOLLOWED {
                self.orphans.insert(key.clone());
            }
        }
    }

    /// Does what is due at `now`.
    pub fn tick(&mut self, alerts: &mut Alerts, now: Monotonic) {
        for (key, followed) in &mut self.followed {
            if followed.live && now.since(followed.heard) >= SILENT_AFTER {
                followed.unknown = true;
                alerts.unknown(&identity(key), now);
            }
        }
    }
}

#[cfg(test)]
mod tests;
