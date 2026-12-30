//! The alert manager (SPEC-0099): one model and lifecycle for every alert, whatever raises it, and
//! the cautions for a source of data that is replaced or lost. Silencing and escalation are
//! SPEC-0100.
//!
//! Producers say only what is true: [`Alerts::raise`], [`Alerts::end`] and [`Alerts::unknown`].
//! Acknowledging and silencing are a person's, or a client's under the user's policy (ADR-0003).
//! Time is passed in, so a replayed session gives the same alerts.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use crate::beacons;
use crate::store::ChangeReason;
use crate::store::SnapshotCell;
use crate::store::SourceChanged;
use crate::targets::named;
use engine_api::{
    Acknowledgement, Alert, AlertId, Change, Condition, Context, Details, Identity, Key, Monotonic,
    NotAcknowledged, NotSilenced, Origin, Priority, Silence, SourceId, Subject, Transition, Values,
};

/// How many alerts there are at most.
pub const MAX_ALERTS: usize = 256;

/// How many transitions wait to be taken at most.
pub const MAX_TRANSITIONS: usize = 1024;

/// How long a silence lasts when the settings say nothing.
pub const SILENCE: Duration = Duration::from_secs(30);

/// How long a warning of the engine stays unacknowledged before it is an alarm, when the settings
/// say nothing.
pub const ESCALATE_AFTER: Duration = Duration::from_secs(300);

/// The kind of the caution for a source that another one took over from.
pub const SOURCE_REPLACED: &str = "source.replaced";

/// The kind of the caution for a source that nothing replaces.
pub const SOURCE_LOST: &str = "source.lost";

/// The name of the producer of the alerts about actions (SPEC-0101).
pub const ACTIONS: &str = "actions";

/// The kind of the caution that the alerts are not saved (SPEC-0214).
pub const NOT_SAVED: &str = "alerts.not-saved";

/// The producer of the source cautions.
pub const STORE: Origin = Origin::Engine(Cow::Borrowed("store"));

/// The times of the alerts that the user may set (SPEC-0100).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Times {
    /// How long a silence lasts.
    pub silence: Duration,
    /// How long a warning of the engine stays unacknowledged before it is an alarm.
    pub escalate_after: Duration,
}

impl Default for Times {
    fn default() -> Self {
        Self {
            silence: SILENCE,
            escalate_after: ESCALATE_AFTER,
        }
    }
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

/// What the manager keeps about an alert that readers do not need.
#[derive(Debug, Clone, Copy)]
struct Timing {
    /// The priority the producer last gave; `None` for a restored alert that it has not said again.
    given: Option<Priority>,
    /// Since when the alert has had its priority, counting a return as new.
    since: Monotonic,
}

/// The alerts, as readers see them, in the order they were raised.
pub type AlertsCell = SnapshotCell<Vec<Alert>>;

/// How many alerts there was no room for, as readers see it.
pub type RefusedCell = SnapshotCell<u64>;

/// The alert manager.
#[derive(Debug)]
pub struct Alerts {
    /// In the order they were raised.
    list: Vec<Alert>,
    /// One for each alert, by its id.
    timing: BTreeMap<AlertId, Timing>,
    last_id: u64,
    sequence: u64,
    transitions: VecDeque<Transition>,
    refused: u64,
    refused_cell: RefusedCell,
    times: Times,
    dropped_transitions: u64,
    cell: AlertsCell,
    /// Whether the list changed since it was published.
    dirty: bool,
    /// The restored alerts that no producer has spoken of.
    restored: BTreeSet<AlertId>,
    /// When they were restored.
    restored_at: Monotonic,
}

impl Default for Alerts {
    fn default() -> Self {
        Self {
            list: Vec::new(),
            timing: BTreeMap::new(),
            last_id: 0,
            sequence: 0,
            transitions: VecDeque::new(),
            refused: 0,
            refused_cell: SnapshotCell::new(Arc::new(0)),
            times: Times::default(),
            dropped_transitions: 0,
            cell: SnapshotCell::new(Arc::new(Vec::new())),
            dirty: false,
            restored: BTreeSet::new(),
            restored_at: Monotonic::ZERO,
        }
    }
}

impl Alerts {
    /// Takes the times in force. A silence that has begun keeps its end.
    pub fn set_times(&mut self, times: Times) {
        self.times = times;
    }

    /// Where readers load the alerts.
    pub fn cell(&self) -> AlertsCell {
        self.cell.clone()
    }

    /// Puts back the alerts that were saved, before any producer speaks (SPEC-0214). `last_id` is
    /// the last id that was ever given. A condition that was active is unknown until its producer
    /// says it again, except for one that was raised by hand, which no input can tell of.
    pub fn restore(&mut self, saved: Vec<Alert>, last_id: u64, now: Monotonic) {
        self.restored_at = now;
        self.last_id = self.last_id.max(last_id);
        for mut alert in saved.into_iter().take(MAX_ALERTS) {
            if self
                .list
                .iter()
                .any(|a| a.id == alert.id || a.identity == alert.identity)
            {
                continue;
            }
            self.last_id = self.last_id.max(alert.id.0);
            alert.silence = None;
            let ended = alert.condition == Condition::Ended;
            let waits = !ended && !beacons::is_by_hand(&alert.identity);
            let lost = waits && alert.condition == Condition::Active;
            if waits {
                alert.condition = Condition::Unknown;
                self.restored.insert(alert.id);
            }
            if lost {
                alert.changed = now;
            }
            self.timing.insert(
                alert.id,
                Timing {
                    given: None,
                    since: now,
                },
            );
            self.list.push(alert);
            self.dirty = true;
            if lost {
                self.record(Change::Unknown, self.list.len() - 1);
            }
        }
        self.publish();
    }

    /// Whether the alert of this identity was restored and its producer has not spoken of it since.
    pub fn restored(&self, identity: &Identity) -> bool {
        self.find(identity)
            .and_then(|index| self.list.get(index))
            .is_some_and(|alert| self.restored.contains(&alert.id))
    }

    /// When the saved alerts were put back.
    pub fn restored_at(&self) -> Monotonic {
        self.restored_at
    }

    /// The last id that was given to an alert.
    pub fn last_id(&self) -> u64 {
        self.last_id
    }

    /// A producer says a condition is so: a new alert, or news of the live one with the same
    /// identity. `None` when there is no room for a new alert.
    pub fn raise(&mut self, raise: Raise, at: Monotonic) -> Option<AlertId> {
        let id = self.put(raise, at);
        self.publish();
        id
    }

    /// The alert of this identity, when there is one.
    pub(crate) fn get(&self, identity: &Identity) -> Option<&Alert> {
        self.list.get(self.find(identity)?)
    }

    /// Raises an alert that was taken off the list as the one it was, under `id`: it has returned
    /// (SPEC-0110). With a live alert of the identity, or an id that was never given, this is
    /// [`Alerts::raise`].
    pub(crate) fn reopen(&mut self, id: AlertId, raise: Raise, at: Monotonic) -> Option<AlertId> {
        let taken = self.list.iter().any(|a| a.id == id);
        let new = self.find(&raise.identity).is_none() && !taken && id.0 <= self.last_id;
        let put = if new {
            self.add(id, Change::Returned, raise, at)
        } else {
            self.put(raise, at)
        };
        self.publish();
        put
    }

    /// The producer says that an acknowledged condition got worse than what was taken: the alert is
    /// to be acknowledged again.
    pub(crate) fn worsened(&mut self, identity: &Identity, at: Monotonic) {
        let found = self.find(identity);
        if let Some(index) = found
            && let Some(alert) = self.list.get_mut(index)
            && alert.acknowledged.take().is_some()
        {
            alert.changed = at;
            self.record(Change::Worsened, index);
        }
        self.publish();
    }

    /// What the condition of the alert of this identity is, when there is one.
    pub(crate) fn condition(&self, identity: &Identity) -> Option<Condition> {
        let index = self.find(identity)?;
        self.list.get(index).map(|alert| alert.condition)
    }

    /// A producer says a condition is over.
    pub fn end(&mut self, identity: &Identity, at: Monotonic) {
        if let Some(index) = self.find(identity) {
            self.end_at(index, at);
        }
        self.publish();
    }

    /// A client says a condition is over, where only a person knows: the alert keeps who did.
    pub fn end_by(&mut self, identity: &Identity, actor: &str, at: Monotonic) {
        if let Some(index) = self.find(identity)
            && let Some(alert) = self.list.get_mut(index)
        {
            alert.details.by = Some(actor.to_owned());
        }
        self.end(identity, at);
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
        alert.silence = None;
        alert.changed = at;
        let ended = alert.condition == Condition::Ended;
        self.record(Change::Acknowledged, index);
        if ended {
            self.remove(index);
        }
        self.publish();
        Ok(())
    }

    /// Quietens an alert for [`Times::silence`], for a person or a client. It stays to be acknowledged.
    /// Who may is not decided here (#317).
    pub fn silence(&mut self, id: AlertId, actor: &str, at: Monotonic) -> Result<(), NotSilenced> {
        let Some((index, alert)) = self.list.iter_mut().enumerate().find(|(_, a)| a.id == id)
        else {
            return Err(NotSilenced::NoSuchAlert);
        };
        if alert.condition == Condition::Ended {
            return Err(NotSilenced::Ended);
        }
        if alert.acknowledged.is_some() {
            return Err(NotSilenced::Acknowledged);
        }
        alert.silence = Some(Silence {
            actor: actor.to_owned(),
            at,
            until: at.plus(self.times.silence),
        });
        alert.changed = at;
        self.record(Change::Silenced, index);
        self.publish();
        Ok(())
    }

    /// Does what is due: ends the silences whose time is up, and makes an alarm of each warning of
    /// the engine that nobody acknowledged in [`Times::escalate_after`].
    pub fn tick(&mut self, now: Monotonic) {
        for index in 0..self.list.len() {
            let Some(alert) = self.list.get(index) else {
                continue;
            };
            let silence_over = alert.silence.as_ref().is_some_and(|s| now >= s.until);
            let overdue = alert.priority == Priority::Warning
                && alert.condition != Condition::Ended
                && alert.acknowledged.is_none()
                // The alerts about actions keep their priority: as an alarm, one that says that alarms
                // cannot be delivered would leave the rules that still deliver (SPEC-0101).
                && matches!(alert.identity.origin, Origin::Engine(ref name) if name != ACTIONS)
                && self
                    .timing
                    .get(&alert.id)
                    .is_some_and(|t| now >= t.since.plus(self.times.escalate_after));
            if silence_over {
                self.end_silence(index, now);
            }
            if overdue {
                self.escalate(index, Priority::Alarm, now);
                self.record(Change::Escalated, index);
            }
        }
        self.publish();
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
        // A source that has recovered every value of its caution, whether or not it is selected.
        let recovered = |name: &str, key: &Key| {
            own().any(|event| {
                event.reason == ChangeReason::Recovered
                    && event.key == *key
                    && event
                        .from
                        .as_ref()
                        .is_some_and(|from| from.as_str() == name)
            })
        };
        self.end_where(at, |name, keys| {
            !keys.is_empty() && keys.keys().all(|key| recovered(name, key))
        });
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

    /// Where readers load [`Alerts::refused`].
    pub fn refused_cell(&self) -> RefusedCell {
        self.refused_cell.clone()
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
            }
            .into(),
            subject: Subject::Source(source.as_str().into()),
            origin: STORE,
        };
        // A later loss adds to what is live. One that returns names only what is lost now.
        if let Some(index) = self.find(&identity)
            && let Some(alert) = self.list.get_mut(index)
            && alert.condition != Condition::Ended
        {
            // What was acknowledged did not include a value that is new here.
            let new = keys.keys().any(|key| !alert.details.keys.contains_key(key));
            for (key, to) in &alert.details.keys {
                keys.entry(key.clone()).or_insert_with(|| to.clone());
            }
            if new {
                alert.acknowledged = None;
                self.end_silence(index, at);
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
            return Some(self.put_again(index, raise, at));
        }
        let id = AlertId(self.last_id.saturating_add(1));
        self.add(id, Change::Raised, raise, at)
    }

    /// Adds an alert that is not on the list.
    fn add(&mut self, id: AlertId, change: Change, raise: Raise, at: Monotonic) -> Option<AlertId> {
        if self.list.len() >= MAX_ALERTS && !self.make_room(raise.priority) {
            self.refused = self.refused.saturating_add(1);
            self.refused_cell.store(Arc::new(self.refused));
            return None;
        }
        self.last_id = self.last_id.max(id.0);
        self.timing.insert(
            id,
            Timing {
                given: Some(raise.priority),
                since: at,
            },
        );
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
            silence: None,
            escalated: None,
        });
        self.record(change, self.list.len() - 1);
        Some(id)
    }

    /// News of the alert at `index`.
    fn put_again(&mut self, index: usize, raise: Raise, at: Monotonic) -> AlertId {
        let Some(alert) = self.list.get_mut(index) else {
            return AlertId(self.last_id);
        };
        let id = alert.id;
        self.restored.remove(&id);
        let returned = alert.condition == Condition::Ended;
        let timing = self.timing.entry(id).or_insert(Timing {
            given: Some(alert.priority),
            since: at,
        });
        let given = timing.given.replace(raise.priority);
        // The priority follows the producer only when the producer changes its mind, so that an
        // escalation by time holds. The most urgent is the smallest.
        let priority = match given {
            _ if returned => raise.priority,
            Some(given) if raise.priority != given => raise.priority,
            Some(_) => alert.priority,
            // Said for the first time since the restart: an escalation that had happened holds.
            None if alert.escalated.is_some() => alert.priority.min(raise.priority),
            None => raise.priority,
        };
        let up = !returned && priority < alert.priority;
        let same = alert.condition == Condition::Active
            && alert.priority == priority
            && alert.details == raise.details;
        if same {
            return id;
        }
        if returned || alert.priority != priority {
            timing.since = at;
        }
        if returned {
            alert.escalated = None;
        }
        alert.condition = Condition::Active;
        alert.details = raise.details;
        alert.changed = at;
        alert.ended = None;
        if up {
            self.escalate(index, priority, at);
        } else {
            alert.priority = priority;
        }
        let change = if returned {
            Change::Returned
        } else if up {
            Change::Escalated
        } else {
            Change::Updated
        };
        self.record(change, index);
        id
    }

    /// Raises the priority of the alert at `index`, which is then to be acknowledged again. The
    /// caller records the escalation.
    fn escalate(&mut self, index: usize, priority: Priority, at: Monotonic) {
        self.end_silence(index, at);
        let Some(alert) = self.list.get_mut(index) else {
            return;
        };
        alert.priority = priority;
        alert.escalated = Some(at);
        alert.acknowledged = None;
        alert.changed = at;
    }

    /// Ends the silence of the alert at `index`, if it has one, before anything else ends it.
    fn end_silence(&mut self, index: usize, at: Monotonic) {
        let Some(alert) = self.list.get_mut(index) else {
            return;
        };
        if alert.silence.take().is_some() {
            alert.changed = at;
            self.record(Change::SilenceEnded, index);
        }
    }

    /// Removes the oldest ended alert, else the oldest acknowledged caution, else the one that is
    /// least urgent of those less urgent than `wanted`: an acknowledged one first, then the oldest.
    /// Says whether it did.
    fn make_room(&mut self, wanted: Priority) -> bool {
        let goes = self
            .list
            .iter()
            .position(|a| a.condition == Condition::Ended)
            .or_else(|| {
                self.list
                    .iter()
                    .position(|a| a.priority == Priority::Caution && a.acknowledged.is_some())
            })
            .or_else(|| {
                // The most urgent is the smallest, so the least urgent comes first reversed.
                self.list
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.priority > wanted)
                    .min_by_key(|(_, a)| (Reverse(a.priority), a.acknowledged.is_none()))
                    .map(|(index, _)| index)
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
        self.restored.remove(&alert.id);
        alert.condition = Condition::Ended;
        alert.ended = Some(at);
        alert.silence = None;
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
            let alert = self.list.remove(index);
            self.timing.remove(&alert.id);
            self.restored.remove(&alert.id);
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
