//! Tests for SPEC-0030 criteria 1 to 12 (the TCP server), on the loopback interface.

use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use super::*;
use crate::connection::{Config, Event, Handle, Reason, SendError, State, send_to_all, spawn};
use crate::testkit::*;

fn list(text: &str) -> Allowlist {
    parse_allowlist(text).unwrap()
}

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn server(allow: &str, limit: usize) -> TcpServer {
    let mut config = ServerConfig::new(0, list(allow));
    config.limit = limit;
    TcpServer::bind(config).unwrap()
}

/// One connection thread for each place of the server.
fn run(server: &TcpServer) -> (Vec<Handle>, Receiver<Event>) {
    let (tx, rx) = channel(256);
    let origin = Instant::now();
    let handles = server
        .places()
        .into_iter()
        .enumerate()
        .map(|(i, place)| spawn(i as u16, place, quick_config(), origin, tx.clone()).unwrap())
        .collect();
    (handles, rx)
}

fn connect(server: &TcpServer) -> TcpStream {
    TcpStream::connect_timeout(&server.local_addr(), PATIENCE).unwrap()
}

/// Whether the other end has closed the connection (a read gives the end of the stream or an error).
fn is_closed_by_server(peer: &mut TcpStream) -> bool {
    // macOS refuses an option of a connection that was reset already: closed, then.
    if let Err(error) = peer.set_read_timeout(Some(PATIENCE)) {
        return error.kind() == std::io::ErrorKind::InvalidInput;
    }
    let mut buffer = [0u8; 16];
    matches!(peer.read(&mut buffer), Ok(0) | Err(_))
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !done() {
        assert!(Instant::now() < deadline, "waited for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

// --- Criterion 1, 2 and the limit ----------------------------------------------------------------

#[test]
fn an_empty_allowlist_is_an_error() {
    let result = TcpServer::bind(ServerConfig::new(0, Allowlist::default()));
    assert!(matches!(result, Err(ServerError::NoAllowlist)));
    assert!(parse_allowlist("").unwrap().is_empty());
    assert!(parse_allowlist("  ").unwrap().is_empty());
}

#[test]
fn the_default_address_is_loopback() {
    let server = server("127.0.0.1", DEFAULT_LIMIT);
    let address = server.local_addr();
    assert!(address.ip().is_loopback(), "{address}");
    assert_ne!(address.port(), 0);
    assert_eq!(server.places().len(), DEFAULT_LIMIT);
    server.stop();
}

#[test]
fn the_limit_is_between_one_and_sixteen() {
    for bad in [0, MAX_LIMIT + 1, 1000] {
        let mut config = ServerConfig::new(0, list("127.0.0.1"));
        config.limit = bad;
        assert!(
            matches!(TcpServer::bind(config), Err(ServerError::BadLimit(n)) if n == bad),
            "{bad}"
        );
    }
    for good in [1, 4, MAX_LIMIT] {
        let mut config = ServerConfig::new(0, list("127.0.0.1"));
        config.limit = good;
        let server = TcpServer::bind(config).unwrap();
        assert_eq!(server.places().len(), good);
        server.stop();
    }
}

// --- Criterion 3 and 11: the allowlist -----------------------------------------------------------

#[test]
fn allowlist_matches_addresses_and_ranges() {
    let allow = list("10.0.0.7, 192.168.1.0/24, fd00::/8, 2001:db8::1");
    for yes in [
        "10.0.0.7",
        "192.168.1.0",
        "192.168.1.255",
        "fd00::1",
        "fdff:ffff::5",
        "2001:db8::1",
        // An IPv4 address that arrives on an IPv6 socket is compared as IPv4.
        "::ffff:10.0.0.7",
        "::ffff:192.168.1.40",
    ] {
        assert!(allow.allows(ip(yes)), "{yes}");
    }
    for no in [
        "10.0.0.8",
        "10.0.0.6",
        "192.168.0.255",
        "192.168.2.0",
        "fe00::1",
        "2001:db8::2",
        "::ffff:10.0.0.8",
        "::1",
        "127.0.0.1",
    ] {
        assert!(!allow.allows(ip(no)), "{no}");
    }
}

#[test]
fn a_prefix_of_zero_allows_everything_of_its_family_and_a_full_prefix_one_address() {
    let all_v4 = list("0.0.0.0/0");
    assert!(all_v4.allows(ip("1.2.3.4")) && all_v4.allows(ip("::ffff:1.2.3.4")));
    assert!(!all_v4.allows(ip("::1")));
    let all_v6 = list("::/0");
    assert!(all_v6.allows(ip("::1")) && all_v6.allows(ip("fe80::1")));
    assert!(!all_v6.allows(ip("1.2.3.4")));
    let one = list("10.0.0.7/32, fd00::7/128");
    assert!(one.allows(ip("10.0.0.7")) && one.allows(ip("fd00::7")));
    assert!(!one.allows(ip("10.0.0.6")) && !one.allows(ip("fd00::6")));
    // The bits after the prefix do not matter in the entry.
    assert!(list("10.1.2.3/8").allows(ip("10.200.0.1")));
}

#[test]
fn an_ipv4_mapped_entry_is_the_ipv4_one() {
    for (entry, yes, no) in [
        ("::ffff:10.0.0.7", "10.0.0.7", "10.0.0.8"),
        ("::ffff:192.168.1.0/120", "192.168.1.40", "192.168.2.1"),
        ("::ffff:0.0.0.0/96", "1.2.3.4", "::1"),
    ] {
        let allow = list(entry);
        assert!(allow.allows(ip(yes)) && !allow.allows(ip(no)), "{entry}");
        assert!(!allow.has_ipv6(), "{entry}");
    }
}

#[test]
fn an_empty_allowlist_allows_nobody() {
    let none = parse_allowlist("").unwrap();
    assert!(!none.allows(ip("127.0.0.1")) && !none.allows(ip("::1")));
}

#[test]
fn allowlist_text_errors_name_the_entry() {
    for (text, entry) in [
        ("10.0.0.256", "10.0.0.256"),
        ("10.0.0.0/33", "10.0.0.0/33"),
        ("fd00::/129", "fd00::/129"),
        ("10.0.0.0/x", "10.0.0.0/x"),
        ("10.0.0.0/", "10.0.0.0/"),
        ("10.0.0.0/-1", "10.0.0.0/-1"),
        ("localhost", "localhost"),
        ("10.0.0.1,,10.0.0.2", ""),
        ("10.0.0.1, ,10.0.0.2", ""),
        ("10.0.0.1,", ""),
        (",10.0.0.1", ""),
        ("10.0.0.1, not-an-address ,10.0.0.2", "not-an-address"),
    ] {
        let error = parse_allowlist(text).expect_err(text);
        assert_eq!(error.entry, entry, "{text}");
        assert!(!error.reason.is_empty(), "{text}");
    }
}

#[test]
fn a_prefix_that_is_not_digits_is_not_a_number() {
    // `+3` would parse as a number; `-1`, an empty prefix and letters never do. None is a prefix length.
    for text in [
        "10.0.0.0/+3",
        "10.0.0.0/-1",
        "10.0.0.0/",
        "10.0.0.0/x",
        "10.0.0.0/3x",
        "fd00::/ 8",
    ] {
        let error = parse_allowlist(text).expect_err(text);
        assert_eq!(error.reason, "the prefix is not a number", "{text}");
    }
    for text in ["10.0.0.0/33", "fd00::/129", "10.0.0.0/99999999999"] {
        let error = parse_allowlist(text).expect_err(text);
        assert_eq!(
            error.reason, "the prefix is longer than the address",
            "{text}"
        );
    }
}

#[test]
fn a_free_place_waits_for_a_peer_and_then_says_there_is_none_yet() {
    let server = server("127.0.0.1", 1);
    let mut place = server.places().remove(0);
    let started = Instant::now();
    let error = place.open(None).expect_err("no peer");
    let waited = started.elapsed();
    assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock);
    // It waited for a peer (a tenth of a second), and did not spin or hang.
    assert!(waited >= Duration::from_millis(90), "{waited:?}");
    assert!(waited < Duration::from_secs(2), "{waited:?}");
    server.stop();
}

#[test]
fn a_free_place_takes_a_peer_that_arrives_while_it_waits() {
    let server = server("127.0.0.1", 1);
    let address = server.local_addr();
    let mut place = server.places().remove(0);
    let peer = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(30));
        TcpStream::connect(address).unwrap()
    });
    let started = Instant::now();
    // macOS may sleep so long that the peer comes after one wait: the connection loop asks again.
    let mut accepted = loop {
        match place.open(None) {
            Err(error)
                if cfg!(target_os = "macos") && error.kind() == std::io::ErrorKind::WouldBlock => {}
            opened => break opened.expect("a peer"),
        }
        assert!(started.elapsed() < Duration::from_secs(2));
    };
    assert!(started.elapsed() < Duration::from_secs(2));
    let mut peer = peer.join().unwrap();
    peer.write_all(b"ok").unwrap();
    let mut buffer = [0u8; 2];
    accepted.read_exact(&mut buffer).unwrap();
    assert_eq!(&buffer, b"ok");
    server.stop();
}

#[test]
fn allowlist_text_accepts_spaces_around_entries() {
    let allow = list(" 192.168.1.0/24 ,\t10.0.0.7 ");
    assert!(allow.allows(ip("192.168.1.9")) && allow.allows(ip("10.0.0.7")));
    assert!(!allow.is_empty());
}

// --- Criterion 4 to 8: who is accepted, and what happens to them ---------------------------------

#[test]
fn a_peer_not_allowed_is_closed_and_counted() {
    let server = server("10.0.0.0/8", 2);
    let (handles, rx) = run(&server);
    let mut peer = connect(&server);
    let _ = peer.write_all(&good(1));
    assert!(is_closed_by_server(&mut peer));
    wait_for("the refusal to be counted", || {
        server.stats().refused_not_allowed == 1
    });
    std::thread::sleep(Duration::from_millis(100));
    let stats = server.stats();
    assert_eq!(
        (
            stats.accepted,
            stats.refused_not_allowed,
            stats.refused_full
        ),
        (0, 1, 0)
    );
    // Nothing was read from it: no line, and the connection threads never connected.
    let events: Vec<Event> = rx.try_iter().collect();
    assert_eq!(count_lines(&events), 0);
    assert!(!states(&events).contains(&State::Connected));
    assert!(handles.iter().all(|h| h.stats().bytes == 0));
    server.stop();
}

#[test]
fn a_connection_over_the_limit_is_closed_and_counted() {
    let server = server("127.0.0.1", 2);
    let (handles, rx) = run(&server);
    let mut first = connect(&server);
    let mut second = connect(&server);
    first.write_all(&good(1)).unwrap();
    second.write_all(&good(2)).unwrap();
    collect_until(&rx, |e| count_lines(e) >= 2);

    let mut third = connect(&server);
    assert!(is_closed_by_server(&mut third));
    wait_for("the refusal to be counted", || {
        server.stats().refused_full == 1
    });
    let stats = server.stats();
    assert_eq!((stats.accepted, stats.refused_not_allowed), (2, 0));

    // The two that were open are not disturbed.
    first.write_all(&good(3)).unwrap();
    second.write_all(&good(4)).unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 2);
    assert_eq!(count_lines(&events), 2);
    drop(handles);
    server.stop();
}

#[test]
fn a_free_place_takes_the_next_peer() {
    let server = server("127.0.0.1", 1);
    let (handles, rx) = run(&server);
    let mut first = connect(&server);
    first.write_all(&good(1)).unwrap();
    let _ = collect_until(&rx, |e| count_lines(e) >= 1);
    drop(first);
    let _ = collect_until(&rx, |e| {
        states(e).contains(&State::Disconnected(Reason::Closed))
    });

    let mut second = connect(&server);
    second.write_all(&good(2)).unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(lines(&events), vec![sentence(2).into_bytes()]);
    let stats = server.stats();
    assert_eq!((stats.accepted, stats.refused_full), (2, 0));
    drop(handles);
    server.stop();
}

#[test]
fn an_accepted_connection_gives_lines_and_events() {
    let server = server("127.0.0.1", 1);
    let (tx, rx) = channel(64);
    let mut places = server.places();
    let handle = spawn(9, places.remove(0), quick_config(), Instant::now(), tx).unwrap();
    let mut peer = connect(&server);
    let a = sentence(1);
    let b = sentence(2);
    // In pieces, as a stream delivers them.
    peer.write_all(format!("{a}\r\n{}", &b[..5]).as_bytes())
        .unwrap();
    peer.flush().unwrap();
    std::thread::sleep(Duration::from_millis(40));
    peer.write_all(format!("{}\r\n", &b[5..]).as_bytes())
        .unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 2);
    assert_eq!(
        lines(&events),
        vec![a.clone().into_bytes(), b.clone().into_bytes()]
    );
    assert_eq!(states(&events), vec![State::Connecting, State::Connected]);
    drop(peer);
    let events = collect_until(&rx, |e| {
        states(e).contains(&State::Disconnected(Reason::Closed))
    });
    assert!(states(&events).contains(&State::Disconnected(Reason::Closed)));
    let stats = handle.stats();
    assert_eq!(stats.lines, 2);
    assert_eq!(stats.bytes as usize, a.len() + b.len() + 4);
    handle.stop();
    server.stop();
}

#[test]
fn nothing_is_written_to_a_peer() {
    let server = server("127.0.0.1", 1);
    let (handles, rx) = run(&server);
    let mut peer = connect(&server);
    peer.write_all(&good(1)).unwrap();
    peer.write_all(&good(2)).unwrap();
    let _ = collect_until(&rx, |e| count_lines(e) >= 2);
    peer.set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    let mut buffer = [0u8; 64];
    match peer.read(&mut buffer) {
        Ok(n) => panic!("the server wrote {n} bytes to the peer"),
        Err(e) => assert!(
            matches!(
                e.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
            ),
            "{e}"
        ),
    }
    drop(handles);
    server.stop();
}

// --- Criterion 9 and 10: binding and stopping ----------------------------------------------------

#[test]
fn a_port_in_use_is_an_error() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let result = TcpServer::bind(ServerConfig::new(port, list("127.0.0.1")));
    match result {
        Err(ServerError::Bind(error)) => {
            assert_eq!(error.kind(), std::io::ErrorKind::AddrInUse, "{error}");
        }
        other => panic!("expected a bind error, got {other:?}"),
    }
}

#[test]
fn stop_ends_every_thread() {
    let server = server("127.0.0.1", 3);
    let address = server.local_addr();
    let (handles, _rx) = run(&server);
    let mut peer = connect(&server);
    peer.write_all(&good(1)).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    let started = Instant::now();
    server.stop();
    for handle in handles {
        handle.stop();
    }
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    // The listening socket is closed.
    assert!(TcpStream::connect_timeout(&address, Duration::from_millis(500)).is_err());
}

// --- Criterion 12: a flood of refusals -----------------------------------------------------------

#[test]
fn refused_connections_do_not_delay_an_allowed_one() {
    // The server listens on every address of both families. The peer that is allowed comes over IPv4
    // (and arrives as an IPv4-mapped address); the flood comes over IPv6 (`::1`), which is not on the list.
    // A machine without IPv6 (some sandboxes) skips the test; one with it must pass.
    if TcpListener::bind("[::1]:0").is_err() {
        eprintln!("skipped: no IPv6 loopback on this machine");
        return;
    }
    let mut config = ServerConfig::new(0, list("127.0.0.1"));
    config.address = Some(ip("::"));
    let server = TcpServer::bind(config).unwrap();
    let port = server.local_addr().port();
    let (handles, rx) = run(&server);
    for _ in 0..200 {
        if let Ok(mut flood) = TcpStream::connect_timeout(&(ip("::1"), port).into(), PATIENCE) {
            let _ = flood.write_all(b"x");
        }
    }
    let started = Instant::now();
    let mut peer = TcpStream::connect_timeout(&(ip("127.0.0.1"), port).into(), PATIENCE).unwrap();
    peer.write_all(&good(1)).unwrap();
    let events = collect_until(&rx, |e| count_lines(e) >= 1);
    assert_eq!(count_lines(&events), 1);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    assert!(server.stats().refused_not_allowed >= 200);
    drop(handles);
    server.stop();
}

// --- Criterion 14: IPv6 ---------------------------------------------------------------------------

/// Whether this machine has an IPv6 loopback. Some containers have none; CI must have one, so that
/// the test cannot be skipped there without anyone noticing.
fn has_ipv6() -> bool {
    let has = TcpListener::bind("[::1]:0").is_ok();
    assert!(has || std::env::var_os("CI").is_none(), "CI has no IPv6");
    has
}

#[test]
fn an_allowlist_says_whether_it_has_ipv6() {
    assert!(list("10.0.0.7, fd00::/8").has_ipv6());
    assert!(!list("10.0.0.7, 192.168.1.0/24").has_ipv6());
    assert!(!list("").has_ipv6());
}

#[test]
fn every_interface_takes_peers_of_both_families() {
    if !has_ipv6() {
        return;
    }
    let config = |port, allow| ServerConfig {
        address: Some(ip("::")),
        ..ServerConfig::new(port, list(allow))
    };
    let server = TcpServer::bind(config(0, "::1, 127.0.0.1")).unwrap();
    let (_handles, rx) = run(&server);
    let port = server.local_addr().port();
    let mut v6 = TcpStream::connect(("::1", port)).unwrap();
    let mut v4 = TcpStream::connect(("127.0.0.1", port)).unwrap();
    for (peer, number) in [(&mut v6, 1), (&mut v4, 2)] {
        peer.write_all(format!("{}\r\n", sentence(number)).as_bytes())
            .unwrap();
    }
    let events = collect_until(&rx, |e| count_lines(e) >= 2);
    let mut got = lines(&events);
    got.sort();
    let mut expected = vec![sentence(1).into_bytes(), sentence(2).into_bytes()];
    expected.sort();
    assert_eq!(got, expected);
    // The port is taken on both families.
    assert!(matches!(
        TcpServer::bind(config(port, "::1")),
        Err(ServerError::Bind(_))
    ));
}

#[test]
fn a_peer_of_the_family_that_is_not_listed_is_refused() {
    if !has_ipv6() {
        return;
    }
    let server = TcpServer::bind(ServerConfig {
        address: Some(ip("::")),
        ..ServerConfig::new(0, list("::1"))
    })
    .unwrap();
    let mut v4 = TcpStream::connect(("127.0.0.1", server.local_addr().port())).unwrap();
    assert!(is_closed_by_server(&mut v4));
    wait_for("the refusal", || server.stats().refused_not_allowed == 1);
}

#[test]
fn a_port_in_use_on_ipv4_is_an_error_for_every_interface_too() {
    let taken = TcpListener::bind("0.0.0.0:0").unwrap();
    let result = TcpServer::bind(ServerConfig {
        address: Some(ip("::")),
        ..ServerConfig::new(taken.local_addr().unwrap().port(), list("::1"))
    });
    assert!(matches!(result, Err(ServerError::Bind(_))));
}

/// What a system does whose `::` is IPv6 only: two sockets, one server.
#[test]
fn a_server_with_two_sockets_takes_peers_from_both() {
    let first = TcpListener::bind("127.0.0.1:0").unwrap();
    let second = TcpListener::bind("127.0.0.1:0").unwrap();
    let addresses = [first.local_addr().unwrap(), second.local_addr().unwrap()];
    let server =
        TcpServer::serve(first, Some(second), ServerConfig::new(0, list("127.0.0.1"))).unwrap();
    assert_eq!(server.local_addr(), addresses[0]);
    let _peers = addresses.map(|address| TcpStream::connect(address).unwrap());
    wait_for("both peers", || server.stats().accepted == 2);
}

// --- SPEC-0157: writing to clients -------------------------------------------------------------------

fn hears(client: &mut TcpStream, n: u32) {
    client.set_read_timeout(Some(PATIENCE)).unwrap();
    let mut got = vec![0; wire(n).len()];
    client.read_exact(&mut got).unwrap();
    assert_eq!(got, wire(n));
}

#[test]
fn every_client_is_written_a_sentence_once_and_none_is_not_connected() {
    let server = server("127.0.0.1", 3);
    let (handles, rx) = run(&server);
    assert_eq!(
        send_to_all(&handles, allowed(1)),
        Err(SendError::NotConnected)
    );
    let mut clients = vec![connect(&server), connect(&server)];
    let mut connected = 0;
    collect_until(&rx, |e| {
        connected = states(e).iter().filter(|s| **s == State::Connected).count();
        connected == 2
    });
    assert_eq!(connected, 2);
    send_to_all(&handles, allowed(2)).unwrap();
    for client in &mut clients {
        hears(client, 2);
    }
    // One that connects later hears what comes after.
    clients.push(connect(&server));
    collect_until(&rx, |e| states(e).contains(&State::Connected));
    send_to_all(&handles, allowed(3)).unwrap();
    for client in &mut clients {
        hears(client, 3);
    }
    drop(handles);
    server.stop();
}

#[test]
fn a_client_that_says_nothing_is_kept_and_probed() {
    assert_eq!(Config::server().policy.silence_timeout, None);
    let server = server("127.0.0.1", 1);
    let address = server.local_addr();
    let mut place = server.places().remove(0);
    let client = TcpStream::connect(address).unwrap();
    let accepted = place.open(None).expect("a client");
    let socket = socket2::SockRef::from(&accepted.stream);
    assert!(socket.keepalive().unwrap());
    assert!(socket.send_buffer_size().unwrap() <= 8 * 1024);
    #[cfg(target_os = "linux")]
    assert_eq!(
        socket.tcp_user_timeout().unwrap(),
        Some(Duration::from_secs(3))
    );
    assert_eq!(socket.linger().unwrap(), None);
    let mut writer = place.writer(&accepted).unwrap().expect("a writer");
    writer.write_all(b"x").unwrap();
    // Windows does not report the option back; `tcp::tests` shows that it acts there.
    #[cfg(not(windows))]
    assert_eq!(socket.linger().unwrap(), Some(Duration::ZERO));
    drop(client);
    server.stop();
}
