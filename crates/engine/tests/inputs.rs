//! Tests for SPEC-0051, criteria 4, 6, 7, 8, 10 and 11: connections over loopback sockets.
//! Every wait has a deadline.

#![allow(clippy::expect_used, clippy::panic)]

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use engine::inputs::Inputs;
use engine::inputs::settings::{Connection, Kind};
use ingest::nmea0183::checksum;
use navcore::store::Key;
use transport::tcp::server::parse_allowlist;
use transport::{Reason, State};

const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";

fn line(body: &str) -> Vec<u8> {
    format!("${body}*{:02X}\r\n", checksum(body)).into_bytes()
}

fn connection(name: &str, kind: Kind) -> Connection {
    Connection {
        name: name.to_owned(),
        kind,
        format: None,
        late: Duration::ZERO,
        transducers: Vec::new(),
    }
}

fn listener() -> (TcpListener, String) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind");
    listener.set_nonblocking(true).expect("nonblocking");
    let address = listener.local_addr().expect("address").to_string();
    (listener, address)
}

/// A port that was free a moment ago, on every interface.
fn free_tcp_port() -> u16 {
    let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).expect("bind");
    listener.local_addr().expect("address").port()
}

fn free_udp_port() -> u16 {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind");
    socket.local_addr().expect("address").port()
}

/// Runs the loop until `done`, or fails after `limit`.
fn run_until(
    inputs: &mut Inputs,
    limit: Duration,
    what: &str,
    mut done: impl FnMut(&Inputs) -> bool,
) {
    let deadline = Instant::now() + limit;
    loop {
        inputs.run_once();
        if done(inputs) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Runs the loop until the connection is accepted on the listener.
fn accept(inputs: &mut Inputs, listener: &TcpListener, limit: Duration) -> TcpStream {
    let mut peer = None;
    run_until(inputs, limit, "a connection to the listener", |_| {
        match listener.accept() {
            Ok((stream, _)) => peer = Some(stream),
            Err(error) => assert_eq!(error.kind(), ErrorKind::WouldBlock),
        }
        peer.is_some()
    });
    let peer = peer.expect("accepted");
    peer.set_nonblocking(false).expect("blocking");
    peer.set_write_timeout(Some(Duration::from_secs(1)))
        .expect("timeout");
    peer
}

fn sources(inputs: &Inputs, path: &str) -> Vec<String> {
    let key = Key::own(path).expect("path");
    inputs
        .pipeline()
        .cell()
        .load()
        .sources(&key, inputs.now())
        .iter()
        .map(|s| s.source.as_str().to_owned())
        .collect()
}

fn state(inputs: &Inputs, index: usize) -> Option<State> {
    inputs.pipeline().statuses().get(index)?.state
}

#[test]
fn an_rmc_over_tcp_is_in_the_snapshot_within_a_second() {
    let (listener, address) = listener();
    let mut inputs = Inputs::start(&[connection("gps", Kind::Tcp(address))]).expect("starts");
    let mut peer = accept(&mut inputs, &listener, Duration::from_secs(3));
    run_until(&mut inputs, Duration::from_secs(1), "connected", |i| {
        state(i, 0) == Some(State::Connected)
    });
    let before = inputs.now();
    peer.write_all(&line(RMC)).expect("write");
    let key = Key::own("navigation.position").expect("path");
    let mut found = None;
    run_until(&mut inputs, Duration::from_secs(1), "a position", |i| {
        found = i.pipeline().cell().load().get(&key, i.now());
        found.is_some()
    });
    let reading = found.expect("a position");
    assert_eq!(reading.source.as_str(), "nmea0183:gps:GPRMC");
    assert!(reading.received >= before && reading.received <= inputs.now());
    assert!(!inputs.is_finished());
}

#[test]
fn a_connection_that_cannot_open_or_is_lost_is_reported_and_retried_alone() {
    let (closed, closed_address) = listener();
    drop(closed);
    let (good, good_address) = listener();
    let mut inputs = Inputs::start(&[
        connection("down", Kind::Tcp(closed_address.clone())),
        connection("gps", Kind::Tcp(good_address)),
    ])
    .expect("an unreachable peer does not stop the start");

    let mut peer = accept(&mut inputs, &good, Duration::from_secs(3));
    run_until(&mut inputs, Duration::from_secs(3), "open failed", |i| {
        matches!(
            state(i, 0),
            Some(State::Disconnected(Reason::OpenFailed(_)))
        )
    });
    peer.write_all(&line(RMC)).expect("write");
    run_until(
        &mut inputs,
        Duration::from_secs(2),
        "the other works",
        |i| sources(i, "navigation.position") == ["nmea0183:gps:GPRMC"],
    );

    // The one that was down is retried and opens once the peer is there.
    let late = TcpListener::bind(&closed_address).expect("bind the free port");
    late.set_nonblocking(true).expect("nonblocking");
    let _late_peer = accept(&mut inputs, &late, Duration::from_secs(10));
    run_until(&mut inputs, Duration::from_secs(2), "connected", |i| {
        state(i, 0) == Some(State::Connected)
    });

    // A lost connection says why and is retried.
    drop(peer);
    run_until(&mut inputs, Duration::from_secs(3), "closed", |i| {
        state(i, 1) == Some(State::Disconnected(Reason::Closed))
    });
    assert_eq!(state(&inputs, 0), Some(State::Connected));
    let _again = accept(&mut inputs, &good, Duration::from_secs(10));
}

#[test]
fn a_server_with_an_ipv6_entry_takes_peers_of_both_families() {
    // Some containers have no IPv6; CI must, so that this is never skipped there.
    if TcpListener::bind("[::1]:0").is_err() {
        assert!(std::env::var_os("CI").is_none(), "CI has no IPv6");
        return;
    }
    let port = free_tcp_port();
    let argument = format!("phone=listen:{port}/::1,127.0.0.1");
    let connections = engine::inputs::settings::parse(&[argument]).expect("settings");
    let mut inputs = Inputs::start(&connections).expect("starts");
    let mut peers: Vec<TcpStream> = ["::1", "127.0.0.1"]
        .iter()
        .map(|host| TcpStream::connect((*host, port)).expect("connect"))
        .collect();
    for peer in &mut peers {
        peer.write_all(&line(RMC)).expect("write");
    }
    run_until(&mut inputs, Duration::from_secs(3), "two sources", |i| {
        let mut got = sources(i, "navigation.position");
        got.sort();
        got == ["nmea0183:phone-1:GPRMC", "nmea0183:phone-2:GPRMC"]
    });
}

#[test]
fn two_devices_on_a_server_are_two_sources() {
    let port = free_tcp_port();
    let allow = parse_allowlist("127.0.0.1").expect("allowlist");
    let (_quiet, address) = listener();
    let mut inputs = Inputs::start(&[
        connection("gps", Kind::Tcp(address)),
        connection("phone", Kind::Listen(port, allow)),
    ])
    .expect("starts");
    assert_eq!(
        inputs.names(),
        ["gps", "phone-1", "phone-2", "phone-3", "phone-4"]
    );
    let mut peers: Vec<TcpStream> = (0..2)
        .map(|_| TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("connect"))
        .collect();
    for peer in &mut peers {
        peer.write_all(&line(RMC)).expect("write");
    }
    run_until(&mut inputs, Duration::from_secs(3), "two sources", |i| {
        let mut got = sources(i, "navigation.position");
        got.sort();
        got == ["nmea0183:phone-1:GPRMC", "nmea0183:phone-2:GPRMC"]
    });
}

#[test]
fn a_server_port_in_use_stops_the_whole_start() {
    let taken = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).expect("bind");
    let port = taken.local_addr().expect("address").port();
    let udp = free_udp_port();
    let first = connection("wifi", Kind::Udp(format!("127.0.0.1:{udp}")));
    drop(Inputs::start(std::slice::from_ref(&first)).expect("the first alone starts"));
    let allow = parse_allowlist("127.0.0.1").expect("allowlist");
    let result = Inputs::start(&[first, connection("phone", Kind::Listen(port, allow))]);
    let error = result.expect_err("the port is taken");
    assert!(error.0.contains("phone"), "{}", error.0);
    let deadline = Instant::now() + Duration::from_secs(2);
    while UdpSocket::bind((Ipv4Addr::LOCALHOST, udp)).is_err() {
        assert!(Instant::now() < deadline, "the first connection still runs");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn the_loop_ticks_the_store_when_no_lines_arrive() {
    let port = free_udp_port();
    let mut inputs = Inputs::start(&[connection("wifi", Kind::Udp(format!("127.0.0.1:{port}")))])
        .expect("starts");
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind");
    let key = Key::own("navigation.headingTrue").expect("path");
    run_until(&mut inputs, Duration::from_secs(3), "a heading", |i| {
        // The listener may not be bound yet, so send until it is heard.
        let _ = sender.send_to(&line("HEHDT,274.07,T"), (Ipv4Addr::LOCALHOST, port));
        i.pipeline().cell().load().selected(&key).is_some()
    });
    // A heading times out after 2 s; only a tick takes the selection away.
    run_until(&mut inputs, Duration::from_secs(4), "a timeout", |i| {
        i.pipeline().cell().load().selected(&key).is_none()
    });
    let start = Instant::now();
    for _ in 0..10 {
        inputs.run_once();
    }
    // Ten turns of at most 50 ms each, with room for a slow machine.
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn lines_dropped_because_the_engine_is_slow_are_counted_by_connection() {
    let (listener, address) = listener();
    let (_quiet, quiet_address) = self::listener();
    let mut inputs = Inputs::start(&[
        connection("fast", Kind::Tcp(address)),
        connection("quiet", Kind::Tcp(quiet_address)),
    ])
    .expect("starts");
    let mut peer = accept(&mut inputs, &listener, Duration::from_secs(3));
    let chunk = line(RMC).repeat(1000);
    let deadline = Instant::now() + Duration::from_secs(10);
    // The loop is not run, so the engine falls behind.
    while inputs.dropped(0) == 0 {
        assert!(Instant::now() < deadline, "no line was counted as dropped");
        peer.write_all(&chunk).expect("write");
    }
    assert_eq!(inputs.dropped(1), 0);
    assert_eq!(inputs.dropped(99), 0);
}

#[test]
fn a_stop_ends_every_connection_thread_within_two_seconds() {
    let (listener, address) = listener();
    let udp = free_udp_port();
    let server = free_tcp_port();
    let (closed, closed_address) = self::listener();
    drop(closed);
    let log = temp_log(
        "stop",
        // An hour between the lines: the replay is waiting when it is stopped.
        &[timed(1_700_000_000, RMC), timed(1_700_003_600, RMC)].concat(),
    );
    let allow = parse_allowlist("127.0.0.1").expect("allowlist");
    let mut inputs = Inputs::start(&[
        connection("gps", Kind::Tcp(address)),
        connection("down", Kind::Tcp(closed_address)),
        connection("wifi", Kind::Udp(format!("127.0.0.1:{udp}"))),
        connection("phone", Kind::Listen(server, allow)),
        connection("trip", Kind::Log(log.clone())),
    ])
    .expect("starts");
    let mut peer = accept(&mut inputs, &listener, Duration::from_secs(3));

    let start = Instant::now();
    drop(inputs);
    assert!(start.elapsed() < Duration::from_secs(2));
    peer.set_read_timeout(Some(Duration::from_secs(2)))
        .expect("timeout");
    let mut byte = [0];
    assert_eq!(peer.read(&mut byte).expect("closed"), 0);
    UdpSocket::bind((Ipv4Addr::LOCALHOST, udp)).expect("the UDP socket is closed");
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, server)).is_err());
    let _ = std::fs::remove_file(log);
}

#[test]
fn the_stop_does_not_wait_for_one_connection_after_another() {
    // Each waits up to 100 ms in a read, so sixty stopped one by one would take seconds.
    let connections: Vec<Connection> = (0..60)
        .map(|i| connection(&format!("u{i}"), Kind::Udp("127.0.0.1:0".to_owned())))
        .collect();
    let mut inputs = Inputs::start(&connections).expect("starts");
    run_until(&mut inputs, Duration::from_secs(5), "all open", |i| {
        (0..60).all(|index| state(i, index) == Some(State::Connected))
    });
    let start = Instant::now();
    drop(inputs);
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn a_log_is_replayed_once_and_then_the_inputs_are_finished() {
    let log = temp_log("once", &line(RMC));
    let mut inputs = Inputs::start(&[connection("trip", Kind::Log(log.clone()))]).expect("starts");
    run_until(
        &mut inputs,
        Duration::from_secs(3),
        "the end",
        Inputs::is_finished,
    );
    assert_eq!(
        sources(&inputs, "navigation.position"),
        ["nmea0183:trip:GPRMC"]
    );
    assert_eq!(state(&inputs, 0), Some(State::Ended));
    assert_eq!(inputs.pipeline().statuses()[0].lines, 1);
    let _ = std::fs::remove_file(log);
}

/// A log line with a tag block time in seconds (SPEC-0020).
fn timed(seconds: u64, body: &str) -> Vec<u8> {
    let tag = format!("c:{seconds}");
    let mut out = format!("\\{tag}*{:02X}\\", checksum(&tag)).into_bytes();
    out.extend(line(body));
    out
}

fn temp_log(name: &str, bytes: &[u8]) -> PathBuf {
    let path = std::env::temp_dir().join(format!("inputs-{}-{name}.log", std::process::id()));
    std::fs::write(&path, bytes).expect("write the log");
    path
}

// SPEC-0065, criterion 4.
#[test]
fn a_gateway_position_over_tcp_is_in_the_snapshot_within_a_second() {
    let (listener, address) = listener();
    let gateway = Connection {
        format: Some(ingest::n2k::stream::GatewayFormat::YachtDevicesRaw),
        ..connection("n2k", Kind::Tcp(address))
    };
    let mut inputs = Inputs::start(&[gateway]).expect("starts");
    let mut peer = accept(&mut inputs, &listener, Duration::from_secs(3));
    run_until(&mut inputs, Duration::from_secs(1), "connected", |i| {
        state(i, 0) == Some(State::Connected)
    });
    peer.write_all(b"17:33:21.108 R 09F80123 80 74 D2 1A 00 17 5B CA\r\n")
        .expect("write");
    let key = Key::own("navigation.position").expect("path");
    let mut found = None;
    run_until(&mut inputs, Duration::from_secs(1), "a position", |i| {
        found = i.pipeline().cell().load().get(&key, i.now());
        found.is_some()
    });
    let reading = found.expect("a position");
    assert_eq!(reading.source.as_str(), "nmea2000:n2k:35:129025");
}

// SPEC-0074, criterion 7.
#[test]
fn a_late_connection_is_stamped_early() {
    let (listener, address) = listener();
    let mut feed = connection("gps", Kind::Tcp(address));
    feed.late = Duration::from_secs(1);
    // A server before it, so that the delay has to be given to the connection after its places.
    let server = connection(
        "phone",
        Kind::Listen(
            free_tcp_port(),
            parse_allowlist("127.0.0.1").expect("allowlist"),
        ),
    );
    let mut inputs = Inputs::start(&[server, feed]).expect("starts");
    let mut peer = accept(&mut inputs, &listener, Duration::from_secs(3));
    run_until(
        &mut inputs,
        Duration::from_secs(3),
        "a second has passed",
        |i| i.now() > navcore::store::Monotonic::from_millis(1100),
    );
    peer.write_all(&line(RMC)).expect("write");
    let key = Key::own("navigation.position").expect("path");
    run_until(&mut inputs, Duration::from_secs(3), "a position", |i| {
        i.pipeline().cell().load().get(&key, i.now()).is_some()
    });
    let reading = inputs
        .pipeline()
        .cell()
        .load()
        .get(&key, inputs.now())
        .expect("position");
    assert!(reading.age >= Duration::from_secs(1), "{:?}", reading.age);
}

// SPEC-0075: an assignment of a server holds for each of its places, and for no connection after it.
#[test]
fn a_server_gives_its_transducers_to_every_place() {
    const FRIDGE: &str = "environment.inside.refrigerator.temperature";
    let port = free_tcp_port();
    let allowlist = parse_allowlist("127.0.0.1").expect("allowlist");
    let mut server = connection("phone", Kind::Listen(port, allowlist));
    server.transducers = ingest::mapping::assigned::Assignment::new('C', "T", FRIDGE)
        .into_iter()
        .collect();
    let mut inputs = Inputs::start(&[server]).expect("starts");
    let mut peers: Vec<TcpStream> = (0..2)
        .map(|_| TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("connect"))
        .collect();
    for peer in &mut peers {
        peer.write_all(&line("IIXDR,C,4,C,T")).expect("write");
    }
    run_until(&mut inputs, Duration::from_secs(3), "both places", |i| {
        sources(i, FRIDGE).len() == 2
    });
    assert_eq!(inputs.assigned_paths(), [FRIDGE]);
}
