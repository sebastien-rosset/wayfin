//! Tests for SPEC-0021 criterion 5 (UDP listener), on the loopback interface.

use std::net::{IpAddr, UdpSocket};
use std::time::Instant;

use ingest::stream::frame::Framing;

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

#[test]
fn text_datagrams_give_their_lines_and_the_last_one_needs_no_end() {
    let address = free_port();
    let (tx, rx) = channel(64);
    let handle = spawn(
        3,
        Udp::new(address.clone()),
        quick_config().with_framing(Framing::Text),
        Instant::now(),
        tx,
    )
    .unwrap();
    let ready = collect_until(&rx, |e| states(e).contains(&State::Connected));
    assert_eq!(states(&ready), vec![State::Connecting, State::Connected]);
    let sender = UdpSocket::bind("127.0.0.1:0").unwrap();
    sender
        .send_to(
            b"17:33:21.108 R 19F51323 01 02\r\n17:33:21.118 R 1 00\r\n",
            &address,
        )
        .unwrap();
    // No line end: the datagram is the end.
    sender
        .send_to(b"A173321.107 23FF7 1F513 01", &address)
        .unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 3);
    assert_eq!(
        lines(&events),
        vec![
            b"17:33:21.108 R 19F51323 01 02".to_vec(),
            b"17:33:21.118 R 1 00".to_vec(),
            b"A173321.107 23FF7 1F513 01".to_vec()
        ]
    );
    handle.stop();
}

// SPEC-0090 criterion 1. The group is in the administratively scoped block, so it leaves no boat.
#[test]
#[cfg_attr(
    target_os = "macos",
    ignore = "GitHub's macOS runners have no route for multicast"
)]
fn lines_sent_to_a_multicast_group_arrive() {
    let port = UdpSocket::bind("0.0.0.0:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let address = format!("239.255.42.99:{port}");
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

    let sender = UdpSocket::bind("0.0.0.0:0").unwrap();
    sender.set_multicast_loop_v4(true).unwrap();
    sender.send_to(&good(1), &address).unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(lines(&events), vec![sentence(1).into_bytes()]);
    handle.stop();
}

// SPEC-0090 criterion 2.
#[test]
fn only_multicast_addresses_are_joined() {
    assert!(multicast("239.1.2.3:10110").is_some());
    assert!(multicast("[ff02::1]:10110").is_some());
    for other in [
        "127.0.0.1:10110",
        "0.0.0.0:10110",
        "localhost:10110",
        "nonsense",
    ] {
        assert!(multicast(other).is_none(), "{other}");
    }
}

/// SPEC-0115, criterion 1.
#[test]
fn a_line_carries_the_address_of_its_sender() {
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
    sender.send_to(&good(1), &address).unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(senders(&events), vec![Some(IpAddr::from([127, 0, 0, 1]))]);
    handle.stop();
}

// --- SPEC-0157: sending ------------------------------------------------------------------------------

#[test]
fn a_sentence_is_sent_to_the_destination_and_lines_keep_arriving() {
    let destination = UdpSocket::bind("127.0.0.1:0").unwrap();
    destination.set_read_timeout(Some(PATIENCE)).unwrap();
    let address = free_port();
    let endpoint = Udp::new(address.clone()).sending_to(destination.local_addr().unwrap());
    let (tx, rx) = channel(64);
    let handle = spawn(1, endpoint, quick_config(), Instant::now(), tx).unwrap();
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    handle.send(allowed(1)).unwrap();
    handle.send(allowed(2)).unwrap();
    let mut got = [0; 128];
    for n in [1, 2] {
        let length = destination.recv(&mut got).unwrap();
        assert_eq!(&got[..length], wire(n), "one datagram each");
    }
    let peer = UdpSocket::bind("127.0.0.1:0").unwrap();
    peer.send_to(&good(3), &address).unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(lines(&events), vec![sentence(3).into_bytes()]);
    assert_eq!(handle.stats().sent, 2);
    handle.stop();
}

#[test]
fn a_destination_that_is_refused_is_a_failed_write_and_reading_goes_on() {
    let address = free_port();
    // A datagram the system refuses to send: to port 0, which Windows takes, or there to no address.
    let refused = if cfg!(windows) {
        "0.0.0.0:9"
    } else {
        "127.0.0.1:0"
    };
    let endpoint = Udp::new(address.clone()).sending_to(refused.parse().unwrap());
    let (tx, rx) = channel(64);
    let handle = spawn(1, endpoint, quick_config(), Instant::now(), tx).unwrap();
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    for n in [1, 2] {
        handle.send(allowed(n)).unwrap();
        stats_when(&handle, |s| s.send_failed == u64::from(n));
    }
    let peer = UdpSocket::bind("127.0.0.1:0").unwrap();
    peer.send_to(&good(3), &address).unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(count_lines(&events), 1);
    handle.stop();
}
