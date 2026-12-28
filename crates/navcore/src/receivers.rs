//! What GNSS receivers say of themselves (SPEC-0181): satellites, texts and antenna faults. Pure.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use engine_api::{
    Details, Identity, Monotonic, Origin, Priority, Receiver, ReceiverMessage, Satellite,
    SatelliteSystem, SkyReport, SourceId, Subject,
};

use crate::alerts::{Alerts, Raise};
use crate::store::SnapshotCell;
use crate::targets::named;

/// The kind of the alert of a broken antenna.
pub const ANTENNA_KIND: &str = "gnss.antenna";
/// Its producer.
pub const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("receivers"));
/// Most devices that are kept.
pub const MAX_DEVICES: usize = 8;
/// Most satellites of one device.
pub const MAX_SATELLITES: usize = 96;
/// Most different messages of one device.
pub const MAX_MESSAGES: usize = 8;
/// Most sets (talker and signal) of one device.
const MAX_SETS: usize = 16;
/// How long a set of satellites, or of used ones, counts.
pub const SATELLITES_FOR: Duration = Duration::from_secs(10);
/// How long a message is kept.
pub const MESSAGES_FOR: Duration = Duration::from_secs(24 * 60 * 60);
/// The least time between two publishes of changed satellites.
const PUBLISH_EVERY: Duration = Duration::from_secs(1);
/// The most characters of a message.
const MAX_TEXT: usize = 200;

/// The receivers, as readers see them.
pub type ReceiversCell = SnapshotCell<Vec<Receiver>>;

#[derive(Debug, Default)]
struct Device {
    sets: BTreeMap<String, (Monotonic, Vec<Satellite>)>,
    used: BTreeMap<Option<SatelliteSystem>, (Monotonic, Vec<u16>)>,
    messages: Vec<ReceiverMessage>,
    heard: Option<Monotonic>,
}

/// What the receivers say.
#[derive(Debug)]
pub struct Receivers {
    devices: BTreeMap<String, Device>,
    cell: ReceiversCell,
    dirty: bool,
    published: Option<Monotonic>,
}

impl Default for Receivers {
    fn default() -> Self {
        Self {
            devices: BTreeMap::new(),
            cell: SnapshotCell::new(Arc::new(Vec::new())),
            dirty: false,
            published: None,
        }
    }
}

/// The device of a source: its name without what follows the last separator.
fn device_of(source: &SourceId) -> &str {
    let name = source.as_str();
    name.rfind([':', '/'])
        .and_then(|at| name.get(..=at))
        .unwrap_or(name)
}

/// Whether a used set of this constellation, or of none named, speaks of the satellite.
fn counts(set: Option<SatelliteSystem>, numbers: &[u16], satellite: &Satellite) -> bool {
    use SatelliteSystem::{Glonass, Gps, Sbas};
    if !numbers.contains(&satellite.number) {
        return false;
    }
    match set {
        // Without a constellation, only the numbers that are unique across them say which it is.
        None => match satellite.system {
            Some(Gps | Sbas | Glonass) | None => true,
            Some(_) => false,
        },
        Some(Gps) => matches!(satellite.system, Some(Gps | Sbas) | None),
        Some(system) => satellite.system.is_none_or(|own| own == system),
    }
}

impl Device {
    fn satellites(&self) -> Vec<Satellite> {
        let mut merged: BTreeMap<(Option<SatelliteSystem>, u16), Satellite> = BTreeMap::new();
        for satellite in self.sets.values().flat_map(|(_, set)| set) {
            let key = (satellite.system, satellite.number);
            let better = merged
                .get(&key)
                .is_none_or(|held| satellite.snr_db > held.snr_db);
            if better && (merged.len() < MAX_SATELLITES || merged.contains_key(&key)) {
                merged.insert(key, *satellite);
            }
        }
        let mut satellites: Vec<Satellite> = merged.into_values().collect();
        if !self.used.is_empty() {
            for satellite in &mut satellites {
                satellite.used = Some(
                    self.used
                        .iter()
                        .any(|(system, (_, numbers))| counts(*system, numbers, satellite)),
                );
            }
        }
        satellites
    }

    fn is_empty(&self) -> bool {
        self.sets.is_empty() && self.used.is_empty() && self.messages.is_empty()
    }
}

fn identity(device: &str) -> Identity {
    Identity {
        kind: ANTENNA_KIND.into(),
        subject: Subject::Source(device.into()),
        origin: ORIGIN,
    }
}

/// Whether a text says the antenna is broken (`Some(true)`), well again, or neither.
fn antenna(text: &str) -> Option<bool> {
    let text = text.to_ascii_uppercase();
    let says = |words: [&str; 2]| words.iter().any(|w| text.contains(w));
    if says(["ANTENNA OPEN", "ANTENNA SHORT"]) || says(["ANTSTATUS=OPEN", "ANTSTATUS=SHORT"]) {
        Some(true)
    } else {
        says(["ANTENNA OK", "ANTSTATUS=OK"]).then_some(false)
    }
}

impl Receivers {
    /// Where readers load the receivers.
    pub fn cell(&self) -> ReceiversCell {
        self.cell.clone()
    }

    /// The device, made if there is room; the one heard longest ago makes room.
    fn device(&mut self, name: &str, at: Monotonic) -> &mut Device {
        if !self.devices.contains_key(name)
            && self.devices.len() >= MAX_DEVICES
            && let Some(oldest) = self
                .devices
                .iter()
                .min_by_key(|(_, d)| d.heard)
                .map(|(name, _)| name.clone())
        {
            self.devices.remove(&oldest);
        }
        self.dirty = true;
        let device = self.devices.entry(name.to_owned()).or_default();
        device.heard = Some(at);
        device
    }

    /// Takes what a device says of its satellites.
    pub fn sky(&mut self, source: &SourceId, report: SkyReport, at: Monotonic) {
        let device = self.device(device_of(source), at);
        match report {
            SkyReport::InView { set, satellites } => {
                if device.sets.len() < MAX_SETS || device.sets.contains_key(&set) {
                    let satellites = satellites.into_iter().take(MAX_SATELLITES).collect();
                    device.sets.insert(set, (at, satellites));
                }
            }
            SkyReport::Used { system, numbers } => {
                let numbers = numbers.into_iter().take(MAX_SATELLITES).collect();
                device.used.insert(system, (at, numbers));
            }
        }
    }

    /// Takes a text of a device.
    pub fn text(&mut self, source: &SourceId, text: &str, alerts: &mut Alerts, at: Monotonic) {
        let name = device_of(source);
        let kept: String = text
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_TEXT)
            .collect();
        match antenna(&kept) {
            Some(true) => {
                let raise = Raise {
                    identity: identity(name),
                    priority: Priority::Caution,
                    details: Details {
                        text: Some(kept.clone()),
                        ..Details::default()
                    },
                };
                // What there is no room for is counted by the manager.
                let _ = alerts.raise(raise, at);
            }
            Some(false) => alerts.end(&identity(name), at),
            None => {}
        }
        let messages = &mut self.device(name, at).messages;
        messages.retain(|m| m.text.as_ref() != kept);
        messages.push(ReceiverMessage {
            text: kept.into(),
            heard: at,
        });
        if messages.len() > MAX_MESSAGES {
            messages.remove(0);
        }
    }

    /// Takes note that the devices whose names start like these cannot be heard.
    pub fn lost(&mut self, prefixes: &[String], alerts: &mut Alerts, at: Monotonic) {
        // Told for every device, also one that is no longer kept: its caution is still live.
        let live: Vec<Identity> = alerts
            .cell()
            .load()
            .iter()
            .filter(|a| a.identity.kind == ANTENNA_KIND)
            .filter(|a| {
                matches!(&a.identity.subject, Subject::Source(device)
                    if named(&SourceId::new(device), prefixes))
            })
            .map(|a| a.identity.clone())
            .collect();
        for identity in &live {
            alerts.unknown(identity, at);
        }
    }

    /// Drops what is too old and publishes what changed.
    pub fn tick(&mut self, now: Monotonic) {
        for device in self.devices.values_mut() {
            let before = (device.sets.len(), device.used.len(), device.messages.len());
            device
                .sets
                .retain(|_, (at, _)| now.since(*at) <= SATELLITES_FOR);
            device
                .used
                .retain(|_, (at, _)| now.since(*at) <= SATELLITES_FOR);
            device
                .messages
                .retain(|m| now.since(m.heard) <= MESSAGES_FOR);
            self.dirty |= before != (device.sets.len(), device.used.len(), device.messages.len());
        }
        self.devices.retain(|_, device| !device.is_empty());
        let due = self
            .published
            .is_none_or(|at| now.since(at) >= PUBLISH_EVERY);
        if self.dirty && due {
            self.dirty = false;
            self.published = Some(now);
            self.cell.store(Arc::new(self.list()));
        }
    }

    fn list(&self) -> Vec<Receiver> {
        self.devices
            .iter()
            // A used list alone says nothing to show a reader yet.
            .filter(|(_, device)| !device.sets.is_empty() || !device.messages.is_empty())
            .map(|(name, device)| Receiver {
                device: SourceId::new(name),
                satellites: device.satellites(),
                satellites_heard: device.sets.values().map(|(at, _)| *at).max(),
                messages: device.messages.clone(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
