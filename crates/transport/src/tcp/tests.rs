//! Tests for SPEC-0021 criteria 1 to 4 (TCP client), on the loopback interface.

use std::io::Write;
use std::net::TcpListener;
use std::time::{Duration, Instant};

use super::*;
use crate::connection::{Event, Reason, State, spawn};
use crate::testkit::*;

fn server() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    (listener, address)
}

#[test]
fn lines_arrive_whole_and_in_order_whatever_the_pieces() {
    let (listener, address) = server();
    let (tx, rx) = channel(64);
    let handle = spawn(7, Tcp::new(address), quick_config(), Instant::now(), tx).unwrap();
    let mut peer = accept(&listener);
    let a = sentence(1);
    let b = sentence(2);
    peer.write_all(format!("{a}\r\n{}", &b[..5]).as_bytes())
        .unwrap();
    peer.flush().unwrap();
    std::thread::sleep(Duration::from_millis(40));
    peer.write_all(format!("{}\r\n", &b[5..]).as_bytes())
        .unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 2);
    assert_eq!(states(&events), vec![State::Connecting, State::Connected],);
    assert_eq!(lines(&events), vec![a.into_bytes(), b.into_bytes()]);
    for event in &events {
        match event {
            Event::Line { connection, .. } | Event::State { connection, .. } => {
                assert_eq!(*connection, 7);
            }
        }
    }
    let at = times(&events);
    assert!(at.windows(2).all(|pair| pair[0] <= pair[1]), "{at:?}");
    handle.stop();
}

#[test]
fn a_closed_connection_is_reported_and_opened_again() {
    let (listener, address) = server();
    let (tx, rx) = channel(64);
    let handle = spawn(1, Tcp::new(address), quick_config(), Instant::now(), tx).unwrap();
    let mut first = accept(&listener);
    first.write_all(&good(1)).unwrap();
    drop(first);
    let mut second = accept(&listener);
    second.write_all(&good(2)).unwrap();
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
    handle.stop();
}

#[test]
fn a_refused_connection_is_retried_with_growing_delays() {
    let (listener, address) = server();
    drop(listener);
    let (tx, rx) = channel(64);
    let mut config = quick_config();
    config.policy.initial_backoff = Duration::from_millis(50);
    config.policy.max_backoff = Duration::from_millis(400);
    let handle = spawn(1, Tcp::new(address), config, Instant::now(), tx).unwrap();
    let events = collect_until(&rx, |e| {
        states(e)
            .iter()
            .filter(|s| matches!(s, State::Disconnected(_)))
            .count()
            >= 4
    });
    handle.stop();
    // Only attempts and failures are reported.
    for state in states(&events) {
        assert!(
            matches!(
                state,
                State::Connecting | State::Disconnected(Reason::OpenFailed(_))
            ),
            "{state:?}"
        );
    }
    let failed: Vec<Duration> = events
        .iter()
        .filter_map(|e| match e {
            Event::State {
                at,
                state: State::Disconnected(Reason::OpenFailed(_)),
                ..
            } => Some(*at),
            _ => None,
        })
        .collect();
    assert!(failed.len() >= 4, "{failed:?}");
    let gap = |i: usize| failed[i + 1] - failed[i];
    assert!(gap(0) >= Duration::from_millis(45), "{:?}", gap(0));
    assert!(gap(2) > gap(0) * 2, "{:?} {:?}", gap(0), gap(2));
}

#[test]
fn a_silent_connection_is_closed_and_opened_again() {
    let (listener, address) = server();
    let (tx, rx) = channel(64);
    let mut config = quick_config();
    config.policy.silence_timeout = Some(Duration::from_millis(150));
    let handle = spawn(1, Tcp::new(address), config, Instant::now(), tx).unwrap();
    let _first = accept(&listener);
    let events = collect_until(&rx, |e| {
        states(e).contains(&State::Disconnected(Reason::Silent))
    });
    let connected = events
        .iter()
        .find_map(|e| match e {
            Event::State {
                at,
                state: State::Connected,
                ..
            } => Some(*at),
            _ => None,
        })
        .expect("connected");
    let silent = events
        .iter()
        .find_map(|e| match e {
            Event::State {
                at,
                state: State::Disconnected(Reason::Silent),
                ..
            } => Some(*at),
            _ => None,
        })
        .expect("silent");
    assert!(
        silent - connected >= Duration::from_millis(140),
        "{:?}",
        silent - connected
    );
    assert!(silent - connected < Duration::from_secs(2));
    // And it connects again.
    let _second = accept(&listener);
    handle.stop();
}

#[test]
fn data_keeps_a_connection_from_being_silent() {
    let (listener, address) = server();
    let (tx, rx) = channel(64);
    let mut config = quick_config();
    config.policy.silence_timeout = Some(Duration::from_millis(200));
    let handle = spawn(1, Tcp::new(address), config, Instant::now(), tx).unwrap();
    let mut peer = accept(&listener);
    for n in 0..8 {
        peer.write_all(&good(n)).unwrap();
        std::thread::sleep(Duration::from_millis(60));
    }
    let events = collect_until(&rx, |e| count_lines(e) >= 8);
    assert!(!states(&events).contains(&State::Disconnected(Reason::Silent)));
    handle.stop();
}

#[test]
fn the_connect_timeout_is_three_seconds() {
    assert_eq!(CONNECT_TIMEOUT, Duration::from_secs(3));
}
