//! The alert manager (SPEC-0099): one model and lifecycle for every alert, whatever raises it, and
//! the cautions for a source of data that is replaced or lost.
//!
//! Producers say only what is true: [`Alerts::raise`], [`Alerts::end`] and [`Alerts::unknown`].
//! Acknowledging is a person's, or a client's under the user's policy (ADR-0003). Time is passed in,
//! so a replayed session gives the same alerts.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use crate::store::{ChangeReason, Context, Key, Monotonic, SnapshotCell, SourceChanged, SourceId};
use crate::targets::named;

/// How many alerts there are at most.
pub const MAX_ALERTS: usize = 256;

/// How many transitions wait to be taken at most.
pub const MAX_TRANSITIONS: usize = 1024;

/// The stable code of a condition.
pub type Kind = &'static str;

/// The kind of the caution for a source that another one took over from.
pub const SOURCE_REPLACED: Kind = "source.replaced";

/// The kind of the caution for a source that nothing replaces.
pub const SOURCE_LOST: Kind = "source.lost";

/// The producer of the source cautions.
pub const STORE: Origin = Origin::Engine("store");

/// What an alert is about.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Subject {
    /// This vessel.
    OwnVessel,
    /// A source of data, by name.
    Source(Arc<str>),
    /// Another station, by MMSI.
    Target(u32),
    /// A device or an engine instance.
    Instance(Arc<str>),
    /// An output of the engine.
    Output(Arc<str>),
}

/// Who raised it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    /// A producer in the engine.
    Engine(&'static str),
    /// A device, with its own identifier for the alert.
    Device {
        /// The device.
        source: Arc<str>,
        /// Its identifier.
        id: u32,
    },
}

/// What makes two reports the same alert.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Identity {
    /// The condition.
    pub kind: Kind,
    /// What it is about.
    pub subject: Subject,
    /// Who raised it.
    pub origin: Origin,
}

/// How urgent an alert is, the most urgent first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    /// Danger to life or the vessel now.
    Emergency,
    /// Needs action at once.
    Alarm,
    /// Needs attention soon.
    Warning,
    /// To be aware of.
    Caution,
}

/// Whether what the alert is about is still so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    /// It is.
    Active,
    /// It is not any more.
    Ended,
    /// The producer cannot tell: its input is stale or lost.
    Unknown,
}

/// Values of the own vessel, each with the source that took over, if any.
pub type Values = BTreeMap<Key, Option<SourceId>>;

/// What a client needs to word an alert.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Details {
    /// Named values in SI units.
    pub values: Vec<(&'static str, f64)>,
    /// Where it is.
    pub position: Option<geodesy::Position>,
    /// The text that the sender sent.
    pub text: Option<String>,
    /// For a source caution: the values concerned, each with the source that took over, if any.
    pub keys: Values,
}

/// Who acknowledged an alert, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Acknowledgement {
    /// The person or client.
    pub actor: String,
    /// When.
    pub at: Monotonic,
}

/// The name of an alert for as long as it lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AlertId(pub u64);

/// One alert.
#[derive(Debug, Clone, PartialEq)]
pub struct Alert {
    /// Its name.
    pub id: AlertId,
    /// Kind, subject and origin.
    pub identity: Identity,
    /// How urgent.
    pub priority: Priority,
    /// Whether it is still so.
    pub condition: Condition,
    /// What a client words it from.
    pub details: Details,
    /// When it was raised.
    pub raised: Monotonic,
    /// When anything about it last changed.
    pub changed: Monotonic,
    /// When its condition ended.
    pub ended: Option<Monotonic>,
    /// By whom and when, if it was.
    pub acknowledged: Option<Acknowledgement>,
}

/// What happened to an alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// It is new.
    Raised,
    /// Its details, priority or condition changed.
    Updated,
    /// Someone acknowledged it.
    Acknowledged,
    /// Its producer cannot tell any more.
    Unknown,
    /// Its condition ended.
    Ended,
    /// Its condition came back before anyone acknowledged it.
    Returned,
    /// It is gone.
    Removed,
}

/// One change, with the alert as it then was.
#[derive(Debug, Clone, PartialEq)]
pub struct Transition {
    /// Larger for every transition.
    pub sequence: u64,
    /// What happened.
    pub change: Change,
    /// The alert after it.
    pub alert: Alert,
}

/// What a producer says is so.
#[derive(Debug, Clone, PartialEq)]
pub struct Raise {
    /// Kind, subject and origin.
    pub identity: Identity,
    /// How urgent.
    pub priority: Priority,
    /// What a client words it from.
    pub details: Details,
}

/// Why an acknowledgement did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotAcknowledged {
    /// There is no such alert.
    NoSuchAlert,
    /// It was acknowledged before.
    Already,
}

/// The alerts, as readers see them, in the order they were raised.
pub type AlertsCell = SnapshotCell<Vec<Alert>>;

/// The alert manager.
#[derive(Debug)]
pub struct Alerts {
    /// In the order they were raised.
    list: Vec<Alert>,
    last_id: u64,
    sequence: u64,
    transitions: VecDeque<Transition>,
    refused: u64,
    dropped_transitions: u64,
    cell: AlertsCell,
    /// Whether the list changed since it was published.
    dirty: bool,
}

impl Default for Alerts {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            last_id: 0,
            sequence: 0,
            transitions: VecDeque::new(),
            refused: 0,
            dropped_transitions: 0,
            cell: SnapshotCell::new(Arc::new(Vec::new())),
            dirty: false,
        }
    }
}

impl Alerts {
    /// Where readers load the alerts.
    pub fn cell(&self) -> AlertsCell {
        self.cell.clone()
    }

    /// A producer says a condition is so: a new alert, or news of the live one with the same
    /// identity. `None` when there is no room for a new alert.
    pub fn raise(&mut self, raise: Raise, at: Monotonic) -> Option<AlertId> {
        let id = self.put(raise, at);
        self.publish();
        id
    }

    /// A producer says a condition is over.
    pub fn end(&mut self, identity: &Identity, at: Monotonic) {
        if let Some(index) = self.find(identity) {
            self.end_at(index, at);
        }
        self.publish();
    }

    /// A producer says it cannot tell. What has ended stays ended.
    pub fn unknown(&mut self, identity: &Identity, at: Monotonic) {
        if let Some(index) = self.find(identity)
            && let Some(alert) = self.list.get_mut(index)
            && alert.condition == Condition::Active
        {
            alert.condition = Condition::Unknown;
            alert.changed = at;
            self.record(Change::Unknown, index);
        }
        self.publish();
    }

    /// Acknowledges an alert for a person or a client. Who may is not decided here (#317).
    pub fn acknowledge(
        &mut self,
        id: AlertId,
        actor: &str,
        at: Monotonic,
    ) -> Result<(), NotAcknowledged> {
        let Some((index, alert)) = self.list.iter_mut().enumerate().find(|(_, a)| a.id == id)
        else {
            return Err(NotAcknowledged::NoSuchAlert);
        };
        if alert.acknowledged.is_some() {
            return Err(NotAcknowledged::Already);
        }
        alert.acknowledged = Some(Acknowledgement {
            actor: actor.to_owned(),
            at,
        });
        alert.changed = at;
        let ended = alert.condition == Condition::Ended;
        self.record(Change::Acknowledged, index);
        if ended {
            self.remove(index);
        }
        self.publish();
        Ok(())
    }

    /// Takes what the store says changed in one tick. `withdrawn` names, by the start of their
    /// names, the sources that a change of connections took away: that is no loss.
    ///
    /// A source that the store moved away from because it had nothing to give gets one caution for
    /// all its values of the tick. The values that only follow the position (`Followed`) raise
    /// nothing, and are named in the caution of their source if the tick raises one.
    pub fn observe(&mut self, events: &[SourceChanged], withdrawn: &[String], at: Monotonic) {
        let own = || {
            events
                .iter()
                .filter(|event| event.key.context == Context::SelfVessel)
        };

        // What came back, and what was taken away.
        for event in own() {
            if let Some(to) = &event.to {
                self.end_where(at, |name, keys| {
                    name == to.as_str() && keys.contains_key(&event.key)
                });
            }
        }
        if !withdrawn.is_empty() {
            self.end_where(at, |name, _| named(&SourceId::new(name), withdrawn));
        }

        self.follow(events, at);

        // What was lost, by source, in the order of the events.
        let mut losses: Vec<(&SourceId, Values)> = Vec::new();
        for event in own() {
            let Some(from) = &event.from else { continue };
            let lost = matches!(
                event.reason,
                ChangeReason::Timeout | ChangeReason::NoValidData
            );
            if !lost || from.as_str().starts_with(DERIVED) || named(from, withdrawn) {
                continue;
            }
            let value = (event.key.clone(), event.to.clone());
            match losses.iter_mut().find(|(source, _)| *source == from) {
                Some((_, keys)) => keys.extend([value]),
                None => losses.push((from, BTreeMap::from([value]))),
            }
        }
        for event in own().filter(|event| event.reason == ChangeReason::Followed) {
            let Some(from) = &event.from else { continue };
            if let Some((_, keys)) = losses.iter_mut().find(|(source, _)| *source == from) {
                keys.insert(event.key.clone(), event.to.clone());
            }
        }

        for (source, keys) in losses {
            self.lose(source, keys, at);
        }
        self.publish();
    }

    /// The transitions since the last call, in order.
    pub fn drain_transitions(&mut self) -> Vec<Transition> {
        std::mem::take(&mut self.transitions).into()
    }

    /// Alerts that there was no room for.
    pub fn refused(&self) -> u64 {
        self.refused
    }

    /// Transitions dropped because nobody took them.
    pub fn dropped_transitions(&self) -> u64 {
        self.dropped_transitions
    }

    /// Keeps the source that serves each value of a live source caution current.
    fn follow(&mut self, events: &[SourceChanged], at: Monotonic) {
        for index in 0..self.list.len() {
            let Some(alert) = self.list.get_mut(index) else {
                continue;
            };
            if alert.identity.origin != STORE || alert.condition == Condition::Ended {
                continue;
            }
            let mut moved = false;
            for event in events {
                if let Some(to) = alert.details.keys.get_mut(&event.key)
                    && *to != event.to
                {
                    to.clone_from(&event.to);
                    moved = true;
                }
            }
            if moved {
                alert.changed = at;
                self.record(Change::Updated, index);
            }
        }
    }

    /// Raises the caution for what one source stopped giving in one tick, or adds to it. It is
    /// `source.lost` if any of those values has nothing in its place.
    fn lose(&mut self, source: &SourceId, mut keys: Values, at: Monotonic) {
        let identity = Identity {
            kind: if keys.values().any(Option::is_none) {
                SOURCE_LOST
            } else {
                SOURCE_REPLACED
            },
            subject: Subject::Source(source.as_str().into()),
            origin: STORE,
        };
        // A later loss adds to what is live. One that returns names only what is lost now.
        if let Some(index) = self.find(&identity)
            && let Some(alert) = self.list.get_mut(index)
            && alert.condition != Condition::Ended
        {
            // What was acknowledged did not include a value that is new here.
            if keys.keys().any(|key| !alert.details.keys.contains_key(key)) {
                alert.acknowledged = None;
            }
            for (key, to) in &alert.details.keys {
                keys.entry(key.clone()).or_insert_with(|| to.clone());
            }
        }
        self.put(
            Raise {
                identity,
                priority: Priority::Caution,
                details: Details {
                    keys,
                    ..Details::default()
                },
            },
            at,
        );
    }

    fn find(&self, identity: &Identity) -> Option<usize> {
        self.list.iter().position(|a| a.identity == *identity)
    }

    /// [`Alerts::raise`], not yet published.
    fn put(&mut self, raise: Raise, at: Monotonic) -> Option<AlertId> {
        if let Some(index) = self.find(&raise.identity) {
            let alert = self.list.get_mut(index)?;
            let id = alert.id;
            let same = alert.condition == Condition::Active
                && alert.priority == raise.priority
                && alert.details == raise.details;
            if !same {
                let change = if alert.condition == Condition::Ended {
                    Change::Returned
                } else {
                    Change::Updated
                };
                alert.condition = Condition::Active;
                alert.priority = raise.priority;
                alert.details = raise.details;
                alert.changed = at;
                alert.ended = None;
                self.record(change, index);
            }
            return Some(id);
        }
        if self.list.len() >= MAX_ALERTS && !self.make_room() {
            self.refused = self.refused.saturating_add(1);
            return None;
        }
        self.last_id = self.last_id.saturating_add(1);
        let id = AlertId(self.last_id);
        self.list.push(Alert {
            id,
            identity: raise.identity,
            priority: raise.priority,
            condition: Condition::Active,
            details: raise.details,
            raised: at,
            changed: at,
            ended: None,
            acknowledged: None,
        });
        self.record(Change::Raised, self.list.len() - 1);
        Some(id)
    }

    /// Removes the oldest ended alert, else the oldest acknowledged caution. Says whether it did.
    fn make_room(&mut self) -> bool {
        let goes = self
            .list
            .iter()
            .position(|a| a.condition == Condition::Ended)
            .or_else(|| {
                self.list
                    .iter()
                    .position(|a| a.priority == Priority::Caution && a.acknowledged.is_some())
            });
        if let Some(index) = goes {
            self.remove(index);
        }
        goes.is_some()
    }

    /// Ends the source cautions that `over` says are over.
    fn end_where(&mut self, at: Monotonic, over: impl Fn(&str, &Values) -> bool) {
        // From the last, so that a removal moves none that is still to be looked at.
        for index in (0..self.list.len()).rev() {
            let is_over = self.list.get(index).is_some_and(|alert| {
                alert.identity.origin == STORE
                    && matches!(&alert.identity.subject,
                        Subject::Source(name) if over(name, &alert.details.keys))
            });
            if is_over {
                self.end_at(index, at);
            }
        }
    }

    fn end_at(&mut self, index: usize, at: Monotonic) {
        let Some(alert) = self.list.get_mut(index) else {
            return;
        };
        if alert.condition == Condition::Ended {
            return;
        }
        alert.condition = Condition::Ended;
        alert.ended = Some(at);
        alert.changed = at;
        let acknowledged = alert.acknowledged.is_some();
        self.record(Change::Ended, index);
        if acknowledged {
            self.remove(index);
        }
    }

    fn remove(&mut self, index: usize) {
        self.record(Change::Removed, index);
        if index < self.list.len() {
            self.list.remove(index);
        }
    }

    /// Records what happened to the alert at `index`.
    fn record(&mut self, change: Change, index: usize) {
        let Some(alert) = self.list.get(index) else {
            return;
        };
        self.sequence = self.sequence.saturating_add(1);
        self.dirty = true;
        if self.transitions.len() >= MAX_TRANSITIONS {
            self.transitions.pop_front();
            self.dropped_transitions = self.dropped_transitions.saturating_add(1);
        }
        self.transitions.push_back(Transition {
            sequence: self.sequence,
            change,
            alert: alert.clone(),
        });
    }

    fn publish(&mut self) {
        if std::mem::take(&mut self.dirty) {
            self.cell.store(Arc::new(self.list.clone()));
        }
    }
}

/// How the names of computed sources start: their inputs raise their own cautions.
const DERIVED: &str = "derived:";

#[cfg(test)]
mod tests;
