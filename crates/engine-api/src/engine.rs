//! A running engine as its client sees it: the live state, the connections and what it has to say.

use std::io;

use crate::{LimitSetting, Output, SignalKServer, Transition, View};

/// A running engine. Dropping the handle that implements it stops an engine in process.
pub trait Engine {
    /// The last published state, read now on the engine's clock.
    fn read(&self) -> View;

    /// Whether this engine replays a log: what it says is not the boat now (SPEC-0238).
    fn is_replay(&self) -> bool;

    /// Every connection that is open, in the order it was opened; a server has one for each of its
    /// places.
    fn connections(&self) -> Vec<Connection>;

    /// What the connection documents say is written to the boat, and what each is doing, in order
    /// of id (SPEC-0188), one for each document in force.
    fn outputs(&self) -> Vec<Output>;

    /// The limits in force, in order of name (SPEC-0110).
    fn limits(&self) -> Vec<LimitSetting>;

    /// What the engine had to say after the notice with this number, the oldest first; all that is
    /// kept, from 0. The engine keeps the last [`KEPT_NOTICES`].
    fn notices(&self, after: u64) -> Vec<Notice>;

    /// What happened to the alerts after the transition with this number, the oldest first; all
    /// that is kept, from 0. The engine keeps the last [`crate::KEPT_TRANSITIONS`]: a client whose
    /// first is not `after + 1` has missed some, and reads the alerts.
    fn alert_transitions(&self, after: u64) -> Vec<Transition>;

    /// Whether every input has ended: each connection is a log, read to its end and taken.
    fn is_finished(&self) -> bool;

    /// Whether the engine has stopped by itself, which is a fault: nothing more is read or ticked.
    /// It then has no connections, and what [`Engine::read`] gives only grows older.
    fn has_failed(&self) -> bool;

    /// The Signal K server that the settings ask for, as they were when the engine started; none
    /// when nothing is to be served (SPEC-0165).
    fn signal_k(&self) -> Option<SignalKServer>;
}

/// The most notices that are kept; the oldest goes first. A wrong document, a lost connection or a
/// long sentence is one each, so this is many times what a boat's 64 connection documents can cause
/// between two reads.
pub const KEPT_NOTICES: usize = 1024;

/// What has happened on one connection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Connection {
    /// The name its sources are called by: the id of its document, with a number for a place of a
    /// server.
    pub name: String,
    /// The last state it reported.
    pub state: Option<LinkState>,
    /// Why it last went down; kept while it is retried, cleared when it is connected again.
    pub down: Option<DownReason>,
    /// Lines read.
    pub lines: u64,
    /// Lines that gave something for the store, or a part of an AIS message.
    pub used: u64,
    /// Lines that were not UTF-8.
    pub not_text: u64,
    /// Lines with a bad tag block, checksum or sentence, or an AIS message that cannot be read.
    pub invalid: u64,
    /// Sentences of a type that is not decoded.
    pub unsupported: u64,
    /// Decoded sentences that fill no path.
    pub no_values: u64,
    /// AIS messages given up because a sentence was missing.
    pub incomplete: u64,
    /// Lines dropped because the engine was slow.
    pub dropped: u64,
    /// Lines whose sentence was longer than the standard allows.
    pub over_standard: u64,
    /// Lines of a sender there was no room for on a shared connection.
    pub crowded: u64,
    /// The values of this connection's sources that were not used (SPEC-0141).
    pub refused: Vec<RefusedValue>,
}

/// How often a source sent a value that its path cannot have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedValue {
    /// The path of the value.
    pub path: String,
    /// The source that sent it.
    pub source: String,
    /// How many reports were refused.
    pub count: u64,
}

/// What a connection is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    /// An open is being tried.
    Connecting,
    /// Open; lines follow.
    Connected,
    /// The speed of a serial port was found.
    Locked(u32),
    /// Every speed was tried without a sentence.
    NoSignal,
    /// Down; it will be opened again unless it was a log.
    Disconnected(DownReason),
    /// A log was read to its end.
    Ended,
}

/// Why a connection went down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownReason {
    /// The open failed.
    OpenFailed(io::ErrorKind),
    /// The other end closed it.
    Closed,
    /// A read failed.
    ReadFailed(io::ErrorKind),
    /// No data for too long.
    Silent,
}

/// One thing the engine has to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// Larger for every notice; the first is 1.
    pub number: u64,
    /// What happened.
    pub event: Event,
}

/// What a [`Notice`] is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Something could not be read, opened or done: a saved setting, a document, a connection, an
    /// action or a recording. The text names it and says why.
    Problem(String),
    /// The recorder could not start, so nothing is recorded; the text says why.
    NotRecording(String),
    /// A connection went down.
    Disconnected {
        /// The name of the connection.
        connection: String,
        /// Why.
        reason: DownReason,
    },
    /// A client changed what is written to a connection (SPEC-0188).
    OutputsChanged {
        /// The id of the connection.
        connection: String,
        /// The client.
        client: String,
    },
    /// A client set or removed a limit (SPEC-0110).
    LimitsChanged {
        /// The name of the limit.
        limit: String,
        /// The client.
        client: String,
    },
    /// A connection sends sentences longer than the standard allows; said once for each.
    OverStandardLength {
        /// The name of the connection.
        connection: String,
    },
    /// A crew member's watch has begun to report (SPEC-0232); said once for each.
    WatchReporting {
        /// The watch's own number.
        watch: u8,
    },
}
