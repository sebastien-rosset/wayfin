//! Alerts (SPEC-0099, SPEC-0100): what a client reads of one, and how it takes one (SPEC-0104).

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

use geodesy::Position;

use crate::{
    AnchorRefused, AnchorSector, AnchorSuggestion, CoursePoint, CourseRefused, Id, Key, Monotonic,
    NotEnded, NotRaised, Placed, SourceId,
};

/// The stable code of a condition.
pub type AlertKind = Cow<'static, str>;

/// The most transitions that are kept for a client to ask for; the oldest goes first. The manager
/// makes at most a few for each of its 256 alerts at once, so this is several times that.
pub const KEPT_TRANSITIONS: usize = 1024;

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
    Engine(Cow<'static, str>),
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
    pub kind: AlertKind,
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

/// How often the value of a limit has gone past it (SPEC-0110).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Repeats {
    /// The times it has gone past: at least 1. It goes past again only after it has been back by
    /// the margin.
    pub times: u32,
    /// When it last did.
    pub last: Monotonic,
    /// The value that was furthest past, in SI units.
    pub worst: f64,
    /// How far past the limit that was, in SI units.
    pub worst_excess: f64,
    /// How far past the limit the value was when the alert was acknowledged, while it is.
    pub acknowledged_excess: Option<f64>,
}

/// What a client needs to word an alert.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Details {
    /// Named values in SI units.
    pub values: Vec<(Cow<'static, str>, f64)>,
    /// The client that raised or ended it by hand (SPEC-0114).
    pub by: Option<String>,
    /// Where it is.
    pub position: Option<geodesy::Position>,
    /// The text that the sender sent.
    pub text: Option<String>,
    /// For a source caution: the values concerned, each with the source that took over, if any.
    pub keys: Values,
    /// The received DSC call (SPEC-0109).
    pub call: Option<Box<crate::Call>>,
    /// For a limit: how often it has gone past.
    pub repeats: Option<Repeats>,
}

/// Who acknowledged an alert, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Acknowledgement {
    /// The person or client.
    pub actor: String,
    /// When.
    pub at: Monotonic,
}

/// Who quietened an alert, when, and until when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Silence {
    /// The person or client.
    pub actor: String,
    /// When.
    pub at: Monotonic,
    /// When it sounds again.
    pub until: Monotonic,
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
    /// While it is quietened.
    pub silence: Option<Silence>,
    /// When its priority last went up while it was live.
    pub escalated: Option<Monotonic>,
}

/// What happened to an alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// It is new.
    Raised,
    /// Its details, priority or condition changed.
    Updated,
    /// Someone quietened it.
    Silenced,
    /// It sounds again: the time was up, or something new happened.
    SilenceEnded,
    /// Its priority went up, and it is to be acknowledged again.
    Escalated,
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
    /// It got worse than when it was acknowledged, and is to be acknowledged again (SPEC-0110).
    Worsened,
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

/// Why an acknowledgement did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotAcknowledged {
    /// There is no such alert.
    NoSuchAlert,
    /// It was acknowledged before.
    Already,
    /// The engine no longer runs.
    EngineStopped,
}

/// Why a silence did nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotSilenced {
    /// There is no such alert.
    NoSuchAlert,
    /// It is acknowledged, so it makes no noise.
    Acknowledged,
    /// Its condition ended.
    Ended,
    /// The engine no longer runs.
    EngineStopped,
}

/// The operations of the *safety* group (ADR-0003): taking an alert and keeping watch. It is
/// not part of [`crate::Engine`]: whoever starts an engine gives one to a client that it names, and
/// that name is recorded as who took the alert. A client without it cannot.
pub trait Safety {
    /// Acknowledges an alert. Returns when the engine has done it or refused.
    ///
    /// # Errors
    ///
    /// Why nothing was done.
    fn acknowledge(&self, id: AlertId) -> Result<(), NotAcknowledged>;

    /// Quietens an alert for a short time. Returns when the engine has done it or refused.
    ///
    /// # Errors
    ///
    /// Why nothing was done.
    fn silence(&self, id: AlertId) -> Result<(), NotSilenced>;

    /// The man overboard button (SPEC-0114): an emergency at where the boat is now.
    ///
    /// # Errors
    ///
    /// Why nothing was raised.
    fn raise_mob(&self) -> Result<(), NotRaised>;

    /// Ends an alert that only a person can close.
    ///
    /// # Errors
    ///
    /// Why nothing was ended.
    fn end_alert(&self, id: AlertId) -> Result<(), NotEnded>;

    /// Sets the anchor watch (SPEC-0106): the anchor at `anchor`, or where the boat is now.
    ///
    /// # Errors
    ///
    /// Why nothing was done.
    fn set_anchor(&self, anchor: Option<Position>, radius: f64) -> Result<Placed, AnchorRefused>;

    /// Changes the radius of the watch that is on, and leaves the anchor where it is.
    ///
    /// # Errors
    ///
    /// Why nothing was done.
    fn set_anchor_radius(&self, radius: f64) -> Result<(), AnchorRefused>;

    /// Holds the watch to a sector, or to the whole circle again (SPEC-0347).
    ///
    /// # Errors
    ///
    /// Why nothing was done.
    fn set_anchor_sector(&self, sector: Option<AnchorSector>) -> Result<(), AnchorRefused>;

    /// The radius that the rode out and the water suggest (SPEC-0347). Nothing is changed.
    /// `depth` is taken from the instruments where none is given.
    ///
    /// # Errors
    ///
    /// Why nothing is suggested.
    fn suggest_anchor_radius(
        &self,
        rode: f64,
        depth: Option<f64>,
    ) -> Result<AnchorSuggestion, AnchorRefused>;

    /// Stops the watch.
    ///
    /// # Errors
    ///
    /// Why nothing was done.
    fn stop_anchor(&self) -> Result<(), AnchorRefused>;

    /// Goes to a point, from where the boat is (SPEC-0143).
    ///
    /// # Errors
    ///
    /// Why nothing was done.
    fn go_to(&self, to: CoursePoint) -> Result<(), CourseRefused>;

    /// Follows the saved route, to the point `first` counted from 0 in the order followed.
    ///
    /// # Errors
    ///
    /// Why nothing was done.
    fn follow(&self, route: &Id, reversed: bool, first: usize) -> Result<(), CourseRefused>;

    /// Goes to the next point of the route.
    ///
    /// # Errors
    ///
    /// Why nothing was done.
    fn next_point(&self) -> Result<(), CourseRefused>;

    /// Goes back to the point before.
    ///
    /// # Errors
    ///
    /// Why nothing was done.
    fn previous_point(&self) -> Result<(), CourseRefused>;

    /// Takes the changes of the saved route into the one that is followed.
    ///
    /// # Errors
    ///
    /// Why nothing was done.
    fn apply_route_changes(&self) -> Result<(), CourseRefused>;

    /// Ends the active course.
    ///
    /// # Errors
    ///
    /// Why nothing was done.
    fn stop_course(&self) -> Result<(), CourseRefused>;
}
