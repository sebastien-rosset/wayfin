//! Tests for SPEC-0021 criterion 6 (serial port). The port is one end of a pseudo-terminal pair, so the
//! tests run on Unix only; the detection of the speed is tested with a fake port in `connection::tests`.

#![cfg(unix)]

use std::io::{Read, Write};
use std::time::{Duration, Instant};

use serialport::{SerialPort, TTYPort};

use super::*;
use crate::connection::{BaudMode, Config, Reason, State, spawn};
use crate::testkit::*;

fn config() -> Config {
    Config {
        baud: BaudMode::Fixed(4800),
        ..quick_config()
    }
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "a pseudo-terminal of macOS takes no speed"
)]
fn lines_arrive_from_a_port_at_a_fixed_speed() {
    let (mut master, slave) = TTYPort::pair().unwrap();
    let path = slave.name().unwrap();
    let (tx, rx) = channel(64);
    let handle = spawn(5, Serial::new(path), config(), Instant::now(), tx).unwrap();
    let ready = collect_until(&rx, |e| states(e).contains(&State::Connected));
    assert_eq!(states(&ready), vec![State::Connecting, State::Connected]);
    master
        .write_all(format!("{}\r\n{}\r\n", sentence(1), sentence(2)).as_bytes())
        .unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 2);
    assert_eq!(
        lines(&events),
        vec![sentence(1).into_bytes(), sentence(2).into_bytes()]
    );
    handle.stop();
}

#[test]
fn a_port_that_does_not_exist_is_an_open_failure_and_is_retried() {
    let (tx, rx) = channel(64);
    let handle = spawn(
        5,
        Serial::new("/dev/this-port-does-not-exist"),
        config(),
        Instant::now(),
        tx,
    )
    .unwrap();
    let events = collect_until(&rx, |e| {
        states(e)
            .iter()
            .filter(|s| matches!(s, State::Disconnected(Reason::OpenFailed(_))))
            .count()
            >= 2
    });
    assert!(
        states(&events)
            .iter()
            .filter(|s| matches!(s, State::Disconnected(Reason::OpenFailed(_))))
            .count()
            >= 2
    );
    handle.stop();
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "a pseudo-terminal of macOS takes no speed"
)]
fn the_speed_of_an_open_port_is_changed() {
    let (_master, slave) = TTYPort::pair().unwrap();
    let path = slave.name().unwrap();
    let mut serial = Serial::new(path);
    let mut port = serial.open(Some(4800)).unwrap();
    assert_eq!(port.baud_rate().unwrap(), 4800);
    serial.set_baud(&mut port, 38400).unwrap();
    assert_eq!(port.baud_rate().unwrap(), 38400);
}

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "a pseudo-terminal of macOS takes no speed"
)]
fn what_arrived_at_the_old_speed_is_dropped_when_the_speed_changes() {
    let (mut master, slave) = TTYPort::pair().unwrap();
    let path = slave.name().unwrap();
    let mut serial = Serial::new(path);
    let mut port = serial.open(Some(4800)).unwrap();
    master.write_all(b"read at the wrong speed\n").unwrap();
    // The bytes are in the port before the speed changes, or the test proves nothing.
    let deadline = Instant::now() + Duration::from_secs(10);
    while port.bytes_to_read().unwrap() < 24 {
        assert!(Instant::now() < deadline, "the bytes never arrived");
        std::thread::sleep(Duration::from_millis(1));
    }
    serial.set_baud(&mut port, 38400).unwrap();
    assert_eq!(port.bytes_to_read().unwrap(), 0);
    master.write_all(b"new\n").unwrap();
    let mut buffer = [0u8; 64];
    let read = port.read(&mut buffer).unwrap();
    assert_eq!(&buffer[..read], b"new\n");
}

// SPEC-0090 criterion 4.
#[test]
fn the_list_of_ports_is_sorted_and_has_no_duplicates() {
    let listed = ports();
    let mut expected = listed.clone();
    expected.sort();
    expected.dedup();
    assert_eq!(listed, expected);
}

// --- SPEC-0144 criterion 2: writing ------------------------------------------------------------------

#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "a pseudo-terminal of macOS takes no speed"
)]
fn a_sentence_is_written_to_the_port() {
    let (mut master, slave) = TTYPort::pair().unwrap();
    let path = slave.name().unwrap();
    let (tx, rx) = channel(64);
    let handle = spawn(5, Serial::new(path), config(), Instant::now(), tx).unwrap();
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    handle.send(allowed(1)).unwrap();
    master.set_timeout(PATIENCE).unwrap();
    let mut got = vec![0; wire(1).len()];
    master.read_exact(&mut got).unwrap();
    assert_eq!(got, wire(1));
    master.write_all(&good(2)).unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(lines(&events), vec![sentence(2).into_bytes()]);
    handle.stop();
}

#[test]
fn no_more_than_a_second_of_sentences_waits_in_the_port() {
    assert!(has_room(0, 82));
    assert!(has_room(MAX_BACKLOG - 82, 82));
    assert!(!has_room(MAX_BACKLOG - 81, 82));
    assert!(!has_room(usize::MAX, 82));
}
