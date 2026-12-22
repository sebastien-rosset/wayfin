//! Tests for SPEC-0021 criterion 6 (serial port). The port is one end of a pseudo-terminal pair, so the
//! tests run on Unix only; the detection of the speed is tested with a fake port in `connection::tests`.

#![cfg(unix)]

use std::io::Write;
use std::time::Instant;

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
fn the_speed_of_an_open_port_is_changed() {
    let (_master, slave) = TTYPort::pair().unwrap();
    let path = slave.name().unwrap();
    let mut serial = Serial::new(path);
    let mut port = serial.open(Some(4800)).unwrap();
    assert_eq!(port.baud_rate().unwrap(), 4800);
    serial.set_baud(&mut port, 38400).unwrap();
    assert_eq!(port.baud_rate().unwrap(), 38400);
}
