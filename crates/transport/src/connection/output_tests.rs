//! Tests for SPEC-0144 criteria 3 to 9 (writing to a connection), with a fake endpoint.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ingest::stream::baud::BaudConfig;

use super::*;
use crate::testkit::*;

/// What the fake wire was given, and how it behaves.
#[derive(Clone, Default)]
struct Wire {
    written: Arc<Mutex<Vec<u8>>>,
    /// Writes fail.
    broken: bool,
    /// The endpoint has no way to write.
    read_only: bool,
    /// How long each read takes.
    read_takes: Duration,
    /// The open fails.
    refuse: bool,
    /// Lines that the port gives, one a read.
    lines: Arc<Mutex<VecDeque<Vec<u8>>>>,
    /// The speed at which the port talks; 0 for any.
    speed: u32,
}

impl Wire {
    fn written(&self) -> Vec<u8> {
        self.written.lock().unwrap().clone()
    }
}

struct WireReader {
    wire: Wire,
    speed: u32,
}

impl Read for WireReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        std::thread::sleep(self.wire.read_takes.max(Duration::from_millis(2)));
        if self.wire.speed != 0 {
            if self.speed != self.wire.speed {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let line = good(1);
            buf[..line.len()].copy_from_slice(&line);
            return Ok(line.len());
        }
        match self.wire.lines.lock().unwrap().pop_front() {
            Some(line) => {
                buf[..line.len()].copy_from_slice(&line);
                Ok(line.len())
            }
            None => Err(io::ErrorKind::TimedOut.into()),
        }
    }
}

struct WireWriter(Wire);

impl Write for WireWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0.broken {
            return Err(io::ErrorKind::BrokenPipe.into());
        }
        self.0.written.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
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
            window: Duration::from_millis(100),
            ..BaudConfig::default()
        },
        ..quick_config()
    };
    let (handle, rx) = start(wire.clone(), config);
    connected(&rx);
    assert_eq!(handle.send(allowed(1)), Err(SendError::NotConnected));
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
    let wire = Wire {
        read_takes: SEND_PATIENCE + Duration::from_millis(200),
        ..Wire::default()
    };
    let (handle, rx) = start(wire.clone(), quick_config());
    connected(&rx);
    // The thread is in its first read now, and comes back too late for this one.
    std::thread::sleep(Duration::from_millis(50));
    handle.send(allowed(1)).unwrap();
    let stats = stats_when(&handle, |s| s.expired == 1);
    assert_eq!(stats.sent, 0);
    assert!(wire.written().is_empty());
    handle.stop();
}

#[test]
fn no_more_than_the_queue_waits() {
    let wire = Wire {
        read_takes: Duration::from_millis(300),
        ..Wire::default()
    };
    let (handle, rx) = start(wire.clone(), quick_config());
    connected(&rx);
    std::thread::sleep(Duration::from_millis(50));
    for n in 0..8 {
        handle.send(allowed(n)).unwrap();
    }
    assert_eq!(handle.send(allowed(8)), Err(SendError::Busy));
    stats_when(&handle, |s| s.sent == 8);
    let all: Vec<u8> = (0..8).flat_map(self::wire).collect();
    assert_eq!(wire.written(), all);
    handle.stop();
}

#[test]
fn a_failed_write_drops_what_waits_and_reading_goes_on() {
    let wire = Wire {
        broken: true,
        read_takes: Duration::from_millis(100),
        ..Wire::default()
    };
    let (handle, rx) = start(wire.clone(), quick_config());
    connected(&rx);
    std::thread::sleep(Duration::from_millis(20));
    handle.send(allowed(1)).unwrap();
    handle.send(allowed(2)).unwrap();
    let stats = stats_when(&handle, |s| s.send_failed == 2);
    assert_eq!(stats.sent, 0);
    wire.lines.lock().unwrap().push_back(good(7));
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(lines(&events), vec![sentence(7).into_bytes()]);
    assert!(
        !states(&events)
            .iter()
            .any(|s| matches!(s, State::Disconnected(_)))
    );
    handle.stop();
}

#[test]
fn nothing_waiting_survives_a_stop_of_the_thread() {
    let wire = Wire::default();
    let (handle, rx) = start(wire.clone(), quick_config());
    connected(&rx);
    handle.signal_stop();
    let deadline = Instant::now() + PATIENCE;
    while !handle.is_finished() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(handle.send(allowed(1)), Err(SendError::NotConnected));
}
