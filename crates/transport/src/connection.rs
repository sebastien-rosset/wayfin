//! The loop that drives an endpoint with the pure logic of `ingest::stream` (SPEC-0021).

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::clock::Time;

use ingest::n2k::gateway::actisense_send_frame;
use ingest::output::Outgoing;
use ingest::stream::baud::{BaudConfig, BaudDetector, Verdict};
use ingest::stream::frame::{FramerStats, Framing, LineFramer};
use ingest::stream::link::{Action, Link, LinkPolicy};

/// How long a read on any endpoint waits before it reports "nothing yet" (SPEC-0021, Decision 5).
pub const READ_TIMEOUT: Duration = Duration::from_millis(100);

/// A port whose speed is detected is closed after this long without data (SPEC-0021, Decision 5).
const AUTO_BAUD_SILENCE: Duration = Duration::from_secs(30);

/// The size of a read: larger than any datagram a network of Ethernet frames carries (Decision 4).
const READ_BUFFER: usize = 4096;

/// How long a sentence may wait to be written (SPEC-0144, Decision 2).
pub const SEND_PATIENCE: Duration = Duration::from_millis(500);

/// How many sentences may wait (SPEC-0144, Decision 5).
pub const SEND_QUEUE: usize = 8;

/// How long the write of a sentence may take, and about how long a turn of writing may hold the next
/// read back. The same as [`READ_TIMEOUT`]: a serial port has one time limit for both.
pub const WRITE_TIMEOUT: Duration = READ_TIMEOUT;

/// How long a stop waits for the thread before it leaves it to end by itself.
const STOP_PATIENCE: Duration = Duration::from_secs(2);

/// How often a stop looks at whether the thread has ended.
const STOP_STEP: Duration = Duration::from_millis(1);

/// How long a state waits between looks at a full channel.
const RETRY_STEP: Duration = Duration::from_millis(5);

/// Names a connection in events.
pub type ConnectionId = u16;

/// How an endpoint's bytes are framed and when it ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A byte stream: a lost connection is retried.
    Stream,
    /// Datagrams: each read is whole, and the framer is flushed after it.
    Datagram,
    /// A stream whose end is the end of the input (a log): the connection ends, it is not retried.
    Finite,
}

/// Where a connection gets its bytes from.
pub trait Endpoint: Send + 'static {
    /// What a read comes from.
    type Reader: Read + Send + 'static;

    /// Opens the connection. `baud` is the speed to open a serial port at; `None` for anything else.
    /// The reader must time out (`WouldBlock` or `TimedOut`) rather than block for good.
    fn open(&mut self, baud: Option<u32>) -> io::Result<Self::Reader>;

    /// Changes the speed of an open serial port; other endpoints say it is not supported.
    fn set_baud(&mut self, reader: &mut Self::Reader, baud: u32) -> io::Result<()> {
        let _ = (reader, baud);
        Err(io::ErrorKind::Unsupported.into())
    }

    /// A way to write to what `reader` reads from; `None` where nothing can be written. A write on
    /// it must time out rather than block for good.
    fn writer(&self, reader: &Self::Reader) -> io::Result<Option<Box<dyn Write + Send>>> {
        let _ = reader;
        Ok(None)
    }

    /// The bytes that [`Endpoint::writer`] takes for `outgoing`; `None` for what this endpoint
    /// does not write.
    fn encode(&self, outgoing: &Outgoing) -> Option<Vec<u8>> {
        Some(match outgoing {
            Outgoing::Sentence(sentence) => format!("{}\r\n", sentence.as_str()).into_bytes(),
            Outgoing::Message(message) => actisense_send_frame(message),
            Outgoing::Frames(frames) => frames.raw_lines(),
        })
    }

    /// The kind of stream.
    fn kind(&self) -> Kind;

    /// Who sent what was read last; `None` where the input has one other end (SPEC-0115).
    fn sender(&self, reader: &Self::Reader) -> Option<IpAddr> {
        let _ = reader;
        None
    }
}

/// How the speed of a serial port is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BaudMode {
    /// Not a serial port.
    NotSerial,
    /// A given speed.
    Fixed(u32),
    /// Detected (SPEC-0020), starting with the hint.
    Auto {
        /// The speed that worked last time.
        hint: Option<u32>,
    },
}

/// The settings of a connection (SPEC-0021, Decision 5).
#[derive(Debug, Clone)]
pub struct Config {
    /// Reconnection and silence.
    pub policy: LinkPolicy,
    /// How the speed of a serial port is chosen.
    pub baud: BaudMode,
    /// The step of the loop's own waits (a back-off, a full channel); reads wait [`READ_TIMEOUT`].
    pub poll: Duration,
    /// How the speed is detected.
    pub detector: BaudConfig,
    /// How the bytes become lines (SPEC-0025).
    pub framing: Framing,
}

impl Config {
    /// A TCP client: a silent connection is closed after 10 s.
    pub fn tcp() -> Self {
        Self {
            policy: LinkPolicy::default(),
            baud: BaudMode::NotSerial,
            poll: Duration::from_millis(100),
            detector: BaudConfig::default(),
            framing: Framing::Nmea0183,
        }
    }

    /// The same settings with another framing.
    pub fn with_framing(mut self, framing: Framing) -> Self {
        self.framing = framing;
        self
    }

    /// A UDP listener: quiet is normal.
    pub fn udp() -> Self {
        Self::quiet_is_normal(Self::tcp())
    }

    /// A serial port. A port with a fixed speed may be quiet; one whose speed is detected is closed and
    /// detected again after 30 s without data, so a device whose speed was changed is found again.
    pub fn serial(mode: BaudMode) -> Self {
        let mut config = Self::tcp();
        config.baud = mode;
        match mode {
            BaudMode::Auto { .. } => config.policy.silence_timeout = Some(AUTO_BAUD_SILENCE),
            BaudMode::NotSerial | BaudMode::Fixed(_) => config.policy.silence_timeout = None,
        }
        config
    }

    /// A client of a TCP server: one that only listens has nothing to say, so quiet is normal.
    /// Keepalive probes find one that is gone (SPEC-0157).
    pub fn server() -> Self {
        Self::quiet_is_normal(Self::tcp())
    }

    /// A CAN interface: its frames come as text lines, and a quiet bus is normal.
    pub fn can() -> Self {
        Self::quiet_is_normal(Self::tcp()).with_framing(Framing::Text)
    }

    /// A log file: it is not live, so it is never silent.
    pub fn log() -> Self {
        Self::quiet_is_normal(Self::tcp())
    }

    fn quiet_is_normal(mut config: Self) -> Self {
        config.policy.silence_timeout = None;
        config
    }
}

/// Why a connection went down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    /// The open failed.
    OpenFailed(io::ErrorKind),
    /// The other end closed it.
    Closed,
    /// A read failed.
    ReadFailed(io::ErrorKind),
    /// No data for the policy's silence timeout.
    Silent,
}

/// What happened to a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// An open is being tried.
    Connecting,
    /// Open; lines follow (on a port with detected speed, after `Locked`).
    Connected,
    /// The speed of a serial port was found.
    Locked(u32),
    /// Every speed was tried without a sentence.
    NoSignal,
    /// Down; it will be opened again unless it was a log.
    Disconnected(Reason),
    /// A log was read to its end.
    Ended,
}

/// What a connection reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// One line, without its end.
    Line {
        /// The connection.
        connection: ConnectionId,
        /// When it was read, since the origin passed to [`spawn`].
        at: Duration,
        /// Who sent it, where a connection can have several senders (SPEC-0115).
        sender: Option<IpAddr>,
        /// The bytes.
        bytes: Vec<u8>,
    },
    /// A change of state.
    State {
        /// The connection.
        connection: ConnectionId,
        /// When, since the origin passed to [`spawn`].
        at: Duration,
        /// What.
        state: State,
    },
}

/// What a connection has done so far.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Stats {
    /// Bytes read.
    pub bytes: u64,
    /// Lines delivered.
    pub lines: u64,
    /// Lines dropped because the channel was full.
    pub dropped: u64,
    /// The framer's counters, summed over every connection the thread has had.
    pub framer: FramerStats,
    /// Sentences written.
    pub sent: u64,
    /// Sentences dropped because they could not be written in time.
    pub expired: u64,
    /// Sentences lost to a write that failed.
    pub send_failed: u64,
}

/// Why a sentence was not taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendError {
    /// The connection is not open, or its speed is not found yet.
    NotConnected,
    /// Nothing can be written to this connection.
    NoOutput,
    /// Too many sentences are waiting.
    Busy,
}

/// What the thread and its handle share.
#[derive(Debug, Default)]
struct Shared {
    stop: AtomicBool,
    stats: Mutex<Stats>,
    output: Mutex<Output>,
}

/// What can be written to the connection now.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Writable {
    /// Not open, or its speed not found.
    #[default]
    No,
    /// Open, with no way to write.
    Never,
    /// Open and writable.
    Yes,
}

/// The sentences waiting for the connection thread, each with the time it was given.
#[derive(Debug, Default)]
struct Output {
    writable: Writable,
    waiting: VecDeque<(Instant, Arc<Outgoing>)>,
}

impl Shared {
    fn output(&self) -> MutexGuard<'_, Output> {
        // A poisoned lock only means a panic elsewhere; the queue is still sentences.
        self.output.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn open_output(&self, can_write: bool) {
        self.output().writable = if can_write {
            Writable::Yes
        } else {
            Writable::Never
        };
    }

    /// The connection is gone: what was waiting for it is never written (SPEC-0144, criterion 3).
    fn close_output(&self) {
        let dropped = {
            let mut output = self.output();
            output.writable = Writable::No;
            std::mem::take(&mut output.waiting).len()
        };
        if dropped > 0 {
            self.update(|stats| stats.expired += dropped as u64);
        }
    }

    /// Writes what waits, oldest first. A sentence that waited too long is dropped, and after a write
    /// that failed so is everything behind it.
    fn write_waiting(&self, writer: &mut dyn Write, encode: impl Fn(&Outgoing) -> Option<Vec<u8>>) {
        let turn = Instant::now();
        // What is left when the turn is over is written after the next read, if it is still in time.
        while !self.stopped() && turn.elapsed() < WRITE_TIMEOUT {
            let next = self.output().waiting.pop_front();
            let Some((given, outgoing)) = next else {
                return;
            };
            if given.elapsed() > SEND_PATIENCE {
                self.update(|stats| stats.expired += 1);
                continue;
            }
            let Some(bytes) = encode(&outgoing) else {
                self.update(|stats| stats.send_failed += 1);
                continue;
            };
            if write_within(writer, &bytes, WRITE_TIMEOUT) {
                self.update(|stats| stats.sent += 1);
            } else {
                let dropped = std::mem::take(&mut self.output().waiting).len();
                self.update(|stats| stats.send_failed += 1 + dropped as u64);
                return;
            }
        }
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn update(&self, change: impl FnOnce(&mut Stats)) {
        // A poisoned lock only means a panic elsewhere; the counters are still numbers.
        change(&mut self.stats.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

/// A running connection.
///
/// Dropping it stops the thread and waits for it, like [`Handle::stop`].
#[derive(Debug)]
pub struct Handle {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Handle {
    /// Stops the connection and waits for its thread (see the `Drop` of the handle). Taking `self` is the
    /// whole of it: the handle's drop does the work.
    pub fn stop(self) {}

    /// Tells the thread to stop without waiting for it, so that several can be told before any is
    /// waited for.
    pub fn signal_stop(&self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }

    /// Writes to the connection, within [`SEND_PATIENCE`] or not at all (SPEC-0144): a sentence
    /// followed by `CR LF`, a message in the frame that asks an Actisense gateway to send it
    /// (SPEC-0152), frames as the RAW lines of a Yacht Devices gateway (SPEC-0190).
    pub fn send(&self, outgoing: impl Into<Outgoing>) -> Result<(), SendError> {
        self.queue(Arc::new(outgoing.into()))
    }

    fn queue(&self, outgoing: Arc<Outgoing>) -> Result<(), SendError> {
        if self.shared.stopped() || self.is_finished() {
            return Err(SendError::NotConnected);
        }
        let mut output = self.shared.output();
        match output.writable {
            Writable::No => Err(SendError::NotConnected),
            Writable::Never => Err(SendError::NoOutput),
            Writable::Yes if output.waiting.len() >= SEND_QUEUE => Err(SendError::Busy),
            Writable::Yes => {
                output.waiting.push_back((Instant::now(), outgoing));
                Ok(())
            }
        }
    }

    /// The counters.
    pub fn stats(&self) -> Stats {
        *self
            .shared
            .stats
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// The thread has ended (it was stopped, the receiver is gone, or a log was read to its end).
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for Handle {
    /// Tells the thread to stop and waits for it, but not for ever: a thread that has not ended after
    /// [`STOP_PATIENCE`] (stuck in a connect, a name lookup or a driver that ignores its read timeout) is
    /// left to end by itself. It has been told to stop, and it checks at every step.
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        let Some(thread) = self.thread.take() else {
            return;
        };
        let deadline = Instant::now() + STOP_PATIENCE;
        while !thread.is_finished() && Instant::now() < deadline {
            std::thread::sleep(STOP_STEP);
        }
        if thread.is_finished() {
            // A panic in the thread has nothing to add to a shutdown.
            let _ = thread.join();
        }
    }
}

/// Writes to every one of `handles` that is connected, such as the places of a server, once each
/// (SPEC-0157). `NotConnected` when none is; `Busy` when one that is connected could not take it,
/// after the others have.
pub fn send_to_all(handles: &[Handle], outgoing: impl Into<Outgoing>) -> Result<(), SendError> {
    let outgoing = Arc::new(outgoing.into());
    let mut result = Err(SendError::NotConnected);
    let mut refused = None;
    for handle in handles {
        match handle.queue(Arc::clone(&outgoing)) {
            Ok(()) => result = Ok(()),
            Err(SendError::NotConnected) => {}
            Err(error) => refused = Some(error),
        }
    }
    refused.map_or(result, Err)
}

/// Writes all of `bytes`, or gives up after `limit`, however many pieces the other end takes them in.
fn write_within(writer: &mut dyn Write, mut bytes: &[u8], limit: Duration) -> bool {
    let started = Instant::now();
    // No flush: on a serial port it waits for the line to drain, with no time limit.
    while !bytes.is_empty() {
        match writer.write(bytes) {
            Ok(0) => return false,
            Ok(n) => bytes = bytes.get(n..).unwrap_or_default(),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
        if !bytes.is_empty() && started.elapsed() >= limit {
            return false;
        }
    }
    true
}

/// Starts a connection on its own thread.
///
/// Times in events are counted from `origin`, so that the lines of several connections order.
pub fn spawn<E: Endpoint>(
    connection: ConnectionId,
    endpoint: E,
    config: Config,
    origin: impl Into<Time>,
    events: SyncSender<Event>,
) -> io::Result<Handle> {
    let origin = origin.into();
    let shared = Arc::new(Shared::default());
    let worker = Worker {
        connection,
        endpoint,
        config,
        random: seed(connection, origin.elapsed().subsec_nanos()),
        origin,
        events,
        shared: Arc::clone(&shared),
        framer_total: FramerStats::default(),
        waiting: false,
    };
    let thread = std::thread::Builder::new()
        .name(format!("transport-{connection}"))
        .spawn(move || worker.run())?;
    Ok(Handle {
        shared,
        thread: Some(thread),
    })
}

/// A starting value for the jitter: it only has to differ between connections and runs, and never be
/// zero (which xorshift would keep for ever).
fn seed(connection: ConnectionId, nanos: u32) -> u32 {
    (u32::from(connection).wrapping_mul(2_654_435_761) ^ nanos) | 1
}

/// Steps a xorshift state and gives the new value as the jitter.
fn jitter(state: &mut u32) -> u32 {
    *state = next_random(*state);
    *state
}

/// The next value of a xorshift sequence (no dependency for a few bits of spread).
fn next_random(mut x: u32) -> u32 {
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    x
}

/// Why a session ended.
enum End {
    /// The connection was lost; the link says when to try again.
    Lost(Reason),
    /// The thread is done: stopped, the receiver is gone, or a log ended.
    Done,
    /// The endpoint had nothing to open yet (`WouldBlock`); try again at once (SPEC-0030).
    Waiting,
}

/// Where the detection of a serial speed stands after a step.
enum Detected {
    Probing,
    Locked,
}

/// A read that gave nothing, and is not an error.
fn is_nothing_yet(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

/// The counters of two framers added.
fn add(a: FramerStats, b: FramerStats) -> FramerStats {
    FramerStats {
        lines: a.lines.saturating_add(b.lines),
        garbage_bytes: a.garbage_bytes.saturating_add(b.garbage_bytes),
        cut: a.cut.saturating_add(b.cut),
        overflowed: a.overflowed.saturating_add(b.overflowed),
        over_standard: a.over_standard.saturating_add(b.over_standard),
    }
}

/// The detector of a serial port, and the speed that worked last (the hint at first).
type Detection = Option<(BaudDetector, Option<u32>)>;

struct Worker<E: Endpoint> {
    connection: ConnectionId,
    endpoint: E,
    config: Config,
    origin: Time,
    events: SyncSender<Event>,
    shared: Arc<Shared>,
    random: u32,
    /// The framer counters of the connections that have ended.
    framer_total: FramerStats,
    /// The last open said that there was nothing to open yet, so `Connecting` was already reported.
    waiting: bool,
}

impl<E: Endpoint> Worker<E> {
    fn now(&self) -> Duration {
        self.origin.elapsed()
    }

    fn run(mut self) {
        let mut link = Link::new(self.config.policy);
        let mut detection: Detection = match self.config.baud {
            BaudMode::Auto { hint } => {
                Some((BaudDetector::new(self.config.detector.clone(), hint), hint))
            }
            BaudMode::NotSerial | BaudMode::Fixed(_) => None,
        };
        while !self.shared.stopped() {
            match link.poll(self.now()) {
                Action::Open => {
                    let end = self.session(&mut link, &mut detection);
                    self.shared.close_output();
                    match end {
                        End::Done => return,
                        End::Waiting => link.not_ready(),
                        End::Lost(reason) => {
                            // A link that is still opening takes this as a failed open.
                            let jitter = jitter(&mut self.random);
                            link.lost(self.now(), jitter);
                            if !self.send_state(State::Disconnected(reason)) {
                                return;
                            }
                        }
                    }
                }
                // One step, then the stop flag is looked at again.
                Action::WaitUntil(time) => {
                    std::thread::sleep(time.saturating_sub(self.now()).min(self.config.poll));
                }
                // Nothing is open here, so there is nothing to close and nothing to wait for.
                Action::Idle | Action::Close => std::thread::sleep(self.config.poll),
            }
        }
    }

    /// Sends a state, waiting for room; false when the thread must end.
    fn send_state(&self, state: State) -> bool {
        let mut event = Event::State {
            connection: self.connection,
            at: self.now(),
            state,
        };
        loop {
            match self.events.try_send(event) {
                Ok(()) => return true,
                Err(TrySendError::Disconnected(_)) => return false,
                Err(TrySendError::Full(back)) => {
                    if self.shared.stopped() {
                        return false;
                    }
                    event = back;
                    std::thread::sleep(RETRY_STEP);
                }
            }
        }
    }

    /// Sends a line, or counts it as dropped when the channel is full; false when the receiver is gone.
    fn deliver(&self, line: &[u8], at: Duration, sender: Option<IpAddr>) -> bool {
        let event = Event::Line {
            connection: self.connection,
            at,
            sender,
            bytes: line.to_vec(),
        };
        match self.events.try_send(event) {
            Ok(()) => self.shared.update(|stats| stats.lines += 1),
            Err(TrySendError::Full(_)) => self.shared.update(|stats| stats.dropped += 1),
            Err(TrySendError::Disconnected(_)) => return false,
        }
        true
    }

    /// Frames `chunk` and delivers its lines; a datagram is flushed at its end. False when the receiver
    /// is gone.
    fn frame(
        &self,
        framer: &mut LineFramer,
        chunk: &[u8],
        at: Duration,
        sender: Option<IpAddr>,
        flush: bool,
    ) -> bool {
        let mut open = true;
        framer.push(chunk, |line| open &= self.deliver(line, at, sender));
        if flush {
            framer.finish(|line| open &= self.deliver(line, at, sender));
        }
        self.publish(framer);
        open
    }

    /// Makes the framer's counters part of the stats.
    fn publish(&self, framer: &LineFramer) {
        let total = add(self.framer_total, framer.stats());
        self.shared.update(|stats| stats.framer = total);
    }

    /// One step of speed detection with what was read (nothing, when a read timed out).
    fn detect(
        &mut self,
        detection: &mut (BaudDetector, Option<u32>),
        reader: &mut E::Reader,
        rate: &mut Option<u32>,
        chunk: &[u8],
        can_write: bool,
    ) -> Result<Detected, End> {
        let (detector, known) = detection;
        let verdict = detector.observe(self.now(), chunk);
        let result = match verdict {
            Verdict::Locked(locked) => {
                *known = Some(locked);
                Detected::Locked
            }
            Verdict::Probing(_) | Verdict::NoSignal => Detected::Probing,
        };
        // A change of speed is a change of the port, made before the next read.
        let wanted = detector.current();
        if *rate != Some(wanted) {
            self.endpoint
                .set_baud(reader, wanted)
                .map_err(|error| End::Lost(Reason::ReadFailed(error.kind())))?;
            *rate = Some(wanted);
        }
        if matches!(result, Detected::Locked) {
            // Before the state, so that whoever is told of the lock can send.
            self.shared.open_output(can_write);
        }
        let state = match verdict {
            Verdict::Locked(locked) => Some(State::Locked(locked)),
            Verdict::NoSignal => Some(State::NoSignal),
            Verdict::Probing(_) => None,
        };
        if let Some(state) = state
            && !self.send_state(state)
        {
            return Err(End::Done);
        }
        Ok(result)
    }

    /// One connection, from the attempt to its end.
    fn session(&mut self, link: &mut Link, detection: &mut Detection) -> End {
        // An endpoint that has nothing to open yet is asked again without a new event each time.
        if !self.waiting && !self.send_state(State::Connecting) {
            return End::Done;
        }
        // The speed to open at: the one given, or the one that worked last (the hint at first).
        let mut rate = match (self.config.baud, detection.as_mut()) {
            (BaudMode::Fixed(rate), _) => Some(rate),
            (_, Some((detector, known))) => {
                detector.restart(*known);
                Some(detector.current())
            }
            _ => None,
        };
        let mut reader = match self.endpoint.open(rate) {
            Ok(reader) => reader,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                self.waiting = true;
                return End::Waiting;
            }
            Err(error) => {
                self.waiting = false;
                return End::Lost(Reason::OpenFailed(error.kind()));
            }
        };
        self.waiting = false;
        link.opened(self.now());
        // A connection whose way out cannot be made is still read.
        let mut writer = self.endpoint.writer(&reader).unwrap_or_default();
        if detection.is_none() {
            self.shared.open_output(writer.is_some());
        }
        if !self.send_state(State::Connected) {
            return End::Done;
        }
        let kind = self.endpoint.kind();
        let mut framer = LineFramer::with_framing(self.config.framing);
        let mut locked = detection.is_none();
        let mut buffer = [0u8; READ_BUFFER];
        let end = loop {
            if self.shared.stopped() {
                return End::Done;
            }
            if link.poll(self.now()) == Action::Close {
                break End::Lost(Reason::Silent);
            }
            if let Some(writer) = writer.as_mut() {
                let endpoint = &self.endpoint;
                self.shared
                    .write_waiting(writer, |outgoing| endpoint.encode(outgoing));
            }
            let (chunk, at) = match reader.read(&mut buffer) {
                Ok(0) => match kind {
                    Kind::Stream => break End::Lost(Reason::Closed),
                    // An empty datagram is a datagram, not the end of anything.
                    Kind::Datagram => (&buffer[..0], self.now()),
                    Kind::Finite => {
                        let at = self.now();
                        let open = self.frame(&mut framer, &[], at, None, true);
                        self.framer_total = add(self.framer_total, framer.stats());
                        if open {
                            self.send_state(State::Ended);
                        }
                        return End::Done;
                    }
                },
                Ok(n) => {
                    let at = self.now();
                    link.data(at);
                    self.shared.update(|stats| stats.bytes += n as u64);
                    (&buffer[..n], at)
                }
                Err(error) if is_nothing_yet(&error) => (&buffer[..0], self.now()),
                Err(error) => break End::Lost(Reason::ReadFailed(error.kind())),
            };
            match detection.as_mut() {
                Some(detection) if !locked => {
                    match self.detect(detection, &mut reader, &mut rate, chunk, writer.is_some()) {
                        Ok(Detected::Locked) => {
                            locked = true;
                            framer = LineFramer::with_framing(self.config.framing);
                        }
                        Ok(Detected::Probing) => {}
                        Err(end) => break end,
                    }
                }
                detected => {
                    let mut cleared = [0u8; READ_BUFFER];
                    let chunk = if detected.is_some_and(|(d, _)| d.high_bit_is_parity()) {
                        for (to, from) in cleared.iter_mut().zip(chunk) {
                            *to = from & 0x7F;
                        }
                        &cleared[..chunk.len()]
                    } else {
                        chunk
                    };
                    let sender = self.endpoint.sender(&reader);
                    if !self.frame(&mut framer, chunk, at, sender, kind == Kind::Datagram) {
                        return End::Done;
                    }
                }
            }
        };
        self.framer_total = add(self.framer_total, framer.stats());
        end
    }
}

#[cfg(test)]
mod output_tests;
#[cfg(test)]
mod tests;
