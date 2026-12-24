//! Limits the crew sets on live values (SPEC-0110): from the limits, the fresh values and the time
//! to what is to be raised or ended. Pure.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use engine_api::{Details, Identity, Monotonic, Origin, Priority, Subject};

use crate::alerts::{Alerts, Raise};

/// The kind of the alert for a value past its limit.
pub const LIMIT: &str = "limit";
/// The kind of the alert for a limit that cannot be watched.
pub const BLIND: &str = "limit.blind";
/// The producer of both.
pub const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("limits"));
/// How long a value is missing before that is told, and the longest gap that the delay goes through.
pub const BLIND_AFTER: Duration = Duration::from_secs(30);
/// How often the values of a live alert are told anew.
pub const VALUES_EVERY: Duration = Duration::from_secs(1);

/// Which side of the number is past it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bound {
    /// Less than this is past.
    Below(f64),
    /// More than this is past.
    Above(f64),
}

/// One limit, as its document says.
#[derive(Debug, Clone, PartialEq)]
pub struct Limit {
    /// The name of its document.
    pub name: String,
    /// A number of the own vessel.
    pub path: String,
    /// The limit, in the value's SI unit.
    pub bound: Bound,
    /// How urgent.
    pub priority: Priority,
    /// How long past it before the alert.
    pub delay: Duration,
    /// How far back over it ends the alert.
    pub margin: f64,
    /// Whether the absolute value is compared.
    pub magnitude: bool,
}

/// What the store has for the path of a limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sample {
    /// A number that can be relied on now.
    Fresh(f64),
    /// Nothing that can.
    Nothing,
    /// Something that is no number.
    NotANumber,
}

/// One limit and what is remembered of it.
#[derive(Debug)]
struct Watched {
    limit: Limit,
    /// Since when the values have been past it, and since when back by the margin.
    past: Option<Monotonic>,
    back: Option<Monotonic>,
    /// When a value was last there, or when the limit began.
    seen: Monotonic,
    /// The numbers are new: the next value is assessed with no delay.
    changed: bool,
    not_a_number: bool,
    /// The alerts that may be live.
    raised: bool,
    blind: bool,
    /// When the values of the alert were last told.
    told: Option<Monotonic>,
}

/// Every limit that runs, and what is remembered of each.
#[derive(Debug, Default)]
pub struct Monitor {
    watched: BTreeMap<String, Watched>,
    /// What was last told as not watched because it cannot be read.
    unread: Vec<Subject>,
}

fn identity(kind: &'static str, name: &str) -> Identity {
    Identity {
        kind: kind.into(),
        subject: Subject::Instance(name.into()),
        origin: ORIGIN,
    }
}

impl Watched {
    fn new(limit: Limit, now: Monotonic) -> Self {
        Self {
            limit,
            past: None,
            back: None,
            seen: now,
            changed: false,
            not_a_number: false,
            raised: false,
            blind: false,
            told: None,
        }
    }

    fn end(&mut self, alerts: &mut Alerts, now: Monotonic) {
        if std::mem::take(&mut self.raised) {
            alerts.end(&identity(LIMIT, &self.limit.name), now);
        }
        self.told = None;
    }

    fn end_blind(&mut self, alerts: &mut Alerts, now: Monotonic) {
        if std::mem::take(&mut self.blind) {
            alerts.end(&identity(BLIND, &self.limit.name), now);
        }
    }

    fn step(&mut self, sample: Sample, alerts: &mut Alerts, now: Monotonic) {
        let Sample::Fresh(value) = sample else {
            self.missing(alerts, now);
            return;
        };
        // A long gap breaks what was being counted.
        if now.since(self.seen) >= BLIND_AFTER {
            self.past = None;
            self.back = None;
        }
        self.seen = now;
        self.end_blind(alerts, now);
        let compared = if self.limit.magnitude {
            value.abs()
        } else {
            value
        };
        let (limit, past, back) = match self.limit.bound {
            Bound::Below(limit) => (
                limit,
                compared < limit,
                compared >= limit + self.limit.margin,
            ),
            Bound::Above(limit) => (
                limit,
                compared > limit,
                compared <= limit - self.limit.margin,
            ),
        };
        let at_once = std::mem::take(&mut self.changed);
        self.past = past.then(|| self.past.unwrap_or(now));
        self.back = back.then(|| self.back.unwrap_or(now));
        let lasted = |since: Option<Monotonic>| {
            since.is_some_and(|since| at_once || now.since(since) >= self.limit.delay)
        };
        // After new numbers, anything that is not past them ends it.
        if self.raised && (lasted(self.back) || at_once && !past) {
            self.end(alerts, now);
        } else if self.raised || lasted(self.past) {
            self.raise(value, limit, alerts, now);
        }
    }

    fn missing(&mut self, alerts: &mut Alerts, now: Monotonic) {
        // Time with no value is no time back within the limit.
        self.back = None;
        if self.raised {
            alerts.unknown(&identity(LIMIT, &self.limit.name), now);
            // When it can tell again, it says so at once.
            self.told = None;
        }
        if now.since(self.seen) >= BLIND_AFTER {
            let priority = if self.limit.priority == Priority::Caution {
                Priority::Caution
            } else {
                Priority::Warning
            };
            let raise = Raise {
                identity: identity(BLIND, &self.limit.name),
                priority,
                details: Details::default(),
            };
            // What there is no room for is counted by the manager, and tried again.
            self.blind |= alerts.raise(raise, now).is_some();
        }
    }

    fn raise(&mut self, value: f64, limit: f64, alerts: &mut Alerts, now: Monotonic) {
        if self.told.is_some_and(|told| now.since(told) < VALUES_EVERY) {
            return;
        }
        let raise = Raise {
            identity: identity(LIMIT, &self.limit.name),
            priority: self.limit.priority,
            details: Details {
                values: vec![("value".into(), value), ("limit".into(), limit)],
                ..Details::default()
            },
        };
        if alerts.raise(raise, now).is_some() {
            self.raised = true;
            self.told = Some(now);
        }
    }
}

impl Monitor {
    /// Takes the limits there are now.
    pub fn set(&mut self, limits: &[Limit], alerts: &mut Alerts, now: Monotonic) {
        let names: BTreeSet<&str> = limits.iter().map(|limit| limit.name.as_str()).collect();
        self.watched.retain(|name, watched| {
            let stays = names.contains(name.as_str());
            if !stays {
                watched.end(alerts, now);
                watched.end_blind(alerts, now);
            }
            stays
        });
        for limit in limits {
            match self.watched.get_mut(&limit.name) {
                Some(watched) if watched.limit == *limit => {}
                // Another value to watch is another limit.
                Some(watched)
                    if watched.limit.path != limit.path
                        || watched.limit.magnitude != limit.magnitude =>
                {
                    watched.end(alerts, now);
                    watched.end_blind(alerts, now);
                    *watched = Watched::new(limit.clone(), now);
                }
                Some(watched) => {
                    // Only new numbers are assessed anew; the rest changes nothing of the count.
                    if watched.limit.bound != limit.bound {
                        watched.past = None;
                        watched.back = None;
                        watched.changed = true;
                    }
                    watched.limit = limit.clone();
                    watched.told = None;
                }
                None => {
                    let watched = Watched::new(limit.clone(), now);
                    self.watched.insert(limit.name.clone(), watched);
                }
            }
        }
    }

    /// Takes what cannot be watched because it cannot be read: the names of documents that no limit
    /// runs from, and whether the folder itself cannot be read.
    pub fn unreadable(
        &mut self,
        names: &[String],
        folder: bool,
        alerts: &mut Alerts,
        now: Monotonic,
    ) {
        let mut unread: Vec<Subject> = names
            .iter()
            .map(|name| Subject::Instance(name.as_str().into()))
            .collect();
        // No limit has the own vessel as its subject.
        unread.extend(folder.then_some(Subject::OwnVessel));
        let of = |subject: &Subject| Identity {
            kind: BLIND.into(),
            subject: subject.clone(),
            origin: ORIGIN,
        };
        for gone in self.unread.iter().filter(|s| !unread.contains(s)) {
            alerts.end(&of(gone), now);
        }
        for new in unread.iter().filter(|s| !self.unread.contains(s)) {
            let raise = Raise {
                identity: of(new),
                priority: Priority::Warning,
                details: Details::default(),
            };
            // What there is no room for is counted by the manager.
            let _ = alerts.raise(raise, now);
        }
        self.unread = unread;
    }

    /// Raises and ends what is due. Returns the names of the limits that are now found to be on a
    /// path that holds no number.
    pub fn step(
        &mut self,
        sample: impl Fn(&str) -> Sample,
        alerts: &mut Alerts,
        now: Monotonic,
    ) -> Vec<String> {
        let mut named = Vec::new();
        for (name, watched) in &mut self.watched {
            let sample = sample(&watched.limit.path);
            if sample == Sample::NotANumber && !watched.not_a_number {
                named.push(name.clone());
            }
            // A gap does not make it news again.
            if sample != Sample::Nothing {
                watched.not_a_number = sample == Sample::NotANumber;
            }
            watched.step(sample, alerts, now);
        }
        named
    }
}

#[cfg(test)]
mod tests;
