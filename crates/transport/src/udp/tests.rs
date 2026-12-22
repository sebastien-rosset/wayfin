//! Tests for SPEC-0021 criterion 5 (UDP listener), on the loopback interface.

use std::net::UdpSocket;
use std::time::Instant;

use super::*;
use crate::connection::{State, spawn};
use crate::testkit::*;

/// A port that was free a moment ago.
fn free_port() -> String {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    socket.local_addr().unwrap().to_string()
}

#[test]
fn each_datagram_gives_its_lines_and_is_flushed_at_its_end() {
    let address = free_port();
    let (tx, rx) = channel(64);
    let handle = spawn(
        3,
        Udp::new(address.clone()),
        quick_config(),
        Instant::now(),
        tx,
    )
    .unwrap();
    let ready = collect_until(&rx, |e| states(e).contains(&State::Connected));
    assert_eq!(states(&ready), vec![State::Connecting, State::Connected]);

    let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
    let send = |bytes: &[u8]| {
        sender.send_to(bytes, &address).unwrap();
    };
    send(format!("{}\r\n{}\r\n", sentence(1), sentence(2)).as_bytes());
    // No line end: the datagram is the end.
    send(sentence(3).as_bytes());
    // Not glued to the one before.
    send(&good(4));
    send(b"");
    send(b"\xFF\xFE\x80 noise");
    send(&good(5));
    let events = collect_until(&rx, |e| count_lines(e) >= 5);
    let expected: Vec<Vec<u8>> = (1..=5).map(|n| sentence(n).into_bytes()).collect();
    assert_eq!(lines(&events), expected);
    handle.stop();
}

#[test]
fn a_partial_line_does_not_join_the_next_datagram() {
    let address = free_port();
    let (tx, rx) = channel(64);
    let handle = spawn(
        3,
        Udp::new(address.clone()),
        quick_config(),
        Instant::now(),
        tx,
    )
    .unwrap();
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
    let a = sentence(1);
    sender.send_to(&a.as_bytes()[..6], &address).unwrap();
    sender.send_to(&a.as_bytes()[6..], &address).unwrap();
    sender.send_to(&good(2), &address).unwrap();
    let events = collect_until(&rx, |e| lines(e).contains(&sentence(2).into_bytes()));
    // The two halves are not a sentence: the first is a fragment that starts at a `$`, the second has
    // no start and is dropped; neither is the whole.
    assert!(!lines(&events).contains(&a.into_bytes()));
    assert!(lines(&events).contains(&sentence(2).into_bytes()));
    handle.stop();
}

#[test]
fn a_port_in_use_is_an_open_failure_and_is_retried() {
    let taken = UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = taken.local_addr().unwrap().to_string();
    let (tx, rx) = channel(64);
    let handle = spawn(3, Udp::new(address), quick_config(), Instant::now(), tx).unwrap();
    let events = collect_until(&rx, |e| {
        states(e)
            .iter()
            .filter(|s| matches!(s, State::Disconnected(_)))
            .count()
            >= 2
    });
    assert!(
        states(&events)
            .iter()
            .any(|s| matches!(s, State::Disconnected(_)))
    );
    handle.stop();
}
