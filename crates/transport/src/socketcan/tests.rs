//! Tests for SPEC-0117 criteria 2 to 5, and SPEC-0251 criteria 7 and 8.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ingest::n2k::candump::{CandumpLine, parse_candump};
use ingest::n2k::{CanId, Frame, Message};
use ingest::output::{Frames, Outgoing};

use super::*;
use crate::connection::{Config, Endpoint, Event, Reason, State, spawn};
use crate::testkit::*;

/// What a scripted bus gives at each read.
type Script = VecDeque<io::Result<Option<Frame>>>;

struct Bus(Script);

impl Source for Bus {
    fn frame(&mut self) -> io::Result<Option<Frame>> {
        self.0.pop_front().unwrap_or_else(|| {
            std::thread::sleep(Duration::from_millis(5));
            Err(io::ErrorKind::WouldBlock.into())
        })
    }
}

fn frame(id: u32, data: &[u8]) -> Frame {
    Frame::new(CanId::new(id).unwrap(), data).unwrap()
}

/// Stamps every line with one time, far from the computer's.
fn clock() -> Clock {
    std::sync::Arc::new(|| Duration::from_secs(1_900_000_000))
}

/// An endpoint whose every open gives the next script.
struct Scripted(VecDeque<Script>);

impl Endpoint for Scripted {
    type Reader = Lines<Bus>;

    fn open(&mut self, _baud: Option<u32>) -> io::Result<Lines<Bus>> {
        let script = self.0.pop_front().ok_or(io::ErrorKind::NotFound)?;
        Ok(Lines::new("can0", Bus(script), clock()))
    }

    fn kind(&self) -> crate::connection::Kind {
        crate::connection::Kind::Stream
    }
}

#[test]
fn each_frame_is_one_candump_line_and_the_rest_are_left_out() {
    let script: Script = [
        Ok(Some(frame(0x19F8_0105, &[1, 2, 3, 4, 5, 6, 7, 8]))),
        Ok(None),
        Ok(Some(frame(0x09F1_0D23, &[]))),
    ]
    .into();
    let mut lines = Lines::new("can0", Bus(script), clock());
    let mut text = Vec::new();
    // A small buffer: a line is handed out in pieces and nothing is lost.
    let mut buffer = [0u8; 7];
    while text.iter().filter(|byte| **byte == b'\n').count() < 2 {
        match lines.read(&mut buffer) {
            Ok(n) => text.extend_from_slice(&buffer[..n]),
            Err(error) => assert_eq!(error.kind(), io::ErrorKind::Interrupted),
        }
    }
    let read: Vec<(u32, Vec<u8>, String)> = std::str::from_utf8(&text)
        .unwrap()
        .lines()
        .map(|line| match parse_candump(line) {
            Ok(CandumpLine::Frame(found)) => {
                assert_eq!(found.time, Some(Duration::from_secs(1_900_000_000)));
                (
                    found.frame.id().raw(),
                    found.frame.data().to_vec(),
                    found.interface.unwrap().to_owned(),
                )
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        read,
        [
            (0x19F8_0105, vec![1, 2, 3, 4, 5, 6, 7, 8], "can0".to_owned()),
            (0x09F1_0D23, vec![], "can0".to_owned()),
        ]
    );
}

#[test]
fn a_failed_read_loses_the_connection_and_it_is_opened_again() {
    let first: Script = [Err(io::ErrorKind::NetworkDown.into())].into();
    let second: Script = [Ok(Some(frame(0x19F8_0105, &[9])))].into();
    let (tx, rx) = channel(64);
    let endpoint = Scripted([first, second].into());
    let handle = spawn(3, endpoint, Config::can(), Instant::now(), tx).unwrap();
    let events = collect_until(&rx, |e| e.iter().any(|e| matches!(e, Event::Line { .. })));
    assert!(
        states(&events).contains(&State::Disconnected(Reason::ReadFailed(
            io::ErrorKind::NetworkDown
        )))
    );
    assert_eq!(lines(&events).len(), 1);
    handle.stop();
}

#[test]
fn a_stop_is_obeyed_when_only_other_frames_arrive() {
    struct Noise;
    impl Source for Noise {
        fn frame(&mut self) -> io::Result<Option<Frame>> {
            Ok(None)
        }
    }
    let mut lines = Lines::new("can0", Noise, clock());
    // Every read comes back, so the loop around it can look at its stop flag.
    let error = lines.read(&mut [0; 64]).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::Interrupted);
}

#[test]
fn a_name_no_interface_can_have_is_refused() {
    for name in ["", "a name", "abcdefghijklmnop"] {
        let error = SocketCan::new(name, clock())
            .open(None)
            .map(|_| ())
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{name}");
    }
}

/// A message of 20 bytes to every device: three frames.
fn long_message() -> Frames {
    let message = Message {
        pgn: 126_996,
        priority: 6,
        source: 100,
        destination: None,
        time: None,
        data: (0..20).collect(),
    };
    Frames::management(&message, 0).unwrap()
}

/// What a sink was given, and how often it says that its queue is full.
#[derive(Clone, Default)]
struct Queue {
    sent: Arc<Mutex<Vec<Frame>>>,
    full: Arc<Mutex<usize>>,
}

impl Sink for Queue {
    fn send(&mut self, frame: &Frame) -> io::Result<()> {
        let mut full = self.full.lock().unwrap();
        if *full > 0 {
            *full -= 1;
            // "No buffer space available", and a write that timed out.
            return Err(if *full % 2 == 0 {
                io::Error::from_raw_os_error(105)
            } else {
                io::ErrorKind::WouldBlock.into()
            });
        }
        self.sent.lock().unwrap().push(*frame);
        Ok(())
    }
}

/// An endpoint that reads nothing and writes to a [`Queue`].
struct Writable(Queue);

impl Endpoint for Writable {
    type Reader = Lines<Bus>;

    fn open(&mut self, _baud: Option<u32>) -> io::Result<Lines<Bus>> {
        Ok(Lines::new("can0", Bus(Script::new()), clock()))
    }

    fn writer(&self, _reader: &Lines<Bus>) -> io::Result<Option<Box<dyn Write + Send>>> {
        Ok(Some(Box::new(Writer(self.0.clone()))))
    }

    fn encode(&self, outgoing: &Outgoing) -> Option<Vec<u8>> {
        encode(outgoing)
    }

    fn kind(&self) -> crate::connection::Kind {
        crate::connection::Kind::Stream
    }
}

/// SPEC-0251, criterion 7.
#[test]
fn a_frame_turned_away_for_lack_of_room_is_written_again_in_its_place() {
    let queue = Queue::default();
    *queue.full.lock().unwrap() = 3;
    let (tx, rx) = channel(64);
    let handle = spawn(
        5,
        Writable(queue.clone()),
        Config::can(),
        Instant::now(),
        tx,
    )
    .unwrap();
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    handle.send(Outgoing::from(long_message())).unwrap();
    let stats = stats_when(&handle, |s| s.sent + s.send_failed > 0);
    assert_eq!((stats.sent, stats.send_failed), (1, 0));
    assert_eq!(*queue.sent.lock().unwrap(), long_message().frames());
    handle.stop();
}

/// SPEC-0251, criterion 7.
#[test]
fn a_queue_that_stays_full_makes_the_write_fail() {
    let queue = Queue::default();
    *queue.full.lock().unwrap() = usize::MAX;
    let (tx, rx) = channel(64);
    let handle = spawn(
        6,
        Writable(queue.clone()),
        Config::can(),
        Instant::now(),
        tx,
    )
    .unwrap();
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    handle.send(Outgoing::from(long_message())).unwrap();
    let stats = stats_when(&handle, |s| s.sent + s.send_failed > 0);
    assert_eq!((stats.sent, stats.send_failed), (0, 1));
    handle.stop();
}

/// SPEC-0251, criterion 9.
#[test]
fn only_frames_are_written_to_a_can_interface() {
    let queue = Queue::default();
    let (tx, rx) = channel(64);
    let handle = spawn(
        8,
        Writable(queue.clone()),
        Config::can(),
        Instant::now(),
        tx,
    )
    .unwrap();
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    handle.send(allowed(1)).unwrap();
    let stats = stats_when(&handle, |s| s.send_failed == 1);
    assert_eq!(stats.sent, 0);
    assert!(queue.sent.lock().unwrap().is_empty());
    handle.stop();
}

/// SPEC-0251, criterion 8.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the virtual interface vcan0; the socketcan workflow makes one"]
fn what_is_written_to_a_virtual_interface_is_read_by_others_and_by_its_own_reader() {
    use socketcan::{CanSocket, EmbeddedFrame, Socket};

    let other = CanSocket::open("vcan0").unwrap();
    other.set_read_timeout(PATIENCE).unwrap();
    let (tx, rx) = channel(64);
    let handle = spawn(
        7,
        SocketCan::new("vcan0", clock()),
        Config::can(),
        Instant::now(),
        tx,
    )
    .unwrap();
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    handle.send(Outgoing::from(long_message())).unwrap();
    for frame in long_message().frames() {
        assert_eq!(other.read_frame().unwrap().data(), frame.data());
    }
    let count = |e: &[Event]| e.iter().filter(|e| matches!(e, Event::Line { .. })).count();
    let events = collect_until(&rx, |e| count(e) == 3);
    let line = String::from_utf8(lines(&events).remove(0)).unwrap();
    assert!(line.contains("vcan0 19F01464#"), "{line}");
    handle.stop();
}

// Criterion 5: `sudo ip link add dev vcan0 type vcan && sudo ip link set up vcan0` first.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "needs the virtual interface vcan0; the socketcan workflow makes one"]
fn a_frame_sent_on_a_virtual_interface_is_read() {
    use socketcan::{CanFrame, CanSocket, EmbeddedFrame, ExtendedId, Socket};

    let (tx, rx) = channel(64);
    let handle = spawn(
        4,
        SocketCan::new("vcan0", clock()),
        Config::can(),
        Instant::now(),
        tx,
    )
    .unwrap();
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    let out = CanSocket::open("vcan0").unwrap();
    let id = ExtendedId::new(0x19F8_0105).unwrap();
    out.write_frame(&CanFrame::new(id, &[1, 2, 3]).unwrap())
        .unwrap();
    let events = collect_until(&rx, |e| e.iter().any(|e| matches!(e, Event::Line { .. })));
    let line = String::from_utf8(lines(&events).remove(0)).unwrap();
    assert!(line.ends_with("vcan0 19F80105#010203"), "{line}");
    handle.stop();
}
