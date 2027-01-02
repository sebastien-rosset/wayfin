//! Tests for SPEC-0021 criteria 1 to 4 (TCP client), on the loopback interface.

use std::io::Write;
use std::net::TcpListener;
use std::time::{Duration, Instant};

use ingest::stream::frame::Framing;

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
    // Longer than one `collect_until`: Windows takes 2 s to report each refused connection.
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut events = Vec::new();
    let failures = |e: &[Event]| {
        states(e)
            .iter()
            .filter(|s| matches!(s, State::Disconnected(_)))
            .count()
    };
    while failures(&events) < 4 && Instant::now() < deadline {
        events.extend(collect_until(&rx, |e| !e.is_empty()));
    }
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
    // By how much longer and not how many times: a refused connection takes Windows 2 s to report,
    // which is part of every gap.
    assert!(
        gap(2) > gap(0) + Duration::from_millis(100),
        "{:?} {:?}",
        gap(0),
        gap(2)
    );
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
    // Far longer than the pause between lines: macOS may sleep 100 ms longer than asked.
    config.policy.silence_timeout = Some(Duration::from_millis(1000));
    let handle = spawn(1, Tcp::new(address), config, Instant::now(), tx).unwrap();
    let mut peer = accept(&listener);
    for n in 0..14 {
        peer.write_all(&good(n)).unwrap();
        std::thread::sleep(Duration::from_millis(100));
    }
    let events = collect_until(&rx, |e| count_lines(e) >= 14);
    assert!(!states(&events).contains(&State::Disconnected(Reason::Silent)));
    handle.stop();
}

#[test]
fn the_connect_timeout_is_three_seconds() {
    assert_eq!(CONNECT_TIMEOUT, Duration::from_secs(3));
}

// --- SPEC-0025 criteria 7 and 8: text framing --------------------------------------------------

const RAW_A: &str = "17:33:21.108 R 19F51323 01 02";
const RAW_B: &str = "17:33:21.118 R 15F80103 01 02 03 04 05 06 07 FF";
const ACTISENSE: &str = "A173321.107 23FF7 1F513 012F3070002F30709F";

fn text_config() -> crate::connection::Config {
    quick_config().with_framing(Framing::Text)
}

#[test]
fn text_lines_arrive_whole_and_in_order_whatever_the_pieces() {
    let (listener, address) = server();
    let (tx, rx) = channel(64);
    let handle = spawn(4, Tcp::new(address), text_config(), Instant::now(), tx).unwrap();
    let mut peer = accept(&listener);
    peer.write_all(format!("{RAW_A}\r\n{}", &RAW_B[..9]).as_bytes())
        .unwrap();
    peer.flush().unwrap();
    std::thread::sleep(Duration::from_millis(40));
    peer.write_all(format!("{}\r\n{ACTISENSE}\n", &RAW_B[9..]).as_bytes())
        .unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 3);
    assert_eq!(
        lines(&events),
        vec![
            RAW_A.as_bytes().to_vec(),
            RAW_B.as_bytes().to_vec(),
            ACTISENSE.as_bytes().to_vec()
        ]
    );
    assert_eq!(states(&events), vec![State::Connecting, State::Connected]);
    handle.stop();
}

#[test]
fn the_default_framing_gives_no_line_for_the_same_bytes() {
    let (listener, address) = server();
    let (tx, rx) = channel(64);
    let handle = spawn(4, Tcp::new(address), quick_config(), Instant::now(), tx).unwrap();
    let mut peer = accept(&listener);
    peer.write_all(format!("{RAW_A}\r\n{ACTISENSE}\r\n").as_bytes())
        .unwrap();
    peer.write_all(&good(9)).unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(lines(&events), vec![sentence(9).into_bytes()]);
    handle.stop();
}

#[test]
fn the_framing_holds_after_a_reconnection() {
    let (listener, address) = server();
    let (tx, rx) = channel(64);
    let handle = spawn(4, Tcp::new(address), text_config(), Instant::now(), tx).unwrap();
    let mut peer = accept(&listener);
    peer.write_all(format!("{RAW_A}\n").as_bytes()).unwrap();
    let _ = collect_until(&rx, |e| count_lines(e) >= 1);
    drop(peer);
    let mut peer = accept(&listener);
    peer.write_all(format!("{RAW_B}\n").as_bytes()).unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(lines(&events), vec![RAW_B.as_bytes().to_vec()]);
    handle.stop();
}

#[test]
fn the_stats_count_text_lines_and_overflows() {
    let (listener, address) = server();
    let (tx, rx) = channel(64);
    let handle = spawn(4, Tcp::new(address), text_config(), Instant::now(), tx).unwrap();
    let mut peer = accept(&listener);
    peer.write_all(format!("{}\n{RAW_A}\n", "x".repeat(2000)).as_bytes())
        .unwrap();
    let _ = collect_until(&rx, |e| count_lines(e) >= 1);
    let stats = stats_when(&handle, |s| s.framer.lines >= 1);
    assert_eq!(stats.lines, 1);
    assert_eq!(stats.framer.overflowed, 1);
    assert_eq!(stats.framer.garbage_bytes, 0);
    handle.stop();
}

#[test]
fn a_tcp_connection_counts_the_sentences_over_the_standard_length() {
    let (listener, address) = server();
    let (tx, rx) = channel(64);
    let handle = spawn(5, Tcp::new(address), quick_config(), Instant::now(), tx).unwrap();
    let mut peer = accept(&listener);
    let body = "X".repeat(96);
    let line = format!("${body}*{:02X}\r\n", ingest::nmea0183::checksum(&body));
    peer.write_all(format!("{line}{line}").as_bytes()).unwrap();
    let _ = collect_until(&rx, |e| count_lines(e) >= 2);
    let stats = stats_when(&handle, |s| s.framer.lines >= 2);
    assert_eq!((stats.framer.lines, stats.framer.over_standard), (2, 2));
    handle.stop();
}

/// SPEC-0115, criterion 1.
#[test]
fn a_line_of_a_stream_carries_no_sender() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let (tx, rx) = channel(64);
    let handle = spawn(
        1,
        Tcp::new(address),
        quick_config(),
        std::time::Instant::now(),
        tx,
    )
    .unwrap();
    let mut peer = accept(&listener);
    std::io::Write::write_all(&mut peer, &good(1)).unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(senders(&events), vec![None]);
    handle.stop();
}

// --- SPEC-0144 criteria 1 and 10: writing ------------------------------------------------------------

#[test]
fn a_sentence_reaches_the_other_end_and_lines_keep_arriving() {
    let (listener, address) = server();
    let (tx, rx) = channel(64);
    let handle = spawn(1, Tcp::new(address), quick_config(), Instant::now(), tx).unwrap();
    let mut peer = accept(&listener);
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    handle.send(allowed(1)).unwrap();
    peer.set_read_timeout(Some(PATIENCE)).unwrap();
    let mut got = vec![0; wire(1).len()];
    std::io::Read::read_exact(&mut peer, &mut got).unwrap();
    assert_eq!(got, wire(1));
    peer.write_all(&good(2)).unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(lines(&events), vec![sentence(2).into_bytes()]);
    handle.stop();
}

#[test]
fn a_write_to_a_peer_that_does_not_read_gives_up() {
    let (listener, address) = server();
    let mut endpoint = Tcp::new(address);
    let reader = endpoint.open(None).unwrap();
    let _peer = accept(&listener);
    let mut writer = endpoint.writer(&reader).unwrap().unwrap();
    let chunk = [b'x'; 4096];
    let deadline = Instant::now() + Duration::from_secs(20);
    // The system's buffers take some megabytes; after that a write has to give up.
    while writer.write(&chunk).is_ok() {
        assert!(Instant::now() < deadline, "the writes never gave up");
    }
}

// --- SPEC-0146: what TCP may hold back ----------------------------------------------------------------

#[test]
fn little_can_wait_in_a_connection() {
    let (listener, address) = server();
    let mut endpoint = Tcp::new(address);
    let reader = endpoint.open(None).unwrap();
    let _peer = accept(&listener);
    let socket = socket2::SockRef::from(&reader);
    assert!(socket.send_buffer_size().unwrap() <= 8 * 1024);
    // A connection that is only read is closed in an orderly way.
    assert_eq!(socket.linger().unwrap(), None);
    let mut writer = endpoint.writer(&reader).unwrap().unwrap();
    writer.write_all(b"x").unwrap();
    // Windows does not report the option back; the next test shows that it acts there.
    #[cfg(not(windows))]
    assert_eq!(socket.linger().unwrap(), Some(Duration::ZERO));
}

#[test]
fn what_has_not_left_is_discarded_when_the_connection_closes() {
    let (listener, address) = server();
    // A small room that the system does not grow, so that it fills and the sender still holds
    // what was written last. macOS otherwise took everything before the close now and then.
    socket2::SockRef::from(&listener)
        .set_recv_buffer_size(4096)
        .unwrap();
    let mut endpoint = Tcp::new(address);
    let reader = endpoint.open(None).unwrap();
    let mut peer = accept(&listener);
    let mut writer = endpoint.writer(&reader).unwrap().unwrap();
    let mut written = 0usize;
    // Until nothing has been taken for a while: one write that times out may only wait for a late
    // acknowledgement, with room still on the other side and nothing left unsent.
    let mut took = Instant::now();
    while took.elapsed() < Duration::from_secs(1) {
        if let Ok(n) = writer.write(&[b'x'; 1024]) {
            written += n;
            took = Instant::now();
        }
    }
    eprintln!(
        "PROBE written={written} rcvbuf={:?} sndbuf={:?}",
        socket2::SockRef::from(&peer).recv_buffer_size(),
        socket2::SockRef::from(&reader).send_buffer_size(),
    );
    // Before the close: macOS refuses an option of a connection that was reset.
    peer.set_read_timeout(Some(PATIENCE)).unwrap();
    drop(writer);
    drop(reader);
    let mut got = 0usize;
    let mut chunk = [0; 4096];
    let end = loop {
        match std::io::Read::read(&mut peer, &mut chunk) {
            Ok(0) => break None,
            Ok(n) => got += n,
            Err(error) => break Some(error.kind()),
        }
    };
    eprintln!("PROBE got={got} end={end:?}");
    // The reset may not reach a macOS peer whose window is full: it is then left with silence. The
    // rest is discarded either way.
    let reset = end == Some(std::io::ErrorKind::ConnectionReset);
    let silent = cfg!(target_os = "macos") && end == Some(std::io::ErrorKind::WouldBlock);
    assert!(reset || silent, "{end:?}");
    assert!(got < written, "{got} of {written} arrived");
}

#[cfg(target_os = "linux")]
#[test]
fn a_peer_that_stops_reading_ends_the_connection() {
    let (listener, address) = server();
    let mut endpoint = Tcp::new(address);
    let reader = endpoint.open(None).unwrap();
    let _peer = accept(&listener);
    assert_eq!(
        socket2::SockRef::from(&reader).tcp_user_timeout().unwrap(),
        Some(Duration::from_secs(3))
    );
    let mut writer = endpoint.writer(&reader).unwrap().unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    // A write that only finds no room says to wait; one on a dropped connection says something else.
    loop {
        match writer.write(&[b'x'; 1024]) {
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(_) => break,
        }
        assert!(
            Instant::now() < deadline,
            "the connection was never dropped"
        );
    }
}
