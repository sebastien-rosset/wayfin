//! Tests for SPEC-0117 criteria 2 to 5.

use std::collections::VecDeque;
use std::io::{self, Read};
use std::time::{Duration, Instant};

use ingest::n2k::candump::{CandumpLine, parse_candump};
use ingest::n2k::{CanId, Frame};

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
