//! Helpers the tests of every endpoint share.

use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::time::{Duration, Instant};

use ingest::nmea0183::checksum;
use ingest::output::{Decision, Origin, OutputGuard, OutputKind, OutputPolicy, Sentence};
use ingest::stream::link::LinkPolicy;

use crate::connection::{Config, Event, State};

/// How long a test waits for something that should happen.
pub const PATIENCE: Duration = Duration::from_secs(3);

pub fn channel(capacity: usize) -> (SyncSender<Event>, Receiver<Event>) {
    sync_channel(capacity)
}

/// A sentence with a correct checksum, without its end.
pub fn sentence(n: u32) -> String {
    let body = format!("GPXXX,{n}");
    format!("${body}*{:02X}", checksum(&body))
}

/// The same with a line end.
pub fn good(n: u32) -> Vec<u8> {
    format!("{}\r\n", sentence(n)).into_bytes()
}

/// A policy with delays short enough for a test and no jitter.
pub fn quick_policy() -> LinkPolicy {
    LinkPolicy {
        initial_backoff: Duration::from_millis(20),
        max_backoff: Duration::from_millis(100),
        stable_after: Duration::from_secs(60),
        silence_timeout: None,
        jitter_percent: 0,
    }
}

/// A TCP-style config with the quick policy and a short poll.
pub fn quick_config() -> Config {
    Config {
        policy: quick_policy(),
        poll: Duration::from_millis(10),
        ..Config::tcp()
    }
}

/// Reads events until `done` is true of everything read so far, or the patience runs out; returns
/// what was read.
pub fn collect_until(rx: &Receiver<Event>, mut done: impl FnMut(&[Event]) -> bool) -> Vec<Event> {
    let deadline = Instant::now() + PATIENCE;
    let mut events = Vec::new();
    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(event) => {
                events.push(event);
                if done(&events) {
                    break;
                }
            }
            Err(_) => {
                if done(&events) {
                    break;
                }
            }
        }
    }
    events
}

pub fn lines(events: &[Event]) -> Vec<Vec<u8>> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Line { bytes, .. } => Some(bytes.clone()),
            Event::State { .. } => None,
        })
        .collect()
}

pub fn states(events: &[Event]) -> Vec<State> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::State { state, .. } => Some(*state),
            Event::Line { .. } => None,
        })
        .collect()
}

pub fn times(events: &[Event]) -> Vec<Duration> {
    events
        .iter()
        .map(|e| match e {
            Event::Line { at, .. } | Event::State { at, .. } => *at,
        })
        .collect()
}

pub fn count_lines(events: &[Event]) -> usize {
    lines(events).len()
}

/// Accepts a connection, or panics after [`PATIENCE`]: a test that waits for a connection that never
/// comes must fail, not hang.
pub fn accept(listener: &std::net::TcpListener) -> std::net::TcpStream {
    listener
        .set_nonblocking(true)
        .expect("non-blocking listener");
    let deadline = Instant::now() + PATIENCE;
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).expect("blocking stream");
                return stream;
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(e) => panic!("no connection: {e}"),
        }
    }
}

/// The stats of `handle` once `ready` holds. The thread delivers a line before it publishes the
/// counters, so a test that reads them right after a line event can read the old ones; it must wait.
/// Panics after [`PATIENCE`].
pub fn stats_when(
    handle: &crate::connection::Handle,
    mut ready: impl FnMut(&crate::connection::Stats) -> bool,
) -> crate::connection::Stats {
    let deadline = Instant::now() + PATIENCE;
    loop {
        let stats = handle.stats();
        if ready(&stats) {
            return stats;
        }
        assert!(
            Instant::now() < deadline,
            "the stats never got there: {stats:?}"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

pub fn senders(events: &[Event]) -> Vec<Option<std::net::IpAddr>> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::Line { sender, .. } => Some(*sender),
            Event::State { .. } => None,
        })
        .collect()
}

/// A sentence as the output guard allows it, the only kind that can be sent.
pub fn allowed(n: u32) -> Sentence {
    let mut guard = OutputGuard::new(OutputPolicy::default()).expect("the default policy");
    guard.set_enabled(Duration::ZERO, OutputKind::Xte, true);
    let outcome = guard.submit(
        Duration::ZERO,
        OutputKind::Xte,
        Origin::Engine,
        Duration::ZERO,
        |_| {
            let body = format!("ECXTE,{n}");
            Ok(format!("${body}*{:02X}", checksum(&body)))
        },
    );
    match outcome.decision {
        Decision::Send(sentence) => sentence,
        Decision::Hold(held) => panic!("held: {held:?}"),
        Decision::Message(message) => panic!("not a sentence: {message:?}"),
    }
}

/// What [`allowed`] puts on the wire.
pub fn wire(n: u32) -> Vec<u8> {
    format!("{}\r\n", allowed(n).as_str()).into_bytes()
}
