//! Connections to the data store (SPEC-0051): the threads of `transport`, the lines they read, and the
//! store they fill.

pub mod settings;

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

use ingest::mapping::ais::Said;
use ingest::mapping::assigned::Assignment;
use ingest::mapping::{Origin, store_config_with};
use ingest::n2k::stream::GatewayFormat;
use ingest::receive::{Gateway, Received, Rejection, Sentences};
use ingest::stream::frame::Framing;
use ingest::stream::replay::Speed;
use navcore::store::{Monotonic, SnapshotCell, Store};
use transport::file::LogFile;
use transport::serial::Serial;
use transport::tcp::Tcp;
use transport::tcp::server::{DEFAULT_LIMIT, ServerConfig, TcpServer};
use transport::udp::Udp;
use transport::{BaudMode, Config, ConnectionId, Endpoint, Event, Handle, Reason, State, spawn};

use settings::{Baud, Connection, Kind};

/// The longest the loop waits before it ticks the store.
pub const TICK: Duration = Duration::from_millis(50);

/// Events that may wait for the engine; more lines than this are dropped and counted.
const QUEUE: usize = 1024;

/// The gap between the lines of a log that carry no time.
const LOG_GAP: Duration = Duration::from_millis(100);

/// What has happened on one connection.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    /// The last state its thread reported.
    pub state: Option<State>,
    /// Why it last went down; kept while it is retried, cleared when it is connected again.
    pub down: Option<Reason>,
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
    /// AIS messages given up because a sentence was missing (SPEC-0066).
    pub incomplete: u64,
}

/// What turns the lines of one connection into something for the store.
#[derive(Debug)]
enum Reader {
    Sentences(Sentences),
    Gateway(Gateway),
}

impl Reader {
    fn receive(&mut self, at: Duration, line: &[u8]) -> Result<Received, Rejection> {
        match self {
            Self::Sentences(sentences) => sentences.receive(at, line),
            Self::Gateway(gateway) => gateway.receive(at, line),
        }
    }
}

/// The part of the loop with no I/O: events in, a ticked store out. Connection ids are the positions
/// in the list of names, and the order of the names is their order of preference.
#[derive(Debug)]
pub struct Pipeline {
    store: Store,
    readers: Vec<Reader>,
    statuses: Vec<Status>,
    source_changes: u64,
    /// The connections on which the engine sends a course.
    sends_course: BTreeSet<usize>,
    /// How late each connection is (SPEC-0074).
    late: Vec<Duration>,
}

impl Pipeline {
    /// A pipeline for connections with these names.
    pub fn new(names: &[String]) -> Self {
        Self::with_formats(names, &[])
    }

    /// A pipeline whose connections carry these gateway formats, in the order of the names; a
    /// connection with none, or past the end of the list, is NMEA 0183.
    pub fn with_formats(names: &[String], formats: &[Option<GatewayFormat>]) -> Self {
        Self::build(names, formats, &[])
    }

    /// The pipeline of connections with these names, formats and assigned transducers, each list in
    /// the order of the names; a connection past the end of a list has none.
    fn build(
        names: &[String],
        formats: &[Option<GatewayFormat>],
        transducers: &[Vec<Assignment>],
    ) -> Self {
        let origins: Vec<Origin> = names.iter().map(|name| Origin::new(name)).collect();
        Self {
            store: Store::new(store_config_with(&origins, &transducers.concat())),
            statuses: vec![Status::default(); origins.len()],
            late: vec![Duration::ZERO; origins.len()],
            readers: origins
                .into_iter()
                .enumerate()
                .map(
                    |(index, origin)| match formats.get(index).copied().flatten() {
                        Some(format) => Reader::Gateway(Gateway::new(origin, format)),
                        None => Reader::Sentences(Sentences::with_assigned(
                            origin,
                            transducers.get(index).cloned().unwrap_or_default(),
                        )),
                    },
                )
                .collect(),
            source_changes: 0,
            sends_course: BTreeSet::new(),
        }
    }

    /// A pipeline whose NMEA 0183 connections have these assigned transducers (SPEC-0075), in the order of
    /// the names.
    pub fn with_transducers(names: &[String], transducers: &[Vec<Assignment>]) -> Self {
        Self::build(names, &[], transducers)
    }

    /// The own MMSI as the skipper set it (SPEC-0076).
    pub fn set_own_mmsi(&mut self, mmsi: Option<u32>) {
        self.store.set_own_mmsi(mmsi);
    }

    /// Says whether the engine sends a course on a connection. While it does, no course is taken from
    /// there, and what was taken before is dropped: behind a multiplexer the engine would hear itself
    /// (SPEC-0069).
    pub fn set_sends_course(&mut self, connection: ConnectionId, sends: bool) {
        let index = usize::from(connection);
        if sends {
            self.sends_course.insert(index);
            self.store.forget_courses(index);
        } else {
            self.sends_course.remove(&index);
        }
    }

    /// Says how late the data of a connection is known to be (SPEC-0074).
    pub fn set_late(&mut self, connection: ConnectionId, by: Duration) {
        if let Some(late) = self.late.get_mut(usize::from(connection)) {
            *late = by;
        }
    }

    /// Takes one event of a connection. Times in events become the store's times.
    pub fn handle(&mut self, event: &Event) {
        match event {
            Event::Line {
                connection,
                at,
                bytes,
            } => self.line(usize::from(*connection), monotonic(*at), bytes),
            Event::State {
                connection, state, ..
            } => {
                if let Some(status) = self.statuses.get_mut(usize::from(*connection)) {
                    status.state = Some(*state);
                    match *state {
                        State::Disconnected(reason) => status.down = Some(reason),
                        State::Connected => status.down = None,
                        _ => {}
                    }
                }
            }
        }
    }

    fn line(&mut self, index: usize, at: Monotonic, bytes: &[u8]) {
        let (Some(reader), Some(status)) =
            (self.readers.get_mut(index), self.statuses.get_mut(index))
        else {
            return;
        };
        status.lines += 1;
        let read = Duration::from_nanos(at.as_nanos());
        // What the line says is as old as the connection is late. `None`: from before the engine
        // started, which the store has no time for.
        let late = self.late.get(index).copied().unwrap_or_default();
        let stamp = read.checked_sub(late).map(monotonic);
        match reader.receive(read, bytes) {
            Ok(Received::Values(entries)) => {
                status.used += u64::from(!entries.is_empty());
                if let Some(at) = stamp {
                    for entry in entries {
                        self.store
                            .apply(at, &entry.key, &entry.source, entry.report);
                    }
                }
            }
            Ok(Received::Ais(source, said)) => {
                status.used += 1;
                let Some(at) = stamp else { return };
                match said {
                    Said::Target { mmsi, report } => {
                        self.store.apply_target(at, mmsi, &source, *report);
                    }
                    Said::OwnMmsi(mmsi) => self.store.apply_own_mmsi(at, &source, mmsi),
                    Said::Nothing => {}
                }
            }
            Ok(Received::Course(sender, statement)) => {
                status.used += 1;
                // It may be the engine's own course that comes back (SPEC-0069, Decision 4).
                if let Some(at) = stamp.filter(|_| !self.sends_course.contains(&index)) {
                    self.store.apply_course(at, &sender, *statement);
                }
            }
            Ok(Received::Waiting) => status.used += 1,
            Ok(Received::Incomplete) => {}
            Err(Rejection::NotText) => status.not_text += 1,
            Err(Rejection::Invalid) => status.invalid += 1,
            Err(Rejection::Unsupported) => status.unsupported += 1,
            Err(Rejection::NoValues) => status.no_values += 1,
        }
    }

    /// Ticks the store and takes its events.
    pub fn tick(&mut self, now: Monotonic) {
        for (reader, status) in self.readers.iter_mut().zip(&mut self.statuses) {
            if let Reader::Sentences(sentences) = reader {
                sentences.expire(Duration::from_nanos(now.as_nanos()));
                status.incomplete = sentences.incomplete();
            }
        }
        self.store.tick(now);
        let changes = self.store.drain_events().len();
        self.source_changes = self
            .source_changes
            .saturating_add(u64::try_from(changes).unwrap_or(u64::MAX));
    }

    /// Where readers load snapshots.
    pub fn cell(&self) -> SnapshotCell {
        self.store.cell()
    }

    /// The status of each connection, in the order of the names.
    pub fn statuses(&self) -> &[Status] {
        &self.statuses
    }

    /// Reports the store has ignored because their time went backwards or was too far ahead.
    pub fn ignored_reports(&self) -> u64 {
        self.store.ignored()
    }

    /// AIS targets that made room for others.
    pub fn replaced_targets(&self) -> u64 {
        self.store.replaced_targets()
    }

    /// Source changes the store has reported so far.
    pub fn source_changes(&self) -> u64 {
        self.source_changes
    }
}

/// A time since the origin as a time of the store.
fn monotonic(since_origin: Duration) -> Monotonic {
    Monotonic::from_nanos(u64::try_from(since_origin.as_nanos()).unwrap_or(u64::MAX))
}

/// Why the inputs could not start.
#[derive(Debug)]
pub struct StartError(pub String);

/// Running connections and the pipeline they feed.
#[derive(Debug)]
pub struct Inputs {
    pipeline: Pipeline,
    names: Vec<String>,
    /// The paths that the user gave to transducers.
    paths: Vec<String>,
    // Dropped in this order: the connections stop, then the servers close, then the channel.
    handles: Vec<Handle>,
    _servers: Vec<TcpServer>,
    events: Receiver<Event>,
    origin: Instant,
    finished: bool,
}

impl Inputs {
    /// Starts every connection, or none.
    pub fn start(connections: &[Connection]) -> Result<Self, StartError> {
        let names: Vec<String> = connections.iter().flat_map(Connection::names).collect();
        let (sender, events) = mpsc::sync_channel(QUEUE);
        let origin = Instant::now();
        let mut starter = Starter {
            sender,
            origin,
            handles: Vec::new(),
        };
        let mut servers = Vec::new();
        let formats: Vec<Option<GatewayFormat>> = connections
            .iter()
            .flat_map(|c| c.names().into_iter().map(|_| c.format))
            .collect();
        for connection in connections {
            let framed = |config: Config| match connection.format {
                Some(_) => config.with_framing(Framing::Text),
                None => config,
            };
            let failed = |why: String| StartError(format!("{}: {why}", connection.name));
            match &connection.kind {
                Kind::Tcp(address) => {
                    starter.spawn(Tcp::new(address.as_str()), framed(Config::tcp()))
                }
                Kind::Udp(address) => {
                    starter.spawn(Udp::new(address.as_str()), framed(Config::udp()))
                }
                Kind::Serial(path, baud) => {
                    let mode = match *baud {
                        Baud::Fixed(speed) => BaudMode::Fixed(speed),
                        Baud::Auto => BaudMode::Auto { hint: None },
                    };
                    starter.spawn(Serial::new(path.as_str()), framed(Config::serial(mode)))
                }
                Kind::Log(path) => starter.spawn(
                    LogFile::new(path, Speed::Ratio(1.0), LOG_GAP),
                    framed(Config::log()),
                ),
                Kind::Listen(port, allowlist) => {
                    // IPv6 only when an entry needs it: a system without it can still have a server.
                    let address = if allowlist.has_ipv6() {
                        IpAddr::V6(Ipv6Addr::UNSPECIFIED)
                    } else {
                        IpAddr::V4(Ipv4Addr::UNSPECIFIED)
                    };
                    let server = TcpServer::bind(ServerConfig {
                        address: Some(address),
                        port: *port,
                        allowlist: allowlist.clone(),
                        limit: DEFAULT_LIMIT,
                    })
                    .map_err(|error| failed(format!("{error:?}")))?;
                    let started = server
                        .places()
                        .into_iter()
                        .try_for_each(|place| starter.spawn(place, framed(Config::tcp())));
                    servers.push(server);
                    started
                }
            }
            .map_err(failed)?;
        }
        let transducers: Vec<Vec<Assignment>> = connections
            .iter()
            .flat_map(|c| c.names().into_iter().map(|_| c.transducers.clone()))
            .collect();
        let mut paths: Vec<String> = transducers
            .iter()
            .flatten()
            .map(|a| a.path().to_owned())
            .collect();
        paths.sort_unstable();
        paths.dedup();
        let mut pipeline = Pipeline::build(&names, &formats, &transducers);
        let delays = connections
            .iter()
            .flat_map(|c| c.names().into_iter().map(|_| c.late));
        for (id, late) in (0..).zip(delays) {
            pipeline.set_late(id, late);
        }
        Ok(Self {
            pipeline,
            names,
            paths,
            handles: starter.handles,
            _servers: servers,
            events,
            origin,
            finished: false,
        })
    }

    /// The own MMSI as the skipper set it (SPEC-0076).
    pub fn set_own_mmsi(&mut self, mmsi: Option<u32>) {
        self.pipeline.set_own_mmsi(mmsi);
    }

    /// Takes the events that arrive within [`TICK`] and ticks the store.
    pub fn run_once(&mut self) {
        // Looked at before the channel: what an ended thread sent is there by now.
        let ended = self.handles.iter().all(Handle::is_finished);
        let mut idle = false;
        match self.events.recv_timeout(TICK) {
            Ok(event) => {
                self.pipeline.handle(&event);
                // Bounded, so that a fast sender cannot keep the store from being ticked.
                for event in self.events.try_iter().take(QUEUE) {
                    self.pipeline.handle(&event);
                }
            }
            Err(RecvTimeoutError::Timeout) => idle = true,
            // Every thread has ended, so there is nothing to wait on.
            Err(RecvTimeoutError::Disconnected) => {
                std::thread::sleep(TICK);
                idle = true;
            }
        }
        let now = self.now();
        self.pipeline.tick(now);
        self.finished = ended && idle;
    }

    /// The time on the clock of the store and the events.
    pub fn now(&self) -> Monotonic {
        monotonic(self.origin.elapsed())
    }

    /// The pipeline.
    pub fn pipeline(&self) -> &Pipeline {
        &self.pipeline
    }

    /// The names, with one for each place of a server.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The paths that the user gave to transducers (SPEC-0075), each once.
    pub fn assigned_paths(&self) -> &[String] {
        &self.paths
    }

    /// Lines dropped on a connection because the engine was slow.
    pub fn dropped(&self, index: usize) -> u64 {
        self.handles
            .get(index)
            .map_or(0, |handle| handle.stats().dropped)
    }

    /// Lines of a connection whose sentence was longer than the standard allows (SPEC-0029).
    pub fn over_standard(&self, index: usize) -> u64 {
        self.handles
            .get(index)
            .map_or(0, |handle| handle.stats().framer.over_standard)
    }

    /// Every connection has ended (only logs end) and its events have been taken.
    pub fn is_finished(&self) -> bool {
        self.finished
    }
}

impl Drop for Inputs {
    /// Tells every connection to stop before any is waited for, so that the waits do not add up.
    fn drop(&mut self) {
        for handle in &self.handles {
            handle.signal_stop();
        }
    }
}

/// Starts the connection threads, each with the next id.
struct Starter {
    sender: SyncSender<Event>,
    origin: Instant,
    handles: Vec<Handle>,
}

impl Starter {
    fn spawn<E: Endpoint>(&mut self, endpoint: E, config: Config) -> Result<(), String> {
        let id = ConnectionId::try_from(self.handles.len())
            .map_err(|_| "too many connections".to_owned())?;
        let handle = spawn(id, endpoint, config, self.origin, self.sender.clone())
            .map_err(|error| error.to_string())?;
        self.handles.push(handle);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
