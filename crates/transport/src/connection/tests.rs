//! Tests for SPEC-0021 criteria 7, 8 and 10 to 14, with fake endpoints: no socket, no port.

use std::collections::VecDeque;
use std::io::{self, Read};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ingest::stream::baud::BaudConfig;

use super::*;
use crate::testkit::*;

// --- fakes --------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Step {
    Bytes(Vec<u8>),
    Timeout,
    Fail(io::ErrorKind),
    Eof,
}

/// Plays one list of steps per open; when the steps are used up it times out for ever. An open with no
/// list left is refused.
#[derive(Clone)]
struct Scripted {
    kind: Kind,
    sessions: Arc<Mutex<VecDeque<Vec<Step>>>>,
    opens: Arc<Mutex<Vec<Option<u32>>>>,
    refuse_always: bool,
}

impl Scripted {
    fn new(kind: Kind, sessions: Vec<Vec<Step>>) -> Self {
        Self {
            kind,
            sessions: Arc::new(Mutex::new(sessions.into())),
            opens: Arc::default(),
            refuse_always: false,
        }
    }

    fn stream(sessions: Vec<Vec<Step>>) -> Self {
        Self::new(Kind::Stream, sessions)
    }

    fn opens(&self) -> Vec<Option<u32>> {
        self.opens.lock().unwrap().clone()
    }
}

struct ScriptedReader {
    steps: VecDeque<Step>,
}

impl Read for ScriptedReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.steps.pop_front() {
            Some(Step::Bytes(bytes)) => {
                buf[..bytes.len()].copy_from_slice(&bytes);
                Ok(bytes.len())
            }
            Some(Step::Fail(kind)) => Err(kind.into()),
            Some(Step::Eof) => Ok(0),
            Some(Step::Timeout) | None => {
                std::thread::sleep(Duration::from_millis(2));
                Err(io::ErrorKind::TimedOut.into())
            }
        }
    }
}

impl Endpoint for Scripted {
    type Reader = ScriptedReader;

    fn open(&mut self, baud: Option<u32>) -> io::Result<ScriptedReader> {
        self.opens.lock().unwrap().push(baud);
        if self.refuse_always {
            return Err(io::ErrorKind::ConnectionRefused.into());
        }
        match self.sessions.lock().unwrap().pop_front() {
            Some(steps) => Ok(ScriptedReader {
                steps: steps.into(),
            }),
            None => Err(io::ErrorKind::ConnectionRefused.into()),
        }
    }

    fn kind(&self) -> Kind {
        self.kind
    }
}

/// A serial port that gives sentences at one speed and noise (or nothing) at every other.
#[derive(Clone)]
struct FakePort {
    target: u32,
    noisy: bool,
    /// The sentences come with an even parity bit on top of 7 data bits.
    parity: bool,
    /// Fail once, after this sentence has been given.
    fail_after: Option<u32>,
    counter: Arc<AtomicU32>,
    failed: Arc<Mutex<bool>>,
    opens: Arc<Mutex<Vec<Option<u32>>>>,
    set_bauds: Arc<Mutex<Vec<u32>>>,
}

impl FakePort {
    fn new(target: u32, noisy: bool, fail_after: Option<u32>) -> Self {
        Self {
            target,
            noisy,
            parity: false,
            fail_after,
            counter: Arc::default(),
            failed: Arc::default(),
            opens: Arc::default(),
            set_bauds: Arc::default(),
        }
    }
}

struct FakePortReader {
    rate: u32,
    port: FakePort,
}

impl Read for FakePortReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        std::thread::sleep(Duration::from_millis(2));
        if self.rate == self.port.target {
            let done = self.port.counter.load(Ordering::SeqCst);
            let mut failed = self.port.failed.lock().unwrap();
            if self.port.fail_after == Some(done) && !*failed {
                *failed = true;
                return Err(io::ErrorKind::Other.into());
            }
            let n = self.port.counter.fetch_add(1, Ordering::SeqCst) + 1;
            let mut bytes = good(n);
            if self.port.parity {
                for byte in &mut bytes {
                    *byte |= u8::from(byte.count_ones() % 2 == 1) << 7;
                }
            }
            buf[..bytes.len()].copy_from_slice(&bytes);
            Ok(bytes.len())
        } else if self.port.noisy {
            let noise = [0xE6, 0x98, 0x80, 0xFE, 0x0D, 0x0A];
            buf[..noise.len()].copy_from_slice(&noise);
            Ok(noise.len())
        } else {
            Err(io::ErrorKind::TimedOut.into())
        }
    }
}

impl Endpoint for FakePort {
    type Reader = FakePortReader;

    fn open(&mut self, baud: Option<u32>) -> io::Result<FakePortReader> {
        self.opens.lock().unwrap().push(baud);
        Ok(FakePortReader {
            rate: baud.unwrap_or(0),
            port: self.clone(),
        })
    }

    fn set_baud(&mut self, reader: &mut FakePortReader, baud: u32) -> io::Result<()> {
        self.set_bauds.lock().unwrap().push(baud);
        reader.rate = baud;
        Ok(())
    }

    fn kind(&self) -> Kind {
        Kind::Stream
    }
}

fn auto_config() -> Config {
    Config {
        baud: BaudMode::Auto { hint: None },
        detector: BaudConfig {
            window: Duration::from_millis(40),
            ..BaudConfig::default()
        },
        poll: Duration::from_millis(5),
        ..quick_config()
    }
}

fn start<E: Endpoint>(endpoint: E, config: Config) -> (Handle, std::sync::mpsc::Receiver<Event>) {
    let (tx, rx) = channel(256);
    (spawn(1, endpoint, config, Instant::now(), tx).unwrap(), rx)
}

fn stops_within_a_second(handle: Handle) {
    let started = Instant::now();
    handle.stop();
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
}

// --- the loop -----------------------------------------------------------------------------------

#[test]
fn a_stream_that_ends_is_reported_and_opened_again() {
    let endpoint = Scripted::stream(vec![
        vec![Step::Bytes(good(1)), Step::Eof],
        vec![Step::Bytes(good(2))],
    ]);
    let (handle, rx) = start(endpoint.clone(), quick_config());
    let events = collect_until(&rx, |e| count_lines(e) >= 2);
    assert_eq!(
        lines(&events),
        vec![sentence(1).into_bytes(), sentence(2).into_bytes()]
    );
    assert_eq!(
        states(&events),
        vec![
            State::Connecting,
            State::Connected,
            State::Disconnected(Reason::Closed),
            State::Connecting,
            State::Connected,
        ]
    );
    assert_eq!(endpoint.opens(), vec![None, None]);
    handle.stop();
}

#[test]
fn a_failed_read_is_reported_with_its_kind() {
    let endpoint = Scripted::stream(vec![vec![Step::Fail(io::ErrorKind::ConnectionReset)]]);
    let (handle, rx) = start(endpoint, quick_config());
    let events = collect_until(&rx, |e| {
        states(e)
            .iter()
            .any(|s| matches!(s, State::Disconnected(_)))
    });
    assert!(
        states(&events).contains(&State::Disconnected(Reason::ReadFailed(
            io::ErrorKind::ConnectionReset
        )))
    );
    handle.stop();
}

#[test]
fn timeouts_and_interrupts_are_not_errors() {
    let endpoint = Scripted::stream(vec![vec![
        Step::Timeout,
        Step::Fail(io::ErrorKind::WouldBlock),
        Step::Fail(io::ErrorKind::Interrupted),
        Step::Fail(io::ErrorKind::TimedOut),
        Step::Bytes(good(1)),
    ]]);
    let (handle, rx) = start(endpoint, quick_config());
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(lines(&events), vec![sentence(1).into_bytes()]);
    assert_eq!(states(&events), vec![State::Connecting, State::Connected]);
    handle.stop();
}

#[test]
fn an_open_failure_is_reported_with_its_kind_and_retried() {
    let mut endpoint = Scripted::stream(vec![]);
    endpoint.refuse_always = true;
    let (handle, rx) = start(endpoint.clone(), quick_config());
    let events = collect_until(&rx, |e| {
        states(e)
            .iter()
            .filter(|s| matches!(s, State::Disconnected(_)))
            .count()
            >= 3
    });
    assert!(
        states(&events).contains(&State::Disconnected(Reason::OpenFailed(
            io::ErrorKind::ConnectionRefused
        )))
    );
    assert!(endpoint.opens().len() >= 3);
    handle.stop();
}

#[test]
fn a_datagram_is_flushed_and_an_empty_one_is_not_a_close() {
    let endpoint = Scripted::new(
        Kind::Datagram,
        vec![vec![
            Step::Bytes(sentence(1).into_bytes()),
            Step::Bytes(Vec::new()),
            Step::Bytes(sentence(2).into_bytes()),
        ]],
    );
    let (handle, rx) = start(endpoint, quick_config());
    let events = collect_until(&rx, |e| count_lines(e) >= 2);
    assert_eq!(
        lines(&events),
        vec![sentence(1).into_bytes(), sentence(2).into_bytes()]
    );
    assert_eq!(states(&events), vec![State::Connecting, State::Connected]);
    handle.stop();
}

#[test]
fn a_finite_stream_flushes_its_last_line_ends_and_is_not_opened_again() {
    let endpoint = Scripted::new(
        Kind::Finite,
        vec![
            vec![
                Step::Bytes(good(1)),
                Step::Bytes(sentence(2).into_bytes()),
                Step::Eof,
            ],
            vec![Step::Bytes(good(3))],
        ],
    );
    let (handle, rx) = start(endpoint.clone(), quick_config());
    let events = collect_until(&rx, |e| states(e).contains(&State::Ended));
    assert_eq!(
        lines(&events),
        vec![sentence(1).into_bytes(), sentence(2).into_bytes()]
    );
    assert_eq!(
        states(&events),
        vec![State::Connecting, State::Connected, State::Ended]
    );
    let deadline = Instant::now() + Duration::from_secs(1);
    while !handle.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(handle.is_finished());
    assert_eq!(endpoint.opens().len(), 1);
    handle.stop();
}

#[test]
fn events_are_stamped_from_the_origin_the_caller_gave() {
    let origin = Instant::now()
        .checked_sub(Duration::from_secs(100))
        .expect("an origin in the past");
    let endpoint = Scripted::stream(vec![vec![Step::Bytes(good(1))]]);
    let (tx, rx) = channel(16);
    let handle = spawn(1, endpoint, quick_config(), origin, tx).unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    for at in times(&events) {
        assert!(
            at >= Duration::from_secs(100) && at < Duration::from_secs(110),
            "{at:?}"
        );
    }
    handle.stop();
}

// --- criteria 7 and 8: the speed of a serial port ------------------------------------------------

#[test]
fn a_port_with_detected_speed_locks_and_delivers_lines_after_the_lock() {
    let port = FakePort::new(38400, true, Some(6));
    let (handle, rx) = start(port.clone(), auto_config());
    let events = collect_until(&rx, |e| {
        states(e)
            .iter()
            .filter(|s| matches!(s, State::Locked(_)))
            .count()
            >= 2
            && count_lines(e) >= 4
    });
    let got = states(&events);
    assert_eq!(
        got[..3],
        [State::Connecting, State::Connected, State::Locked(38400)],
        "{got:?}"
    );
    // The first three sentences were the lock; the line after it is the fourth.
    let delivered = lines(&events);
    assert_eq!(
        delivered[..3],
        [
            sentence(4).into_bytes(),
            sentence(5).into_bytes(),
            sentence(6).into_bytes()
        ]
    );
    // No line before the lock.
    let first_line = events
        .iter()
        .position(|e| matches!(e, Event::Line { .. }))
        .expect("a line");
    let locked = events
        .iter()
        .position(|e| {
            matches!(
                e,
                Event::State {
                    state: State::Locked(_),
                    ..
                }
            )
        })
        .expect("a lock");
    assert!(locked < first_line);
    // Speeds: opened at 4800, set once to 38400.
    assert_eq!(*port.set_bauds.lock().unwrap(), vec![38400]);
    // The failure after sentence 6 is a loss; the port is opened again at the speed that worked, and
    // locks again.
    assert!(got.contains(&State::Disconnected(Reason::ReadFailed(
        io::ErrorKind::Other
    ))));
    assert_eq!(*port.opens.lock().unwrap(), vec![Some(4800), Some(38400)]);
    assert_eq!(*port.set_bauds.lock().unwrap(), vec![38400]);
    // The sentences of the second lock are 7, 8 and 9; the first line after it is 10.
    assert!(
        delivered.contains(&sentence(10).into_bytes()),
        "{delivered:?}"
    );
    assert!(!delivered.contains(&sentence(7).into_bytes()));
    handle.stop();
}

#[test]
fn a_silent_port_goes_through_the_speeds_and_reports_no_signal() {
    let port = FakePort::new(0, false, None);
    let (handle, rx) = start(port.clone(), auto_config());
    let events = collect_until(&rx, |e| {
        states(e).iter().filter(|s| **s == State::NoSignal).count() >= 2
    });
    handle.stop();
    let got = states(&events);
    assert!(
        got.iter().filter(|s| **s == State::NoSignal).count() >= 2,
        "{got:?}"
    );
    assert!(!got.iter().any(|s| matches!(s, State::Locked(_))));
    let bauds = port.set_bauds.lock().unwrap().clone();
    assert_eq!(bauds[..6], [38400, 9600, 19200, 57600, 115_200, 4800]);
    assert_eq!(count_lines(&events), 0);
}

#[test]
fn a_fixed_speed_port_opens_at_that_speed_and_never_changes_it() {
    let port = FakePort::new(9600, true, None);
    let config = Config {
        baud: BaudMode::Fixed(9600),
        ..quick_config()
    };
    let (handle, rx) = start(port.clone(), config);
    let events = collect_until(&rx, |e| count_lines(e) >= 2);
    assert_eq!(
        lines(&events)[..2],
        [sentence(1).into_bytes(), sentence(2).into_bytes()]
    );
    assert_eq!(*port.opens.lock().unwrap(), vec![Some(9600)]);
    assert!(port.set_bauds.lock().unwrap().is_empty());
    assert!(
        !states(&events)
            .iter()
            .any(|s| matches!(s, State::Locked(_)))
    );
    handle.stop();
}

#[test]
fn a_port_with_a_parity_bit_gives_its_text() {
    let port = FakePort {
        parity: true,
        ..FakePort::new(4800, true, None)
    };
    let (handle, rx) = start(port, auto_config());
    let events = collect_until(&rx, |e| count_lines(e) >= 2);
    assert!(states(&events).contains(&State::Locked(4800)));
    for line in &lines(&events)[..2] {
        assert!(line.starts_with(b"$GPXXX,"), "{line:?}");
        assert!(line.is_ascii(), "{line:?}");
    }
    handle.stop();
}

#[test]
fn a_hint_is_the_speed_the_port_opens_at() {
    let port = FakePort::new(19200, true, None);
    let config = Config {
        baud: BaudMode::Auto { hint: Some(19200) },
        ..auto_config()
    };
    let (handle, rx) = start(port.clone(), config);
    let events = collect_until(&rx, |e| states(e).contains(&State::Locked(19200)));
    assert!(states(&events).contains(&State::Locked(19200)));
    assert_eq!(*port.opens.lock().unwrap(), vec![Some(19200)]);
    assert!(port.set_bauds.lock().unwrap().is_empty());
    handle.stop();
}

// --- criterion 10: stop ------------------------------------------------------------------------

#[test]
fn stop_ends_a_thread_waiting_in_a_read() {
    let (handle, rx) = start(Scripted::stream(vec![vec![]]), quick_config());
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    stops_within_a_second(handle);
}

#[test]
fn stop_ends_a_thread_waiting_for_a_retry() {
    let mut endpoint = Scripted::stream(vec![]);
    endpoint.refuse_always = true;
    let mut config = quick_config();
    config.policy.initial_backoff = Duration::from_secs(30);
    config.policy.max_backoff = Duration::from_secs(30);
    let (handle, rx) = start(endpoint, config);
    collect_until(&rx, |e| {
        states(e)
            .iter()
            .any(|s| matches!(s, State::Disconnected(_)))
    });
    stops_within_a_second(handle);
}

#[test]
fn stop_ends_a_thread_waiting_to_send_a_state() {
    // A channel of one that nobody reads: the second event has to wait for room.
    let (tx, _rx) = channel(1);
    let handle = spawn(
        1,
        Scripted::stream(vec![vec![]]),
        quick_config(),
        Instant::now(),
        tx,
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(100));
    stops_within_a_second(handle);
}

#[test]
fn dropping_the_handle_stops_the_thread() {
    let (handle, rx) = start(Scripted::stream(vec![vec![]]), quick_config());
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    let started = Instant::now();
    drop(handle);
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn signal_stop_ends_the_thread_while_the_handle_is_kept() {
    let (handle, rx) = start(Scripted::stream(vec![vec![]]), quick_config());
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    handle.signal_stop();
    let deadline = Instant::now() + Duration::from_secs(1);
    while !handle.is_finished() {
        assert!(Instant::now() < deadline, "still running");
        std::thread::sleep(Duration::from_millis(1));
    }
}

// --- criteria 11 to 13: a slow consumer, a gone consumer, counters --------------------------------

#[test]
fn a_full_channel_drops_lines_never_states_and_never_stalls() {
    let mut steps: Vec<Step> = (1..=200).map(|n| Step::Bytes(good(n))).collect();
    steps.push(Step::Fail(io::ErrorKind::ConnectionReset));
    let (tx, rx) = channel(1);
    let handle = spawn(
        1,
        Scripted::stream(vec![steps]),
        quick_config(),
        Instant::now(),
        tx,
    )
    .unwrap();
    // Take the two state events, then stop reading until lines have been dropped.
    let first = collect_until(&rx, |e| states(e).contains(&State::Connected));
    assert_eq!(states(&first), vec![State::Connecting, State::Connected]);
    let deadline = Instant::now() + PATIENCE;
    while handle.stats().dropped == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(handle.stats().dropped > 0, "{:?}", handle.stats());
    // The loss is a state, and it must arrive even though the channel was full.
    let rest = collect_until(&rx, |e| {
        states(e)
            .iter()
            .any(|s| matches!(s, State::Disconnected(_)))
    });
    assert!(
        states(&rest).contains(&State::Disconnected(Reason::ReadFailed(
            io::ErrorKind::ConnectionReset
        )))
    );
    // Every line was either delivered or counted.
    let deadline = Instant::now() + PATIENCE;
    while handle.stats().lines + handle.stats().dropped < 200 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let stats = handle.stats();
    assert_eq!(stats.lines + stats.dropped, 200, "{stats:?}");
    assert!(stats.lines < 200);
    handle.stop();
}

#[test]
fn a_gone_receiver_ends_the_thread_at_its_next_event() {
    // The channel cannot say that its receiver is gone; only a send fails (SPEC-0021, Decision 9). So
    // the connection has something to send after the receiver is dropped.
    let mut steps = vec![Step::Timeout; 50];
    steps.push(Step::Bytes(good(1)));
    let (handle, rx) = start(Scripted::stream(vec![steps]), quick_config());
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    drop(rx);
    let deadline = Instant::now() + Duration::from_secs(2);
    while !handle.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(handle.is_finished());
}

#[test]
fn stats_count_bytes_lines_and_what_the_framer_dropped() {
    let mut chunk = b"xx".to_vec();
    chunk.extend(good(1));
    chunk.extend(good(2));
    let total = chunk.len() as u64;
    let (handle, rx) = start(
        Scripted::stream(vec![vec![Step::Bytes(chunk)]]),
        quick_config(),
    );
    collect_until(&rx, |e| count_lines(e) >= 2);
    let stats = stats_when(&handle, |s| s.framer.lines >= 2);
    assert_eq!(stats.bytes, total);
    assert_eq!(stats.lines, 2);
    assert_eq!(stats.dropped, 0);
    assert_eq!(stats.framer.lines, 2);
    assert_eq!(stats.framer.garbage_bytes, 2);
    handle.stop();
}

// --- criterion 14: the configurations --------------------------------------------------------------

#[test]
fn the_configurations_carry_the_numbers_of_the_spec() {
    let tcp = Config::tcp();
    assert_eq!(tcp.policy.silence_timeout, Some(Duration::from_secs(10)));
    assert_eq!(tcp.baud, BaudMode::NotSerial);
    assert_eq!(tcp.poll, Duration::from_millis(100));
    assert_eq!(tcp.policy.initial_backoff, Duration::from_secs(1));
    assert_eq!(tcp.policy.max_backoff, Duration::from_secs(30));

    let udp = Config::udp();
    assert_eq!(udp.policy.silence_timeout, None);
    assert_eq!(udp.baud, BaudMode::NotSerial);

    let fixed = Config::serial(BaudMode::Fixed(4800));
    assert_eq!(fixed.policy.silence_timeout, None);
    assert_eq!(fixed.baud, BaudMode::Fixed(4800));

    let auto = Config::serial(BaudMode::Auto { hint: Some(9600) });
    assert_eq!(auto.policy.silence_timeout, Some(Duration::from_secs(30)));
    assert_eq!(auto.baud, BaudMode::Auto { hint: Some(9600) });
    assert_eq!(auto.detector, BaudConfig::default());

    let log = Config::log();
    assert_eq!(log.policy.silence_timeout, None);
    assert_eq!(log.baud, BaudMode::NotSerial);
}

// --- found by mutation testing ------------------------------------------------------------------

/// A read that ignores its timeout: it says that it has begun, and ends when the test lets it.
struct Block {
    begun: Sender<()>,
    release: Receiver<()>,
}

/// A reader that says when it is dropped, which is when its thread has ended.
struct Flagged {
    inner: ScriptedReader,
    block: Option<Block>,
    gone: Arc<std::sync::atomic::AtomicBool>,
}

impl Read for Flagged {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if let Some(block) = &self.block {
            // The test may have dropped its ends, which releases every later read.
            let _ = block.begun.send(());
            let _ = block.release.recv();
        }
        self.inner.read(buf)
    }
}

impl Drop for Flagged {
    fn drop(&mut self) {
        self.gone.store(true, Ordering::SeqCst);
    }
}

struct FlaggedEndpoint {
    block: Option<Block>,
    gone: Arc<std::sync::atomic::AtomicBool>,
}

impl Endpoint for FlaggedEndpoint {
    type Reader = Flagged;

    fn open(&mut self, _baud: Option<u32>) -> io::Result<Flagged> {
        Ok(Flagged {
            inner: ScriptedReader {
                steps: VecDeque::new(),
            },
            block: self.block.take(),
            gone: Arc::clone(&self.gone),
        })
    }

    fn kind(&self) -> Kind {
        Kind::Stream
    }
}

#[test]
fn stop_returns_when_the_thread_has_ended_not_before() {
    let gone = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let endpoint = FlaggedEndpoint {
        block: None,
        gone: Arc::clone(&gone),
    };
    let (handle, rx) = start(endpoint, quick_config());
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    assert!(!handle.is_finished());
    assert!(!gone.load(Ordering::SeqCst));
    handle.stop();
    assert!(gone.load(Ordering::SeqCst), "the reader outlived the stop");
}

#[test]
fn a_thread_that_ignores_the_read_timeout_is_left_behind_after_two_seconds() {
    let gone = Arc::new(std::sync::atomic::AtomicBool::new(false));
    // The order is set by the test, not by time (#204): the stop comes when the thread is in the read
    // (one that comes before it ends the thread at once), and the read ends when `release` is dropped.
    let (begun, reading) = mpsc::channel();
    let (release, held) = mpsc::channel();
    let endpoint = FlaggedEndpoint {
        block: Some(Block {
            begun,
            release: held,
        }),
        gone: Arc::clone(&gone),
    };
    let (handle, rx) = start(endpoint, quick_config());
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    reading.recv_timeout(PATIENCE).unwrap();
    let started = Instant::now();
    handle.stop();
    let waited = started.elapsed();
    assert!(waited >= Duration::from_millis(1900), "{waited:?}");
    // The patience is 2 s; the rest is room for a loaded machine.
    assert!(waited < Duration::from_secs(10), "{waited:?}");
    assert!(!gone.load(Ordering::SeqCst), "the read was still held");
    // It has been told to stop, and it ends by itself.
    drop(release);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !gone.load(Ordering::SeqCst) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(gone.load(Ordering::SeqCst));
}

#[test]
fn a_retry_waits_for_its_time_and_no_longer_than_that() {
    // A coarse poll must not make the retry late: the wait is the time that is left, at most one poll.
    let mut endpoint = Scripted::stream(vec![]);
    endpoint.refuse_always = true;
    let mut config = quick_config();
    config.poll = Duration::from_secs(1);
    config.policy.initial_backoff = Duration::from_millis(100);
    config.policy.max_backoff = Duration::from_millis(100);
    let (handle, rx) = start(endpoint.clone(), config);
    let events = collect_until(&rx, |e| {
        states(e)
            .iter()
            .filter(|s| matches!(s, State::Disconnected(_)))
            .count()
            >= 2
    });
    let failed: Vec<Duration> = events
        .iter()
        .filter_map(|e| match e {
            Event::State {
                at,
                state: State::Disconnected(_),
                ..
            } => Some(*at),
            _ => None,
        })
        .collect();
    assert_eq!(failed.len(), 2, "{events:?}");
    let gap = failed[1] - failed[0];
    assert!(gap >= Duration::from_millis(95), "{gap:?}");
    assert!(gap < Duration::from_millis(500), "{gap:?}");
    handle.stop();
}

#[test]
fn a_datagram_is_flushed_to_a_receiver_that_is_gone_and_the_thread_ends() {
    let mut steps = vec![Step::Timeout; 50];
    // No line end: only the flush at the end of the datagram makes it a line.
    steps.push(Step::Bytes(sentence(1).into_bytes()));
    let endpoint = Scripted::new(Kind::Datagram, vec![steps]);
    let (handle, rx) = start(endpoint, quick_config());
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    drop(rx);
    let deadline = Instant::now() + Duration::from_secs(2);
    while !handle.is_finished() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(handle.is_finished());
}

#[test]
fn an_endpoint_that_cannot_change_speed_says_so() {
    let mut endpoint = Scripted::stream(vec![vec![]]);
    let mut reader = endpoint.open(None).unwrap();
    let error = endpoint.set_baud(&mut reader, 9600).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Unsupported);
}

#[test]
fn the_jitter_is_a_xorshift_sequence_that_never_reaches_zero() {
    assert_eq!(next_random(1), 270_369);
    assert_eq!(next_random(270_369), 67_634_689);
    assert_eq!(next_random(12_345), 3_336_926_330);
    assert_ne!(next_random(u32::MAX), 0);
}

#[test]
fn the_jitter_steps_its_state_and_gives_the_new_value() {
    let mut state = 1;
    assert_eq!(jitter(&mut state), 270_369);
    assert_eq!(state, 270_369);
    assert_eq!(jitter(&mut state), 67_634_689);
    assert_eq!(state, 67_634_689);
}

#[test]
fn the_seed_differs_by_connection_and_time_and_is_never_zero() {
    assert_eq!(seed(0, 0), 1);
    assert_eq!(seed(1, 0), 2_654_435_761);
    assert_eq!(seed(2, 5), 1_013_904_231);
    assert_eq!(seed(7, 1_000_000), 1_401_622_935);
}

#[test]
fn the_framer_counters_of_every_connection_are_summed() {
    let endpoint = Scripted::stream(vec![
        vec![Step::Bytes(b"xx".to_vec()), Step::Bytes(good(1)), Step::Eof],
        vec![Step::Bytes(b"yyy".to_vec()), Step::Bytes(good(2))],
    ]);
    let (handle, rx) = start(endpoint, quick_config());
    collect_until(&rx, |e| count_lines(e) >= 2);
    let deadline = Instant::now() + PATIENCE;
    while handle.stats().framer.lines < 2 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let framer = handle.stats().framer;
    assert_eq!(framer.lines, 2);
    assert_eq!(framer.garbage_bytes, 5);
    handle.stop();
}

// --- SPEC-0025 criterion 6: the framing setting -------------------------------------------------

#[test]
fn every_config_frames_nmea0183_unless_told_otherwise() {
    use ingest::stream::frame::Framing;
    for config in [
        Config::tcp(),
        Config::udp(),
        Config::serial(BaudMode::Fixed(4800)),
        Config::serial(BaudMode::Auto { hint: None }),
        Config::log(),
    ] {
        assert_eq!(config.framing, Framing::Nmea0183);
    }
}

#[test]
fn with_framing_changes_the_framing_and_nothing_else() {
    use ingest::stream::frame::Framing;
    let plain = Config::udp();
    let text = Config::udp().with_framing(Framing::Text);
    assert_eq!(text.framing, Framing::Text);
    assert_eq!(text.policy.silence_timeout, plain.policy.silence_timeout);
    assert_eq!(text.poll, plain.poll);
    assert_eq!(text.baud, plain.baud);
    assert_eq!(
        text.with_framing(Framing::Nmea0183).framing,
        Framing::Nmea0183
    );
}

// --- SPEC-0029 criterion 9: sentences longer than the standard -----------------------------------

/// A sentence of `len` bytes with a correct checksum, and its line end.
fn long_sentence(len: usize) -> Vec<u8> {
    let body = "X".repeat(len - 4);
    format!("${body}*{:02X}\r\n", ingest::nmea0183::checksum(&body)).into_bytes()
}

#[test]
fn the_sentences_over_the_standard_length_are_counted_over_every_connection() {
    let endpoint = Scripted::stream(vec![
        vec![
            Step::Bytes(long_sentence(90)),
            Step::Bytes(long_sentence(80)),
            Step::Eof,
        ],
        vec![Step::Bytes(long_sentence(81)), Step::Bytes(good(2))],
    ]);
    let (handle, rx) = start(endpoint, quick_config());
    collect_until(&rx, |e| count_lines(e) >= 4);
    let deadline = Instant::now() + PATIENCE;
    while handle.stats().framer.lines < 4 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let framer = handle.stats().framer;
    assert_eq!(framer.lines, 4);
    assert_eq!(framer.over_standard, 2);
    handle.stop();
}

// --- SPEC-0030 criterion 13: an open that has nothing to open yet --------------------------------

/// Answers `WouldBlock` (after a short wait) the given number of times, then opens a reader with one
/// sentence, as a free place of the TCP server does while it waits for a peer.
struct WaitsForAPeer {
    waits: u32,
    opens: Arc<AtomicU32>,
}

impl Endpoint for WaitsForAPeer {
    type Reader = ScriptedReader;

    fn open(&mut self, _: Option<u32>) -> io::Result<ScriptedReader> {
        let n = self.opens.fetch_add(1, Ordering::Relaxed);
        if n < self.waits {
            std::thread::sleep(Duration::from_millis(5));
            return Err(io::ErrorKind::WouldBlock.into());
        }
        Ok(ScriptedReader {
            steps: vec![Step::Bytes(good(1))].into(),
        })
    }

    fn kind(&self) -> Kind {
        Kind::Stream
    }
}

#[test]
fn an_open_that_would_block_is_waited_for_without_a_failure() {
    let opens = Arc::new(AtomicU32::new(0));
    // A policy whose first back-off is a minute: a penalised open would not be tried again in time.
    let mut config = quick_config();
    config.policy.initial_backoff = Duration::from_secs(60);
    config.policy.max_backoff = Duration::from_secs(60);
    let endpoint = WaitsForAPeer {
        waits: 30,
        opens: Arc::clone(&opens),
    };
    let (handle, rx) = start(endpoint, config);
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(count_lines(&events), 1);
    assert_eq!(states(&events), vec![State::Connecting, State::Connected]);
    assert!(opens.load(Ordering::Relaxed) > 30);
    stops_within_a_second(handle);
}

#[test]
fn a_stop_ends_a_connection_that_is_waiting_for_a_peer() {
    let endpoint = WaitsForAPeer {
        waits: u32::MAX,
        opens: Arc::default(),
    };
    let (handle, rx) = start(endpoint, quick_config());
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(
        states(&rx.try_iter().collect::<Vec<_>>()),
        vec![State::Connecting]
    );
    stops_within_a_second(handle);
}
