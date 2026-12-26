//! Tests for SPEC-0144 criteria 3 to 9 (writing to a connection), with a fake endpoint.

use std::io::{self, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel as pipe};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ingest::stream::baud::BaudConfig;

use super::*;
use crate::testkit::*;

/// What one gated read gives.
enum Step {
    Nothing,
    Line(Vec<u8>),
    End,
}

/// A read that waits for the test: it says that it has begun and takes what it is given.
struct Gate {
    reading: Sender<()>,
    steps: Receiver<Step>,
}

/// The test's side of a [`Gate`].
struct Held {
    reading: Receiver<()>,
    steps: Sender<Step>,
}

impl Held {
    /// Waits until the connection thread is inside a read, so that it can write nothing until the
    /// test lets it go on.
    fn in_a_read(&self) {
        self.reading.recv_timeout(PATIENCE).expect("a read");
    }

    fn give(&self, step: Step) {
        self.steps.send(step).expect("the thread");
    }
}

/// What the fake wire was given, and how it behaves.
#[derive(Clone, Default)]
struct Wire {
    written: Arc<Mutex<Vec<u8>>>,
    /// How many writes fail before they work.
    failures: Arc<AtomicUsize>,
    /// The bytes one write takes, and how long it takes; all of them at once when 0.
    trickle: usize,
    /// The bytes one write takes, at once.
    pieces: usize,
    /// How long one write of everything takes.
    write_takes: Duration,
    /// The endpoint has no way to write.
    read_only: bool,
    /// Reads wait for the test.
    gate: Option<Arc<Mutex<Gate>>>,
    /// The open fails.
    refuse: bool,
    /// The speed at which the port talks, once `talking`; 0 for any.
    speed: u32,
    talking: Arc<AtomicBool>,
}

impl Wire {
    fn gated() -> (Self, Held) {
        let (reading, began) = pipe();
        let (give, steps) = pipe();
        let wire = Wire {
            gate: Some(Arc::new(Mutex::new(Gate { reading, steps }))),
            ..Wire::default()
        };
        let held = Held {
            reading: began,
            steps: give,
        };
        (wire, held)
    }

    fn written(&self) -> Vec<u8> {
        self.written.lock().unwrap().clone()
    }
}

struct WireReader {
    wire: Wire,
    speed: u32,
}

fn give(buf: &mut [u8], line: &[u8]) -> io::Result<usize> {
    buf[..line.len()].copy_from_slice(line);
    Ok(line.len())
}

impl Read for WireReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let nothing = Err(io::ErrorKind::TimedOut.into());
        if let Some(gate) = &self.wire.gate {
            let gate = gate.lock().unwrap();
            let _ = gate.reading.send(());
            return match gate.steps.recv_timeout(PATIENCE) {
                Ok(Step::Line(line)) => give(buf, &line),
                Ok(Step::End) => Ok(0),
                Ok(Step::Nothing) | Err(_) => nothing,
            };
        }
        std::thread::sleep(Duration::from_millis(2));
        let talking = self.wire.talking.load(Ordering::Relaxed);
        if talking && self.speed == self.wire.speed {
            return give(buf, &good(1));
        }
        nothing
    }
}

struct WireWriter(Wire);

impl Write for WireWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let failing = self
            .0
            .failures
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1));
        if failing.is_ok() {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        let take = if self.0.pieces != 0 {
            self.0.pieces.min(bytes.len())
        } else if self.0.trickle == 0 {
            std::thread::sleep(self.0.write_takes);
            bytes.len()
        } else {
            std::thread::sleep(Duration::from_millis(30));
            self.0.trickle.min(bytes.len())
        };
        self.0
            .written
            .lock()
            .unwrap()
            .extend_from_slice(&bytes[..take]);
        Ok(take)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Endpoint for Wire {
    type Reader = WireReader;

    fn open(&mut self, baud: Option<u32>) -> io::Result<WireReader> {
        if self.refuse {
            return Err(io::ErrorKind::ConnectionRefused.into());
        }
        Ok(WireReader {
            wire: self.clone(),
            speed: baud.unwrap_or(0),
        })
    }

    fn set_baud(&mut self, reader: &mut WireReader, baud: u32) -> io::Result<()> {
        reader.speed = baud;
        Ok(())
    }

    fn writer(&self, reader: &WireReader) -> io::Result<Option<Box<dyn Write + Send>>> {
        let _ = reader;
        Ok((!self.read_only).then(|| Box::new(WireWriter(self.clone())) as Box<dyn Write + Send>))
    }

    fn kind(&self) -> Kind {
        Kind::Stream
    }
}

fn start(wire: Wire, config: Config) -> (Handle, std::sync::mpsc::Receiver<Event>) {
    let (tx, rx) = channel(256);
    (spawn(1, wire, config, Instant::now(), tx).unwrap(), rx)
}

fn connected(rx: &std::sync::mpsc::Receiver<Event>) {
    let events = collect_until(rx, |e| states(e).contains(&State::Connected));
    assert!(states(&events).contains(&State::Connected), "{events:?}");
}

#[test]
fn a_sentence_is_written_once_with_its_line_end_and_counted() {
    let wire = Wire::default();
    let (handle, rx) = start(wire.clone(), quick_config());
    connected(&rx);
    handle.send(allowed(1)).unwrap();
    let stats = stats_when(&handle, |s| s.sent == 1);
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(wire.written(), self::wire(1));
    assert_eq!((stats.expired, stats.send_failed), (0, 0));
    handle.stop();
}

#[test]
fn nothing_is_taken_for_a_connection_that_is_not_open() {
    let wire = Wire {
        refuse: true,
        ..Wire::default()
    };
    let (handle, rx) = start(wire.clone(), quick_config());
    collect_until(&rx, |e| {
        states(e)
            .iter()
            .any(|s| matches!(s, State::Disconnected(_)))
    });
    assert_eq!(handle.send(allowed(1)), Err(SendError::NotConnected));
    assert!(wire.written().is_empty());
    handle.stop();
}

#[test]
fn nothing_is_taken_before_the_speed_of_a_port_is_found() {
    let wire = Wire {
        speed: 38_400,
        ..Wire::default()
    };
    let config = Config {
        baud: BaudMode::Auto { hint: None },
        detector: BaudConfig {
            window: Duration::from_millis(20),
            ..BaudConfig::default()
        },
        ..quick_config()
    };
    let (handle, rx) = start(wire.clone(), config);
    connected(&rx);
    // The port is silent, so its speed cannot be found yet.
    assert_eq!(handle.send(allowed(1)), Err(SendError::NotConnected));
    wire.talking.store(true, Ordering::Relaxed);
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert!(
        states(&events).contains(&State::Locked(38_400)),
        "{events:?}"
    );
    handle.send(allowed(2)).unwrap();
    stats_when(&handle, |s| s.sent == 1);
    assert_eq!(wire.written(), self::wire(2));
    handle.stop();
}

#[test]
fn an_endpoint_that_cannot_write_says_so() {
    let wire = Wire {
        read_only: true,
        ..Wire::default()
    };
    let (handle, rx) = start(wire, quick_config());
    connected(&rx);
    assert_eq!(handle.send(allowed(1)), Err(SendError::NoOutput));
    handle.stop();
}

#[test]
fn a_sentence_that_waited_too_long_is_never_written() {
    let (wire, held) = Wire::gated();
    let (handle, rx) = start(wire.clone(), quick_config());
    connected(&rx);
    held.in_a_read();
    handle.send(allowed(1)).unwrap();
    std::thread::sleep(SEND_PATIENCE + Duration::from_millis(20));
    held.give(Step::Nothing);
    let stats = stats_when(&handle, |s| s.expired == 1);
    assert_eq!(stats.sent, 0);
    assert!(wire.written().is_empty());
    handle.signal_stop();
}

#[test]
fn what_waits_for_a_lost_connection_is_not_written_to_the_next() {
    let (wire, held) = Wire::gated();
    let (handle, rx) = start(wire.clone(), quick_config());
    connected(&rx);
    held.in_a_read();
    handle.send(allowed(1)).unwrap();
    held.give(Step::End);
    // The next read is of the connection that was opened again.
    held.in_a_read();
    held.give(Step::Nothing);
    held.in_a_read();
    assert!(wire.written().is_empty());
    assert_eq!(handle.stats().expired, 1);
    handle.send(allowed(2)).unwrap();
    held.give(Step::Nothing);
    held.in_a_read();
    assert_eq!(wire.written(), self::wire(2));
    handle.signal_stop();
}

#[test]
fn no_more_than_the_queue_waits() {
    let (wire, held) = Wire::gated();
    let (handle, rx) = start(wire.clone(), quick_config());
    connected(&rx);
    held.in_a_read();
    for n in 0..8 {
        handle.send(allowed(n)).unwrap();
    }
    assert_eq!(handle.send(allowed(8)), Err(SendError::Busy));
    held.give(Step::Nothing);
    held.in_a_read();
    let all: Vec<u8> = (0..8).flat_map(self::wire).collect();
    assert_eq!(wire.written(), all);
    assert_eq!(handle.stats().sent, 8);
    handle.signal_stop();
}

#[test]
fn a_failed_write_drops_what_waits_and_reading_goes_on() {
    let (wire, held) = Wire::gated();
    wire.failures.store(1, Ordering::Relaxed);
    let (handle, rx) = start(wire.clone(), quick_config());
    connected(&rx);
    held.in_a_read();
    handle.send(allowed(1)).unwrap();
    handle.send(allowed(2)).unwrap();
    held.give(Step::Nothing);
    held.in_a_read();
    // The second would have been written: only the first write fails.
    assert!(wire.written().is_empty());
    assert_eq!((handle.stats().sent, handle.stats().send_failed), (0, 2));
    held.give(Step::Line(good(7)));
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(lines(&events), vec![sentence(7).into_bytes()]);
    assert!(
        !states(&events)
            .iter()
            .any(|s| matches!(s, State::Disconnected(_)))
    );
    handle.signal_stop();
}

#[test]
fn a_write_that_trickles_is_given_up() {
    let wire = Wire {
        trickle: 1,
        ..Wire::default()
    };
    let (handle, rx) = start(wire.clone(), quick_config());
    connected(&rx);
    handle.send(allowed(1)).unwrap();
    stats_when(&handle, |s| s.send_failed == 1);
    assert!(wire.written().len() < self::wire(1).len());
    handle.stop();
}

#[test]
fn nothing_is_taken_once_the_thread_is_told_to_stop() {
    let wire = Wire::default();
    let (handle, rx) = start(wire.clone(), quick_config());
    connected(&rx);
    handle.signal_stop();
    assert_eq!(handle.send(allowed(1)), Err(SendError::NotConnected));
    assert!(wire.written().is_empty());
}

#[test]
fn a_sentence_that_is_taken_in_pieces_in_time_is_written_whole() {
    let wire = Wire {
        pieces: 5,
        ..Wire::default()
    };
    let (handle, rx) = start(wire.clone(), quick_config());
    connected(&rx);
    handle.send(allowed(1)).unwrap();
    let stats = stats_when(&handle, |s| s.sent == 1);
    assert_eq!(stats.send_failed, 0);
    assert_eq!(wire.written(), self::wire(1));
    handle.stop();
}

#[test]
fn a_turn_of_slow_writes_gives_the_reading_its_turn() {
    let (mut wire, held) = Wire::gated();
    wire.write_takes = Duration::from_millis(60);
    let (handle, rx) = start(wire.clone(), quick_config());
    connected(&rx);
    held.in_a_read();
    for n in 0..4 {
        handle.send(allowed(n)).unwrap();
    }
    held.give(Step::Nothing);
    held.in_a_read();
    // Two writes of 60 ms use up the turn; the rest waits for the read.
    let sent = handle.stats().sent;
    assert!((1..4).contains(&sent), "{sent}");
    handle.signal_stop();
}

#[test]
fn a_message_is_written_in_the_frame_of_its_gateway() {
    use ingest::n2k::course::CourseValues;
    use ingest::n2k::gateway::actisense_send_frame;
    use ingest::output::{Decision, Origin, OutputGuard, OutputKind, OutputPolicy};

    let message = || {
        let mut guard = OutputGuard::new(OutputPolicy::default()).unwrap();
        guard.set_enabled(Duration::ZERO, OutputKind::CrossTrackPgn, true);
        let outcome = guard.submit_message(
            Duration::ZERO,
            OutputKind::CrossTrackPgn,
            Origin::Engine,
            Duration::ZERO,
            || CourseValues::CrossTrack {
                sid: 1,
                to_port: 12.0,
            },
        );
        let Decision::Message(message) = outcome.decision else {
            panic!("held: {:?}", outcome.decision);
        };
        message
    };
    let wire = Wire::default();
    let (handle, rx) = start(wire.clone(), quick_config());
    connected(&rx);
    handle.send(message()).unwrap();
    stats_when(&handle, |s| s.sent == 1);
    assert_eq!(wire.written(), actisense_send_frame(&message()));
    handle.stop();
}

// --- SPEC-0157 criterion 6: one that cannot take it ------------------------------------------------

#[test]
fn one_that_is_full_is_an_error_and_the_others_are_still_written() {
    let (stuck, held) = Wire::gated();
    let free = Wire::default();
    let (first, first_rx) = start(stuck, quick_config());
    let (second, second_rx) = start(free.clone(), quick_config());
    connected(&first_rx);
    connected(&second_rx);
    held.in_a_read();
    for n in 0..8 {
        first.send(allowed(n)).unwrap();
    }
    let both = [first, second];
    assert_eq!(send_to_all(&both, allowed(8)), Err(SendError::Busy));
    stats_when(&both[1], |s| s.sent == 1);
    assert_eq!(free.written(), self::wire(8));
    both[0].signal_stop();
}
