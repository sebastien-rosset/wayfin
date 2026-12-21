//! The loop that drives an endpoint with the pure logic of `ingest::stream` (SPEC-0021).

use std::io::{self, Read};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, Instant};

use ingest::stream::baud::BaudConfig;
use ingest::stream::frame::FramerStats;
use ingest::stream::link::LinkPolicy;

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

    /// The kind of stream.
    fn kind(&self) -> Kind;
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
    /// How long a read may wait.
    pub poll: Duration,
    /// How the speed is detected.
    pub detector: BaudConfig,
}

impl Config {
    /// A TCP client: a silent connection is closed after 10 s.
    pub fn tcp() -> Self {
        Self {
            policy: LinkPolicy::default(),
            baud: BaudMode::NotSerial,
            poll: Duration::from_millis(100),
            detector: BaudConfig::default(),
        }
    }

    /// A UDP listener: quiet is normal.
    pub fn udp() -> Self {
        Self::tcp()
    }

    /// A serial port.
    pub fn serial(mode: BaudMode) -> Self {
        let _ = mode;
        Self::tcp()
    }

    /// A log file.
    pub fn log() -> Self {
        Self::tcp()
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
    /// The framer's counters.
    pub framer: FramerStats,
}

/// A running connection.
#[derive(Debug)]
pub struct Handle {
    stats: Stats,
}

impl Handle {
    /// Stops the connection and waits for its thread.
    pub fn stop(self) {}

    /// The counters.
    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// The thread has ended.
    pub fn is_finished(&self) -> bool {
        false
    }
}

impl Drop for Handle {
    fn drop(&mut self) {}
}

/// Starts a connection on its own thread.
pub fn spawn<E: Endpoint>(
    connection: ConnectionId,
    endpoint: E,
    config: Config,
    origin: Instant,
    events: SyncSender<Event>,
) -> io::Result<Handle> {
    let _ = (connection, endpoint, config, origin, events);
    Ok(Handle {
        stats: Stats::default(),
    })
}

#[cfg(test)]
mod tests;
