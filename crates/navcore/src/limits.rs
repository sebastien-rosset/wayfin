//! Limits the crew sets on live values (SPEC-0110): from the limits, the fresh values and the time
//! to what is to be raised or ended. Pure.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::f64::consts::TAU;
use std::time::Duration;

use engine_api::{
    AlertId, Condition, Details, Identity, Monotonic, Origin, Priority, Repeats, Subject,
};

use crate::alerts::{Alerts, Raise};

/// The values of an alert, by name.
type Values = Vec<(Cow<'static, str>, f64)>;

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

/// How long after its end an alert that was taken off the list still returns as the same.
pub const SAME_WITHIN: Duration = Duration::from_secs(3600);

/// Which side of the number is past it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bound {
    /// Less than this is past.
    Below(f64),
    /// More than this is past.
    Above(f64),
    /// A fall of more than `by` from the highest value of the last `over` is past.
    Falls {
        /// In the value's SI unit.
        by: f64,
        /// How long back the highest is looked for.
        over: Duration,
    },
    /// A rise of more than `by` from the lowest value of the last `over` is past.
    Rises {
        /// In the value's SI unit.
        by: f64,
        /// How long back the lowest is looked for.
        over: Duration,
    },
    /// An angle outside the arc that goes clockwise from `from` to `to` is past; radians.
    Outside {
        /// Where the arc begins.
        from: f64,
        /// Where it ends.
        to: f64,
    },
}

/// The values of this many parts of the time of a rate are kept, at most.
const PARTS: u32 = 180;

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
    /// When its first value was there.
    first: Option<Monotonic>,
    not_a_number: bool,
    /// The alerts that may be live.
    raised: bool,
    blind: bool,
    /// When the values of the alert were last told.
    told: Option<Monotonic>,
    /// The last alert: its id, its count, and when it ended.
    last: Option<Last>,
    /// For a rate: the highest (falling) or lowest (rising) value of each part of its time.
    recent: VecDeque<(Monotonic, f64)>,
}

/// What is remembered of the last `limit` alert, so that the next one can be the same.
#[derive(Debug, Clone, Copy)]
struct Last {
    id: AlertId,
    repeats: Repeats,
    /// How far past the last fresh value was.
    excess: f64,
    ended: Option<Monotonic>,
}

/// Every limit that runs, and what is remembered of each.
#[derive(Debug, Default)]
pub struct Monitor {
    watched: BTreeMap<String, Watched>,
    /// What was last told as not watched because it cannot be read.
    unread: Vec<Subject>,
}

/// Whether what is kept for the one rate serves the other.
fn same_count(a: Bound, b: Bound) -> bool {
    matches!(
        (a, b),
        (Bound::Falls { .. }, Bound::Falls { .. }) | (Bound::Rises { .. }, Bound::Rises { .. })
    )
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
            first: None,
            not_a_number: false,
            raised: false,
            blind: false,
            told: None,
            last: None,
            recent: VecDeque::new(),
        }
    }

    /// How far past the limit a value is, in its unit; 0 or less when it is not. `moved` is how
    /// far a rate has moved.
    fn excess(&self, compared: f64, moved: f64) -> f64 {
        match self.limit.bound {
            Bound::Below(limit) => limit - compared,
            Bound::Above(limit) => compared - limit,
            Bound::Falls { by, .. } | Bound::Rises { by, .. } => moved - by,
            Bound::Outside { from, to } => {
                let width = (to - from).rem_euclid(TAU);
                let along = (compared - from).rem_euclid(TAU);
                if along <= width {
                    -along.min(width - along)
                } else {
                    (along - width).min(TAU - along)
                }
            }
        }
    }

    /// Takes up what the list holds of the alert, after a restart.
    fn take_up(&mut self, alerts: &Alerts) {
        let Some(alert) = alerts.get(&identity(LIMIT, &self.limit.name)) else {
            return;
        };
        let Some(repeats) = alert.details.repeats else {
            return;
        };
        let told = |name: &str| {
            let values = &alert.details.values;
            values.iter().find(|(of, _)| of == name).map(|&(_, v)| v)
        };
        let value = told("value").unwrap_or(repeats.worst);
        let compared = if self.limit.magnitude {
            value.abs()
        } else {
            value
        };
        let excess = self.excess(compared, told("change").unwrap_or(0.0));
        self.last = Some(Last {
            id: alert.id,
            repeats,
            excess,
            ended: alert.ended,
        });
    }

    /// How far the value has moved from the furthest the other way within `over`.
    fn moved(&mut self, value: f64, over: Duration, falling: bool, now: Monotonic) -> f64 {
        let further = |a: f64, b: f64| if falling { a.max(b) } else { a.min(b) };
        let part = (over / PARTS).max(Duration::from_secs(1));
        match self.recent.back_mut() {
            Some((since, kept)) if now.since(*since) < part => *kept = further(*kept, value),
            _ => self.recent.push_back((now, value)),
        }
        while self
            .recent
            .front()
            // A part is kept until its last value is that old.
            .is_some_and(|&(since, _)| now.since(since) > over + part)
        {
            self.recent.pop_front();
        }
        let furthest = self.recent.iter().map(|&(_, v)| v).fold(value, further);
        (furthest - value).abs()
    }

    fn end(&mut self, alerts: &mut Alerts, now: Monotonic) {
        if std::mem::take(&mut self.raised) {
            alerts.end(&identity(LIMIT, &self.limit.name), now);
            if let Some(last) = &mut self.last {
                last.ended = Some(now);
                last.repeats.acknowledged_excess = None;
            }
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
        let margin = self.limit.margin;
        let mut values: Values = vec![("value".into(), value)];
        let mut moved_by = 0.0;
        let (past, back) = match self.limit.bound {
            Bound::Below(limit) => {
                values.push(("limit".into(), limit));
                (compared < limit, compared >= limit + margin)
            }
            Bound::Above(limit) => {
                values.push(("limit".into(), limit));
                (compared > limit, compared <= limit - margin)
            }
            Bound::Falls { by, over } | Bound::Rises { by, over } => {
                let falling = matches!(self.limit.bound, Bound::Falls { .. });
                let moved = self.moved(value, over, falling, now);
                moved_by = moved;
                values.extend([("limit".into(), by), ("change".into(), moved)]);
                (moved > by, moved <= by - margin)
            }
            Bound::Outside { from, to } => {
                values.extend([("from".into(), from), ("to".into(), to)]);
                let width = (to - from).rem_euclid(TAU);
                let along = (value - from).rem_euclid(TAU);
                let inside = along <= width;
                (
                    !inside,
                    inside && along >= margin && width - along >= margin,
                )
            }
        };
        let at_once = std::mem::take(&mut self.changed);
        let first = *self.first.get_or_insert(now);
        // Restored and not past it, it is not said again. A rate cannot be judged before there are
        // values from as long as it is taken over.
        let restored = self.raised && alerts.restored(&identity(LIMIT, &self.limit.name));
        let too_early = matches!(self.limit.bound, Bound::Falls { over, .. }
            | Bound::Rises { over, .. } if now.since(first) < over);
        if restored && too_early && !past {
            self.past = None;
            self.back = None;
            return;
        }
        self.past = past.then(|| self.past.unwrap_or(now));
        self.back = back.then(|| self.back.unwrap_or(now));
        let lasted = |since: Option<Monotonic>| {
            since.is_some_and(|since| at_once || now.since(since) >= self.limit.delay)
        };
        // After new numbers, anything that is not past them ends it.
        if self.raised && (lasted(self.back) || at_once && !past) {
            self.end(alerts, now);
        } else if (self.raised || lasted(self.past)) && !(restored && !past && self.back.is_some())
        {
            let excess = self.excess(compared, moved_by);
            let since = self.past.unwrap_or(now);
            self.raise(values, value, excess, since, alerts, now);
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

    /// Says that the value is past the limit: the count, the worst value and, of an acknowledged
    /// alert, whether it got worse.
    fn raise(
        &mut self,
        values: Values,
        value: f64,
        excess: f64,
        since: Monotonic,
        alerts: &mut Alerts,
        now: Monotonic,
    ) {
        let identity = identity(LIMIT, &self.limit.name);
        let listed = alerts.get(&identity);
        let again = listed.is_none_or(|alert| alert.condition == Condition::Ended);
        let acknowledged = listed.is_some_and(|alert| alert.acknowledged.is_some());
        // One that is listed is the same however long ago it ended.
        let before = self.last.filter(|last| {
            listed.is_some()
                || last
                    .ended
                    .is_some_and(|ended| now.since(ended) <= SAME_WITHIN)
        });
        let mut last = before.unwrap_or(Last {
            id: AlertId(0),
            repeats: Repeats {
                times: 1,
                last: since,
                worst: value,
                worst_excess: excess,
                acknowledged_excess: None,
            },
            excess,
            ended: None,
        });
        if again && before.is_some() {
            last.repeats.times = last.repeats.times.saturating_add(1);
            last.repeats.last = since;
        }
        if excess > last.repeats.worst_excess {
            last.repeats.worst_excess = excess;
            last.repeats.worst = value;
        }
        // What the crew last saw, which is what an acknowledgement since then took.
        let seen = last.excess;
        last.excess = excess;
        let mut worse = false;
        let mut news = again;
        if !acknowledged {
            last.repeats.acknowledged_excess = None;
        } else if let Some(taken) = last.repeats.acknowledged_excess {
            worse = excess - taken > self.limit.margin;
            if worse {
                last.repeats.acknowledged_excess = None;
                news = true;
            }
        } else {
            // Taken while back within the margin is taken at the limit.
            let taken = seen.max(0.0);
            worse = excess - taken > self.limit.margin;
            last.repeats.acknowledged_excess = (!worse).then_some(taken);
            news = true;
        }
        if !news && self.told.is_some_and(|told| now.since(told) < VALUES_EVERY) {
            self.last = Some(last);
            return;
        }
        let raise = Raise {
            identity: identity.clone(),
            priority: self.limit.priority,
            details: Details {
                values,
                repeats: Some(last.repeats),
                ..Details::default()
            },
        };
        let put = match before {
            Some(before) => alerts.reopen(before.id, raise, now),
            None => alerts.raise(raise, now),
        };
        let Some(id) = put else {
            return;
        };
        if worse {
            alerts.worsened(&identity, now);
        }
        last.id = id;
        last.ended = None;
        self.last = Some(last);
        self.raised = true;
        self.told = Some(now);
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
                        if !same_count(watched.limit.bound, limit.bound) {
                            watched.recent.clear();
                        }
                        watched.past = None;
                        watched.back = None;
                        watched.changed = true;
                        if let Some(last) = &mut watched.last {
                            last.repeats.acknowledged_excess = None;
                            last.repeats.worst_excess = f64::NEG_INFINITY;
                        }
                    }
                    watched.limit = limit.clone();
                    watched.told = None;
                }
                None => {
                    let mut watched = Watched::new(limit.clone(), now);
                    watched.raised = alerts.restored(&identity(LIMIT, &limit.name));
                    watched.blind = alerts.restored(&identity(BLIND, &limit.name));
                    watched.take_up(alerts);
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
        // A restored alert of a limit that is no longer there is over.
        if !folder {
            let gone: Vec<Identity> = alerts
                .cell()
                .load()
                .iter()
                .map(|alert| &alert.identity)
                .filter(|identity| identity.origin == ORIGIN && alerts.restored(identity))
                .filter(|identity| {
                    let known = matches!(&identity.subject, Subject::Instance(name)
                        if self.watched.contains_key(&**name));
                    !known && !unread.contains(&identity.subject)
                })
                .cloned()
                .collect();
            for identity in gone {
                alerts.end(&identity, now);
            }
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
