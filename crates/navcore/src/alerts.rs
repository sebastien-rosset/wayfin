//! The alert manager (SPEC-0099): one model and lifecycle for every alert, whatever raises it, and
//! the cautions for a source of data that is replaced or lost.
//!
//! Producers say only what is true: [`Alerts::raise`], [`Alerts::end`] and [`Alerts::unknown`].
//! Acknowledging is a person's, or a client's under the user's policy (ADR-0003). Time is passed in,
//! so a replayed session gives the same alerts.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use crate::store::{ChangeReason, Context, Key, Monotonic, SnapshotCell, SourceChanged, SourceId};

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
    pub keys: BTreeMap<Key, Option<SourceId>>,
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
    cell: AlertsCell,
}

impl Default for Alerts {
    fn default() -> Self {
        Self {
            cell: SnapshotCell::new(Arc::new(Vec::new())),
        }
    }
}

impl Alerts {
    /// Where readers load the alerts.
    pub fn cell(&self) -> AlertsCell {
        self.cell.clone()
    }

    /// A producer says a condition is so. `None` when there is no room for a new alert.
    pub fn raise(&mut self, _raise: Raise, _at: Monotonic) -> Option<AlertId> {
        None
    }

    /// A producer says a condition is over.
    pub fn end(&mut self, _identity: &Identity, _at: Monotonic) {}

    /// A producer says it cannot tell.
    pub fn unknown(&mut self, _identity: &Identity, _at: Monotonic) {}

    /// Acknowledges an alert for a person or a client. Who may is not decided here (#317).
    pub fn acknowledge(
        &mut self,
        _id: AlertId,
        _actor: &str,
        _at: Monotonic,
    ) -> Result<(), NotAcknowledged> {
        Err(NotAcknowledged::NoSuchAlert)
    }

    /// Takes what the store says changed in one tick. `withdrawn` names the sources, by the start of
    /// their names, that a change of connections took away: that is no loss.
    pub fn observe(&mut self, _events: &[SourceChanged], _withdrawn: &[String], _at: Monotonic) {}

    /// The transitions since the last call, in order.
    pub fn drain_transitions(&mut self) -> Vec<Transition> {
        Vec::new()
    }

    /// Alerts that there was no room for.
    pub fn refused(&self) -> u64 {
        0
    }

    /// Transitions dropped because nobody took them.
    pub fn dropped_transitions(&self) -> u64 {
        0
    }
}

#[cfg(test)]
mod tests;
