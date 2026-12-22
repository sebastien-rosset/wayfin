//! Connections to the data store (SPEC-0051): the threads of `transport`, the lines they read, and the
//! store they fill.

pub mod settings;

use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use navcore::store::{Monotonic, SnapshotCell, Store};
use transport::{Event, Handle, State};

use settings::Connection;

/// The longest the loop waits before it ticks the store.
pub const TICK: Duration = Duration::from_millis(50);

/// What has happened on one connection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// The last state its thread reported.
    pub state: Option<State>,
    /// Lines read.
    pub lines: u64,
    /// Lines that gave entries for the store.
    pub used: u64,
    /// Lines that were not UTF-8.
    pub not_text: u64,
    /// Lines with a bad tag block, checksum or sentence.
    pub invalid: u64,
    /// Sentences of a type that is not decoded.
    pub unsupported: u64,
    /// Decoded sentences that fill no path.
    pub no_values: u64,
}

/// The part of the loop with no I/O: events in, a ticked store out. Connection ids are the positions
/// in the list of names, and the order of the names is their order of preference.
#[derive(Debug)]
pub struct Pipeline {
    store: Store,
}

impl Pipeline {
    /// A pipeline for connections with these names.
    pub fn new(_names: &[String]) -> Self {
        Self {
            store: Store::new(navcore::store::Config::new()),
        }
    }

    /// Takes one event of a connection. Times in events become the store's times.
    pub fn handle(&mut self, _event: &Event) {}

    /// Ticks the store and takes its events.
    pub fn tick(&mut self, now: Monotonic) {
        self.store.tick(now);
    }

    /// Where readers load snapshots.
    pub fn cell(&self) -> SnapshotCell {
        self.store.cell()
    }

    /// The status of each connection, in the order of the names.
    pub fn statuses(&self) -> &[Status] {
        &[]
    }

    /// Source changes the store has reported so far.
    pub fn source_changes(&self) -> u64 {
        0
    }
}

/// Why the inputs could not start.
#[derive(Debug)]
pub struct StartError(pub String);

/// Running connections and the pipeline they feed.
#[derive(Debug)]
pub struct Inputs {
    pipeline: Pipeline,
    names: Vec<String>,
    handles: Vec<Handle>,
    events: Receiver<Event>,
    origin: Instant,
}

impl Inputs {
    /// Starts every connection, or none.
    pub fn start(_connections: &[Connection]) -> Result<Self, StartError> {
        Err(StartError("not implemented".to_owned()))
    }

    /// Takes the events that arrive within [`TICK`] and ticks the store.
    pub fn run_once(&mut self) {}

    /// The time on the clock of the store and the events.
    pub fn now(&self) -> Monotonic {
        Monotonic::ZERO
    }

    /// The pipeline.
    pub fn pipeline(&self) -> &Pipeline {
        &self.pipeline
    }

    /// The names, with one for each place of a server.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// Lines dropped on a connection because the engine was slow.
    pub fn dropped(&self, _index: usize) -> u64 {
        0
    }

    /// Every connection has ended (only logs end) and its events have been taken.
    pub fn is_finished(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests;
