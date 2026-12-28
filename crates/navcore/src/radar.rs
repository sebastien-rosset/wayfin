//! The targets the radars track (SPEC-0182). Pure: time is an argument. No alarm is raised from them.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use engine_api::{
    Heard, Monotonic, RADAR_STALE_AFTER, RadarReport, RadarStatus, RadarTarget, SourceId,
};

use crate::store::SnapshotCell;

/// Where readers load the targets from.
pub type RadarCell = SnapshotCell<Vec<RadarTarget>>;

/// Most targets of all radars.
pub const MAX_TARGETS: usize = 1000;
/// Most radars.
pub const MAX_SENDERS: usize = 8;
/// Longest name that is kept.
const MAX_NAME: usize = 64;
/// Silence after which a target is gone.
const GONE_AFTER: Duration = Duration::from_secs(90);
/// The list is published at most this often.
const PUBLISH_EVERY: Duration = Duration::from_secs(1);

/// The targets of each radar.
#[derive(Debug)]
pub struct Radar {
    senders: BTreeMap<String, BTreeMap<u16, RadarTarget>>,
    cell: RadarCell,
    dirty: bool,
    published: Option<Monotonic>,
}

impl Default for Radar {
    fn default() -> Self {
        Self {
            senders: BTreeMap::new(),
            cell: SnapshotCell::new(Arc::new(Vec::new())),
            dirty: false,
            published: None,
        }
    }
}

/// The sender of a source: its name without the message that carried it. A sentence's talker is part
/// of the sender, since two radars can share a connection.
fn sender_of(source: &SourceId) -> &str {
    let name = source.as_str();
    if name.starts_with("nmea0183:")
        && let Some(sender) = name.len().checked_sub(3).and_then(|end| name.get(..end))
    {
        return sender;
    }
    name.rfind([':', '/'])
        .and_then(|at| name.get(..=at))
        .unwrap_or(name)
}

fn named_as(name: &str) -> Option<Arc<str>> {
    let kept: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    (!kept.is_empty()).then(|| kept.into())
}

/// When the last of a sender's targets was heard.
fn last_of(targets: &BTreeMap<u16, RadarTarget>) -> Option<Monotonic> {
    targets.values().map(|t| t.last_heard).max()
}

impl Radar {
    /// The cell that readers load.
    pub fn cell(&self) -> RadarCell {
        self.cell.clone()
    }

    /// Drops the targets of the radars under these names: their connection or device is gone.
    pub fn lost(&mut self, prefixes: &[String]) {
        let before = self.senders.len();
        self.senders.retain(|sender, _| {
            !prefixes
                .iter()
                .any(|prefix| sender.starts_with(prefix.as_str()))
        });
        if before != self.senders.len() {
            self.dirty = true;
            // Not held back: what is gone is not shown as current.
            self.published = None;
        }
    }

    /// Takes a report of the radar behind `source`.
    pub fn take(&mut self, source: &SourceId, report: RadarReport, at: Monotonic) {
        let sender = sender_of(source);
        match report {
            RadarReport::Track {
                number,
                name,
                status,
                track,
            } => {
                if let Some(target) = self.heard(sender, number, status, at) {
                    target.name = name.as_deref().and_then(named_as).or(target.name.take());
                    target.track = Some(Heard { value: track, at });
                }
            }
            RadarReport::Position {
                number,
                name,
                status,
                position,
            } => {
                if let Some(target) = self.heard(sender, number, status, at) {
                    target.name = name.as_deref().and_then(named_as).or(target.name.take());
                    if let Some(value) = position {
                        target.position = Some(Heard { value, at });
                    }
                }
            }
            RadarReport::Names(names) => {
                let Some(targets) = self.senders.get_mut(sender) else {
                    return;
                };
                for (number, name) in names {
                    if let Some(target) = targets.get_mut(&number)
                        && let Some(name) = named_as(&name)
                    {
                        target.name = Some(name);
                        self.dirty = true;
                    }
                }
            }
        }
    }

    /// The target that a report of this number speaks of, made if it is new; `None` when the report
    /// says that it is lost.
    fn heard(
        &mut self,
        sender: &str,
        number: u16,
        status: Option<RadarStatus>,
        at: Monotonic,
    ) -> Option<&mut RadarTarget> {
        if status == Some(RadarStatus::Lost) {
            if let Some(targets) = self.senders.get_mut(sender) {
                self.dirty |= targets.remove(&number).is_some();
            }
            return None;
        }
        self.dirty = true;
        let new = !self
            .senders
            .get(sender)
            .is_some_and(|targets| targets.contains_key(&number));
        if new {
            self.make_room(sender);
        }
        let target = self
            .senders
            .entry(sender.to_owned())
            .or_default()
            .entry(number)
            .or_insert_with(|| RadarTarget {
                source: SourceId::new(sender),
                number,
                name: None,
                status: None,
                track: None,
                position: None,
                last_heard: at,
            });
        target.status = status.or(target.status);
        target.last_heard = at;
        Some(target)
    }

    /// Makes room for one more target of `sender`: gives up the radar, or the target, heard longest
    /// ago.
    fn make_room(&mut self, sender: &str) {
        if !self.senders.contains_key(sender)
            && self.senders.len() >= MAX_SENDERS
            && let Some(oldest) = self
                .senders
                .iter()
                .min_by_key(|(_, targets)| last_of(targets))
                .map(|(name, _)| name.clone())
        {
            self.senders.remove(&oldest);
        }
        if self.senders.values().map(BTreeMap::len).sum::<usize>() < MAX_TARGETS {
            return;
        }
        let oldest = self
            .senders
            .iter()
            .flat_map(|(name, targets)| {
                targets
                    .values()
                    .map(move |t| (t.last_heard, name.clone(), t.number))
            })
            .min();
        if let Some((_, name, number)) = oldest
            && let Some(targets) = self.senders.get_mut(&name)
        {
            targets.remove(&number);
        }
    }

    /// Drops what is too old and publishes what changed.
    pub fn tick(&mut self, now: Monotonic) {
        for targets in self.senders.values_mut() {
            let before = targets.len();
            targets.retain(|_, target| now.since(target.last_heard) <= GONE_AFTER);
            self.dirty |= before != targets.len();
            // A value that newer reports of the target have not said again does not stay current.
            for target in targets.values_mut() {
                let last = target.last_heard;
                let old = |at: Monotonic| at < last && now.since(at) > RADAR_STALE_AFTER;
                if target.track.is_some_and(|t| old(t.at)) {
                    target.track = None;
                    self.dirty = true;
                }
                if target.position.is_some_and(|p| old(p.at)) {
                    target.position = None;
                    self.dirty = true;
                }
            }
        }
        self.senders.retain(|_, targets| !targets.is_empty());
        let due = self
            .published
            .is_none_or(|at| now.since(at) >= PUBLISH_EVERY);
        if self.dirty && due {
            self.dirty = false;
            self.published = Some(now);
            let list = self
                .senders
                .values()
                .flat_map(BTreeMap::values)
                .cloned()
                .collect();
            self.cell.store(Arc::new(list));
        }
    }
}

#[cfg(test)]
mod tests;
