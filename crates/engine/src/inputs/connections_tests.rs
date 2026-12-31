//! Tests for SPEC-0051, criteria 4, 6, 7, 8, 10 and 11: connections over loopback sockets.
//! Every wait has a deadline.

#![allow(clippy::expect_used, clippy::panic)]

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use crate::inputs::Inputs;
use crate::inputs::documents::{self, Connection, DIRECTORY, Files, Kind, read_directory};
use engine_api::Key;
use ingest::nmea0183::checksum;
use transport::tcp::server::parse_allowlist;
use transport::{Endpoint, Reason, State};

const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";

fn line(body: &str) -> Vec<u8> {
    format!("${body}*{:02X}\r\n", checksum(body)).into_bytes()
}

fn connection(name: &str, kind: Kind) -> Connection {
    Connection {
        id: name.to_owned(),
        label: name.to_owned(),
        priority: 100,
        enabled: true,
        kind,
        format: None,
        interface: None,
        late: Duration::ZERO,
        transducers: Vec::new(),
        course_output: Vec::new(),
        course_bearings: Default::default(),
        relay: Vec::new(),
        engine_bus: false,
        alert_output: Vec::new(),
        send_to: None,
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
    let mut inputs = Inputs::start(&[connection("gps", Kind::Tcp(address))]);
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
    ]);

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
    let text =
        format!("schema = 1\nkind = \"listen\"\nport = {port}\nallow = [\"::1\", \"127.0.0.1\"]\n");
    let phone = documents::read("phone", &text).expect("a document");
    let mut inputs = Inputs::start(&[phone]);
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
    ]);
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

// SPEC-0077: a port in use is said and tried again, and the other connections work.
#[test]
fn a_server_port_in_use_is_reported_and_retried_while_the_others_run() {
    let taken = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).expect("bind");
    let port = taken.local_addr().expect("address").port();
    let udp = free_udp_port();
    let allow = parse_allowlist("127.0.0.1").expect("allowlist");
    let all = [
        connection("wifi", Kind::Udp(format!("127.0.0.1:{udp}"))),
        connection("phone", Kind::Listen(port, allow)),
    ];
    let mut inputs = Inputs::start(&[]);
    let problems = inputs.apply(&all);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("phone: "), "{problems:?}");
    assert_eq!(inputs.names(), ["wifi"]);
    drop(taken);
    assert!(inputs.apply(&all).is_empty());
    assert_eq!(
        inputs.names(),
        ["wifi", "phone-1", "phone-2", "phone-3", "phone-4"]
    );
}

#[test]
fn the_loop_ticks_the_store_when_no_lines_arrive() {
    let port = free_udp_port();
    let mut inputs = Inputs::start(&[connection("wifi", Kind::Udp(format!("127.0.0.1:{port}")))]);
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
    ]);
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
    ]);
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
    let mut inputs = Inputs::start(&connections);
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
    let mut inputs = Inputs::start(&[connection("trip", Kind::Log(log.clone()))]);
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
    let mut inputs = Inputs::start(&[gateway]);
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
    let mut inputs = Inputs::start(&[server, feed]);
    let mut peer = accept(&mut inputs, &listener, Duration::from_secs(3));
    run_until(
        &mut inputs,
        Duration::from_secs(3),
        "a second has passed",
        |i| i.now() > engine_api::Monotonic::from_millis(1100),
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
    let mut inputs = Inputs::start(&[server]);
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

// --- SPEC-0077: connections that are added, changed and removed while running -----------------------

/// A data directory with a connections folder.
fn data_directory(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("inputs-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join(DIRECTORY)).expect("directory");
    directory
}

fn write(directory: &std::path::Path, id: &str, body: &str) {
    let file = directory.join(DIRECTORY).join(format!("{id}.toml"));
    std::fs::write(file, format!("schema = 1\n{body}\n")).expect("file");
}

fn tcp(address: &str) -> String {
    let (host, port) = address.rsplit_once(':').expect("host:port");
    format!("kind = \"tcp\"\nhost = \"{host}\"\nport = {port}")
}

/// One reading of the directory, applied.
fn look(inputs: &mut Inputs, files: &mut Files, directory: &std::path::Path) {
    let update = files.update(read_directory(directory).expect("reading"));
    assert!(inputs.apply(&update.connections).is_empty());
}

// Criteria 5, 8 and 9.
#[test]
fn a_connection_is_added_changed_and_removed_while_the_others_run() {
    let directory = data_directory("running");
    let (gps, gps_address) = listener();
    let (depth, depth_address) = listener();
    let (moved, moved_address) = listener();
    write(&directory, "gps", &tcp(&gps_address));
    let mut files = Files::default();
    let mut inputs = Inputs::start(&[]);
    look(&mut inputs, &mut files, &directory);
    let mut gps_peer = accept(&mut inputs, &gps, Duration::from_secs(3));

    // Added: applied at the second reading that sees it.
    write(&directory, "depth", &tcp(&depth_address));
    look(&mut inputs, &mut files, &directory);
    assert_eq!(inputs.names(), ["gps"]);
    look(&mut inputs, &mut files, &directory);
    assert_eq!(inputs.names(), ["gps", "depth"]);
    let mut depth_peer = accept(&mut inputs, &depth, Duration::from_secs(3));
    depth_peer
        .write_all(&line("SDDPT,10.5,0.5"))
        .expect("write");
    run_until(&mut inputs, Duration::from_secs(2), "a depth", |i| {
        sources(i, "environment.depth.belowTransducer") == ["nmea0183:depth:SDDPT"]
    });

    // Changed: that one is opened anew, and the other stays connected.
    write(&directory, "depth", &tcp(&moved_address));
    look(&mut inputs, &mut files, &directory);
    look(&mut inputs, &mut files, &directory);
    let key = Key::own("environment.depth.belowTransducer").expect("path");
    run_until(&mut inputs, Duration::from_secs(1), "not live", |i| {
        i.pipeline().cell().load().selected(&key).is_none()
    });
    let _moved_peer = accept(&mut inputs, &moved, Duration::from_secs(3));
    gps_peer
        .write_all(&line(RMC))
        .expect("the old peer is still there");
    run_until(&mut inputs, Duration::from_secs(2), "a position", |i| {
        sources(i, "navigation.position") == ["nmea0183:gps:GPRMC"]
    });
    assert!(gps.accept().is_err(), "the other was not opened again");

    // Removed.
    std::fs::remove_file(directory.join(DIRECTORY).join("gps.toml")).expect("remove");
    look(&mut inputs, &mut files, &directory);
    look(&mut inputs, &mut files, &directory);
    assert_eq!(inputs.names(), ["depth"]);
    let key = Key::own("navigation.position").expect("path");
    run_until(&mut inputs, Duration::from_secs(1), "not live", |i| {
        i.pipeline().cell().load().selected(&key).is_none()
    });
    let _ = std::fs::remove_dir_all(directory);
}

// Criterion 7.
#[test]
fn a_new_priority_or_name_reopens_nothing() {
    let (gps, address) = listener();
    let mut first = connection("gps", Kind::Tcp(address));
    let mut inputs = Inputs::start(std::slice::from_ref(&first));
    let mut peer = accept(&mut inputs, &gps, Duration::from_secs(3));
    first.priority = 5;
    first.label = "Masthead".to_owned();
    assert!(inputs.apply(std::slice::from_ref(&first)).is_empty());
    peer.write_all(&line(RMC)).expect("the same connection");
    run_until(&mut inputs, Duration::from_secs(2), "a position", |i| {
        sources(i, "navigation.position") == ["nmea0183:gps:GPRMC"]
    });
    assert!(gps.accept().is_err());
}

// Criterion 11.
#[test]
fn a_server_removed_and_added_again_listens_again() {
    let port = free_tcp_port();
    let allow = parse_allowlist("127.0.0.1").expect("allowlist");
    let phone = [connection("phone", Kind::Listen(port, allow))];
    let mut inputs = Inputs::start(&phone);
    assert!(inputs.apply(&[]).is_empty());
    assert!(inputs.names().is_empty());
    assert!(inputs.apply(&phone).is_empty());
    let mut peer = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).expect("connect");
    peer.write_all(&line(RMC)).expect("write");
    run_until(&mut inputs, Duration::from_secs(3), "a position", |i| {
        sources(i, "navigation.position") == ["nmea0183:phone-1:GPRMC"]
    });
}

// Criterion 13.
#[test]
fn a_stop_during_a_change_ends_every_thread_within_two_seconds() {
    let (first, first_address) = listener();
    let (_second, second_address) = listener();
    let mut inputs = Inputs::start(&[connection("gps", Kind::Tcp(first_address))]);
    let mut peer = accept(&mut inputs, &first, Duration::from_secs(3));
    assert!(
        inputs
            .apply(&[connection("gps", Kind::Tcp(second_address))])
            .is_empty()
    );
    let start = Instant::now();
    drop(inputs);
    assert!(start.elapsed() < Duration::from_secs(2));
    peer.set_read_timeout(Some(Duration::from_secs(2)))
        .expect("timeout");
    assert_eq!(peer.read(&mut [0]).expect("closed"), 0);
}

// An enabled log is all that can finish; a disabled connection is not opened.
#[test]
fn a_disabled_connection_is_not_opened_and_nothing_to_do_is_not_finished() {
    let (gps, address) = listener();
    let mut off = connection("gps", Kind::Tcp(address));
    off.enabled = false;
    let mut inputs = Inputs::start(&[off]);
    for _ in 0..3 {
        inputs.run_once();
    }
    assert!(inputs.names().is_empty());
    assert!(gps.accept().is_err());
    assert!(!inputs.is_finished());
}

// Criteria 4, 7 and 8, through `apply`.
#[test]
fn apply_gives_the_order_of_preference_and_closes_what_is_disabled() {
    let (first, first_address) = listener();
    let (second, second_address) = listener();
    let mut all = [
        connection("a", Kind::Tcp(first_address)),
        connection("b", Kind::Tcp(second_address)),
    ];
    let mut inputs = Inputs::start(&all);
    let mut a = accept(&mut inputs, &first, Duration::from_secs(3));
    let mut b = accept(&mut inputs, &second, Duration::from_secs(3));
    let key = Key::own("navigation.position").expect("path");
    let selected = |i: &Inputs| {
        let snapshot = i.pipeline().cell().load();
        snapshot.selected(&key).map(|s| s.as_str().to_owned())
    };
    // `a` first and alone: two connections promise no order between their lines, and a `b` that
    // were selected first would hold until the failback time.
    a.write_all(&line(RMC)).expect("write");
    run_until(&mut inputs, Duration::from_secs(2), "a", |i| {
        selected(i).as_deref() == Some("nmea0183:a:GPRMC")
    });
    b.write_all(&line(RMC)).expect("write");
    run_until(&mut inputs, Duration::from_secs(2), "both", |i| {
        sources(i, "navigation.position").len() == 2
    });
    assert_eq!(selected(&inputs).as_deref(), Some("nmea0183:a:GPRMC"));
    all[1].priority = 1;
    assert!(inputs.apply(&all).is_empty());
    run_until(&mut inputs, Duration::from_secs(1), "b", |i| {
        selected(i).as_deref() == Some("nmea0183:b:GPRMC")
    });
    all[1].enabled = false;
    assert!(inputs.apply(&all).is_empty());
    assert_eq!(inputs.names(), ["a"]);
    run_until(&mut inputs, Duration::from_secs(1), "a again", |i| {
        selected(i).as_deref() == Some("nmea0183:a:GPRMC")
    });
    b.set_read_timeout(Some(Duration::from_secs(2)))
        .expect("timeout");
    assert_eq!(b.read(&mut [0]).expect("closed"), 0);
}

/// SPEC-0145: the course goes out of the connection that was chosen, and a connection that is lost is
/// cautioned while the position is still good.
#[test]
fn the_course_is_written_to_the_chosen_connection_and_its_loss_is_cautioned() {
    use crate::inputs::course_output::CourseSentence;

    let (gps_listener, gps_address) = listener();
    let (pilot_listener, pilot_address) = listener();
    let mut inputs = Inputs::start(&[
        connection("gps", Kind::Tcp(gps_address)),
        connection("pilot", Kind::Tcp(pilot_address)),
    ]);
    let mut gps = accept(&mut inputs, &gps_listener, Duration::from_secs(3));
    let mut pilot = accept(&mut inputs, &pilot_listener, Duration::from_secs(3));
    gps.write_all(&line(RMC)).expect("write");
    run_until(&mut inputs, Duration::from_secs(2), "a position", |i| {
        !sources(i, "navigation.position").is_empty()
    });
    run_until(&mut inputs, Duration::from_secs(2), "connected", |i| {
        state(i, 1) == Some(State::Connected)
    });
    inputs
        .choose_course_output(Some((1, vec![CourseSentence::Xte])))
        .expect("an output");
    steer(&mut inputs);
    run_until(&mut inputs, Duration::from_secs(1), "a tick", |_| true);
    pilot
        .set_read_timeout(Some(Duration::from_secs(2)))
        .expect("timeout");
    let mut got = [0; 6];
    pilot.read_exact(&mut got).expect("a sentence");
    assert_eq!(&got, b"$ECXTE");
    assert!(!output_cautioned(&inputs));

    drop(pilot);
    drop(pilot_listener);
    let mut fed = Instant::now();
    run_until(&mut inputs, Duration::from_secs(5), "the caution", |i| {
        if fed.elapsed() > Duration::from_millis(500) {
            fed = Instant::now();
            gps.write_all(&line(RMC)).expect("write");
        }
        output_cautioned(i)
    });
    assert!(inputs.pipeline().fresh_position(inputs.now()).is_some());
}

fn steer(inputs: &mut Inputs) {
    let to = engine_api::CoursePoint {
        position: geodesy::Position::from_degrees(48.2, 11.6).expect("position"),
        name: "MARK".to_owned(),
    };
    inputs
        .navigate(|navigator, from, alerts, now| navigator.go_to(to, from, alerts, now))
        .expect("a course");
}

fn output_cautioned(inputs: &Inputs) -> bool {
    use crate::inputs::course_output::OUTPUT_STOPPED;
    inputs.pipeline().alerts().load().iter().any(|alert| {
        alert.identity.kind == OUTPUT_STOPPED && alert.condition == engine_api::Condition::Active
    })
}

/// SPEC-0145, criteria 7 and 9: a log that is open stops the output, and only a TCP client or a
/// serial port can be chosen.
#[test]
fn an_open_log_stops_the_output_and_a_listener_cannot_be_chosen() {
    use crate::inputs::course_output::CourseSentence;

    let (gps_listener, gps_address) = listener();
    let log = std::env::temp_dir().join(format!("course-output-{}.log", std::process::id()));
    std::fs::write(&log, line(RMC)).expect("write the log");
    let udp = format!("127.0.0.1:{}", free_udp_port());
    let mut inputs = Inputs::start(&[
        connection("pilot", Kind::Tcp(gps_address)),
        connection("replay", Kind::Log(log.clone())),
        connection("udp", Kind::Udp(udp)),
    ]);
    let mut peer = accept(&mut inputs, &gps_listener, Duration::from_secs(3));
    assert!(
        inputs
            .choose_course_output(Some((2, vec![CourseSentence::Xte])))
            .is_err()
    );
    inputs
        .choose_course_output(Some((0, vec![CourseSentence::Xte])))
        .expect("an output");
    peer.write_all(&line(RMC)).expect("write");
    run_until(&mut inputs, Duration::from_secs(2), "a position", |i| {
        !sources(i, "navigation.position").is_empty()
    });
    steer(&mut inputs);
    run_until(&mut inputs, Duration::from_secs(1), "the caution", |i| {
        output_cautioned(i)
    });
    peer.set_read_timeout(Some(Duration::from_millis(300)))
        .expect("timeout");
    assert!(peer.read(&mut [0; 1]).is_err(), "nothing is written");
    let _ = std::fs::remove_file(log);
}

// --- SPEC-0147: the output is chosen by the connection's document -------------------------------------

fn steering_connection(name: &str, address: &str, priority: u16) -> Connection {
    use crate::inputs::course_output::CourseSentence;

    Connection {
        priority,
        course_output: vec![CourseSentence::Xte],
        relay: Vec::new(),
        alert_output: Vec::new(),
        ..connection(name, Kind::Tcp(address.to_owned()))
    }
}

/// Reads for up to `wait`; whether an XTE of ours arrived.
fn hears_the_course(peer: &mut TcpStream, wait: Duration) -> bool {
    peer.set_read_timeout(Some(wait)).expect("timeout");
    let mut got = [0; 6];
    peer.read_exact(&mut got).is_ok() && &got == b"$ECXTE"
}

/// Runs for a while, with a fresh position all along.
fn run_with_fixes(inputs: &mut Inputs, gps: &mut TcpStream, for_how_long: Duration) {
    let end = Instant::now() + for_how_long;
    let mut fed: Option<Instant> = None;
    while Instant::now() < end {
        if fed.is_none_or(|fed| fed.elapsed() > Duration::from_millis(300)) {
            fed = Some(Instant::now());
            gps.write_all(&line(RMC)).expect("write");
        }
        inputs.run_once();
    }
}

#[test]
fn the_document_of_a_connection_switches_its_output_on_and_off() {
    let (gps_listener, gps_address) = listener();
    let (pilot_listener, pilot_address) = listener();
    let gps_connection = connection("gps", Kind::Tcp(gps_address));
    let off = connection("pilot", Kind::Tcp(pilot_address.clone()));
    let on = steering_connection("pilot", &pilot_address, 100);
    let mut inputs = Inputs::start(&[gps_connection.clone(), off.clone()]);
    let mut gps = accept(&mut inputs, &gps_listener, Duration::from_secs(3));
    let mut pilot = accept(&mut inputs, &pilot_listener, Duration::from_secs(3));
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
    steer(&mut inputs);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(500));
    assert!(!hears_the_course(&mut pilot, Duration::from_millis(100)));

    assert!(inputs.apply(&[gps_connection.clone(), on]).is_empty());
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
    assert!(hears_the_course(&mut pilot, Duration::from_secs(2)));

    assert!(inputs.apply(&[gps_connection, off]).is_empty());
    assert_eq!(inputs.pipeline().course_output(), None);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
    assert!(!output_cautioned(&inputs));
}

#[test]
fn only_the_preferred_of_two_is_written_to_and_the_other_is_named() {
    let (first_listener, first_address) = listener();
    let (second_listener, second_address) = listener();
    let second = steering_connection("second", &second_address, 200);
    let first = steering_connection("first", &first_address, 50);
    let mut inputs = Inputs::start(&[]);
    let problems = inputs.apply(&[second, first]);
    assert!(
        problems.len() == 1
            && problems
                .iter()
                .all(|p| p.starts_with("second: course_output")),
        "{problems:?}"
    );
    let _first = accept(&mut inputs, &first_listener, Duration::from_secs(3));
    let _second = accept(&mut inputs, &second_listener, Duration::from_secs(3));
    let chosen = inputs.pipeline().course_output().expect("chosen");
    let name = inputs
        .connections()
        .into_iter()
        .find(|(id, _)| *id == chosen)
        .map(|(_, name)| name);
    assert_eq!(name.as_deref(), Some("first"));
}

#[test]
fn the_output_follows_its_connection_when_it_is_opened_anew() {
    let (gps_listener, gps_address) = listener();
    let (old_listener, old_address) = listener();
    let (new_listener, new_address) = listener();
    let gps_connection = connection("gps", Kind::Tcp(gps_address));
    let mut inputs = Inputs::start(&[
        gps_connection.clone(),
        steering_connection("pilot", &old_address, 100),
    ]);
    let mut gps = accept(&mut inputs, &gps_listener, Duration::from_secs(3));
    let _old = accept(&mut inputs, &old_listener, Duration::from_secs(3));
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
    steer(&mut inputs);
    inputs.apply(&[
        gps_connection,
        steering_connection("pilot", &new_address, 100),
    ]);
    let mut new = accept(&mut inputs, &new_listener, Duration::from_secs(3));
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(1500));
    assert!(hears_the_course(&mut new, Duration::from_secs(2)));
}

#[test]
fn a_chosen_connection_that_cannot_be_reached_is_cautioned_and_no_other_is_written_to() {
    let (gps_listener, gps_address) = listener();
    let (closed, closed_address) = listener();
    drop(closed);
    let (spare_listener, spare_address) = listener();
    let gps_connection = connection("gps", Kind::Tcp(gps_address));
    let pilot = steering_connection("pilot", &closed_address, 50);
    let spare = steering_connection("spare", &spare_address, 200);
    let mut inputs = Inputs::start(&[gps_connection, pilot, spare]);
    let mut gps = accept(&mut inputs, &gps_listener, Duration::from_secs(3));
    let mut other = accept(&mut inputs, &spare_listener, Duration::from_secs(3));
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
    steer(&mut inputs);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(1500));
    assert!(output_cautioned(&inputs));
    assert!(!hears_the_course(&mut other, Duration::from_millis(200)));
}

/// Whatever takes the field away, nothing more is written once it is applied.
#[test]
fn a_connection_that_is_disabled_or_removed_is_written_to_no_more() {
    let disabled = |mut pilot: Connection| {
        pilot.enabled = false;
        vec![pilot]
    };
    let removed = |_: Connection| Vec::new();
    for change in [
        &disabled as &dyn Fn(Connection) -> Vec<Connection>,
        &removed,
    ] {
        let (gps_listener, gps_address) = listener();
        let (pilot_listener, pilot_address) = listener();
        let gps_connection = connection("gps", Kind::Tcp(gps_address));
        let pilot = steering_connection("pilot", &pilot_address, 100);
        let mut inputs = Inputs::start(&[gps_connection.clone(), pilot.clone()]);
        let mut gps = accept(&mut inputs, &gps_listener, Duration::from_secs(3));
        let mut peer = accept(&mut inputs, &pilot_listener, Duration::from_secs(3));
        run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
        steer(&mut inputs);
        run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(500));
        assert!(hears_the_course(&mut peer, Duration::from_secs(2)));

        let mut wanted = vec![gps_connection];
        wanted.extend(change(pilot));
        assert!(inputs.apply(&wanted).is_empty());
        run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(1500));
        assert!(!output_cautioned(&inputs));
        // What was sent before is read; the connection then ends, with nothing after.
        peer.set_read_timeout(Some(Duration::from_secs(2)))
            .expect("timeout");
        let mut rest = Vec::new();
        let _ = peer.read_to_end(&mut rest);
        assert!(rest.len() < 200, "{}", String::from_utf8_lossy(&rest));
    }
}

#[test]
fn only_the_preferred_of_two_hears_the_course() {
    let (gps_listener, gps_address) = listener();
    let (first_listener, first_address) = listener();
    let (second_listener, second_address) = listener();
    let gps_connection = connection("gps", Kind::Tcp(gps_address));
    let first = steering_connection("pilot", &first_address, 50);
    let second = steering_connection("spare", &second_address, 200);
    let mut inputs = Inputs::start(&[gps_connection, first, second]);
    let mut gps = accept(&mut inputs, &gps_listener, Duration::from_secs(3));
    let mut chosen = accept(&mut inputs, &first_listener, Duration::from_secs(3));
    let mut other = accept(&mut inputs, &second_listener, Duration::from_secs(3));
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
    steer(&mut inputs);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(500));
    assert!(hears_the_course(&mut chosen, Duration::from_secs(2)));
    assert!(!hears_the_course(&mut other, Duration::from_millis(300)));
}

#[test]
fn another_list_of_sentences_takes_effect_on_the_open_connection() {
    let (gps_listener, gps_address) = listener();
    let (pilot_listener, pilot_address) = listener();
    let gps_connection = connection("gps", Kind::Tcp(gps_address));
    let mut pilot = steering_connection("pilot", &pilot_address, 100);
    let mut inputs = Inputs::start(&[gps_connection.clone(), pilot.clone()]);
    let mut gps = accept(&mut inputs, &gps_listener, Duration::from_secs(3));
    let mut peer = accept(&mut inputs, &pilot_listener, Duration::from_secs(3));
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
    steer(&mut inputs);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(500));
    assert!(hears_the_course(&mut peer, Duration::from_secs(2)));

    pilot.course_output = vec![crate::inputs::CourseSentence::Bod];
    assert!(inputs.apply(&[gps_connection, pilot]).is_empty());
    // Read past what was sent before the change.
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
    peer.set_read_timeout(Some(Duration::from_millis(50)))
        .expect("timeout");
    let mut buffer = [0; 4096];
    while matches!(peer.read(&mut buffer), Ok(n) if n > 0) {}
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(1500));
    peer.set_read_timeout(Some(Duration::from_secs(2)))
        .expect("timeout");
    let read = peer.read(&mut buffer).expect("still written to");
    let text = String::from_utf8_lossy(&buffer[..read]);
    assert!(text.contains("BOD,") && !text.contains("XTE,"), "{text}");
}

// --- SPEC-0157: UDP and server output ------------------------------------------------------------

/// Reads datagrams for up to `wait`; whether an XTE of ours arrived.
fn datagram_has_the_course(socket: &UdpSocket, wait: Duration) -> bool {
    socket.set_read_timeout(Some(wait)).expect("timeout");
    let mut got = [0; 128];
    socket
        .recv(&mut got)
        .is_ok_and(|n| got[..n].starts_with(b"$ECXTE") && got[..n].ends_with(b"\r\n"))
}

#[test]
fn a_udp_connection_sends_the_course_to_its_destination_and_ignores_it_coming_back() {
    let (gps_listener, gps_address) = listener();
    let pilot = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind");
    let to = pilot.local_addr().expect("address");
    let here = free_udp_port();
    let gps_connection = connection("gps", Kind::Tcp(gps_address));
    let body = |send_to: std::net::SocketAddr| {
        format!(
            "schema = 1\nkind = \"udp\"\nhost = \"127.0.0.1\"\nport = {here}\n\
             send_to = \"{send_to}\"\ncourse_output = [\"xte\"]\n"
        )
    };
    let udp = documents::read("pilot", &body(to)).expect("a document");
    let mut inputs = Inputs::start(&[gps_connection.clone(), udp]);
    let mut gps = accept(&mut inputs, &gps_listener, Duration::from_secs(3));
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
    steer(&mut inputs);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(500));
    assert!(datagram_has_the_course(&pilot, Duration::from_secs(2)));
    assert!(!output_cautioned(&inputs));

    // Another destination, without starting again. Sent to the listening port itself, what comes back
    // is not taken as a course.
    let echo = documents::read("pilot", &body(([127, 0, 0, 1], here).into())).expect("a document");
    assert!(inputs.apply(&[gps_connection.clone(), echo]).is_empty());
    // Lines used of every connection but the GPS.
    let lines = |i: &Inputs| {
        let others = i.pipeline().statuses().iter().skip(1);
        others.map(|s| s.used).sum::<u64>()
    };
    let before = lines(&inputs);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(2500));
    assert!(lines(&inputs) > before, "the echo arrives");
    assert!(
        inputs
            .pipeline()
            .cell()
            .load()
            .received_courses(inputs.now())
            .is_empty()
    );
    // The listener was opened again on its port at once: the output never lost its connection.
    assert!(!output_cautioned(&inputs));
}

/// An endpoint whose open lasts until it is told to end, and which says what is written to it.
struct SlowOpen {
    opened: Receiver<()>,
    written: Sender<Vec<u8>>,
}

struct Quiet;

impl Read for Quiet {
    fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
        std::thread::sleep(Duration::from_millis(10));
        Err(ErrorKind::WouldBlock.into())
    }
}

struct Sink(Sender<Vec<u8>>);

impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let _ = self.0.send(bytes.to_vec());
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Endpoint for SlowOpen {
    type Reader = Quiet;

    fn open(&mut self, _: Option<u32>) -> std::io::Result<Quiet> {
        // Ends when told to, or when the sender is dropped.
        let _ = self.opened.recv_timeout(Duration::from_secs(10));
        Ok(Quiet)
    }

    fn writer(&self, _: &Quiet) -> std::io::Result<Option<Box<dyn Write + Send>>> {
        Ok(Some(Box::new(Sink(self.written.clone()))))
    }

    fn kind(&self) -> transport::Kind {
        transport::Kind::Datagram
    }
}

/// Opens the connection of the course output anew, with an open that lasts until the first of the
/// two ends is used.
fn reopen_slowly(
    inputs: &mut Inputs,
    connections: &[Connection],
) -> (Sender<()>, Receiver<Vec<u8>>) {
    assert!(inputs.apply(connections).is_empty());
    let id = inputs.pipeline().course_output().expect("an output");
    let running = inputs.running.iter_mut().find(|r| r.ids.contains(&id));
    let running = running.expect("open");
    // No tick has passed since `apply`, so nothing of the real open has been taken in.
    running.handles.clear();
    while inputs.events.try_recv().is_ok() {}
    let (open, opened) = mpsc::channel();
    let (written, sent) = mpsc::channel();
    let slow = SlowOpen { opened, written };
    let handle = inputs
        .thread(id, slow, transport::Config::udp())
        .expect("a thread");
    let running = inputs.running.iter_mut().find(|r| r.ids.contains(&id));
    running.expect("open").handles.push(handle);
    (open, sent)
}

/// A GPS and a course sent by UDP, then the same output to another destination.
fn steering_by_udp() -> (Inputs, TcpStream, [Connection; 2]) {
    let (gps_listener, gps_address) = listener();
    let gps_connection = connection("gps", Kind::Tcp(gps_address));
    let udp = |to: u16| {
        let here = free_udp_port();
        let body = format!(
            "schema = 1\nkind = \"udp\"\nhost = \"127.0.0.1\"\nport = {here}\n\
             send_to = \"127.0.0.1:{to}\"\ncourse_output = [\"xte\"]\n"
        );
        documents::read("pilot", &body).expect("a document")
    };
    let mut inputs = Inputs::start(&[gps_connection.clone(), udp(free_udp_port())]);
    let mut gps = accept(&mut inputs, &gps_listener, Duration::from_secs(3));
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
    steer(&mut inputs);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(500));
    assert!(!output_cautioned(&inputs));
    let next = [gps_connection, udp(free_udp_port())];
    (inputs, gps, next)
}

/// SPEC-0145, criterion 13.
#[test]
fn a_course_due_while_its_connection_is_being_opened_is_not_a_failure() {
    let (mut inputs, mut gps, next) = steering_by_udp();
    let (open, sent) = reopen_slowly(&mut inputs, &next);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(200));
    assert!(!output_cautioned(&inputs));
    open.send(()).expect("open");
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(1500));
    assert!(sent.try_recv().is_ok_and(|s| s.starts_with(b"$ECXTE")));
    assert!(!output_cautioned(&inputs));
}

/// SPEC-0145, criteria 8 and 13: an open that goes on is a failure.
#[test]
fn a_course_output_that_takes_too_long_to_open_is_cautioned() {
    let (mut inputs, mut gps, next) = steering_by_udp();
    let (_open, _sent) = reopen_slowly(&mut inputs, &next);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(1500));
    assert!(output_cautioned(&inputs));
}

/// XTE as another device would say it.
const XTE: &str = "GPXTE,A,A,0.67,L,N";

fn received_courses(inputs: &Inputs) -> usize {
    let snapshot = inputs.pipeline().cell().load();
    snapshot.received_courses(inputs.now()).len()
}

#[test]
fn a_listener_on_the_destination_port_takes_no_course_while_one_is_sent_there() {
    let (gps_listener, gps_address) = listener();
    let (here, there) = (free_udp_port(), free_udp_port());
    let gps_connection = connection("gps", Kind::Tcp(gps_address));
    let other = connection("other", Kind::Udp(format!("127.0.0.1:{there}")));
    let body = format!(
        "schema = 1\nkind = \"udp\"\nhost = \"127.0.0.1\"\nport = {here}\n\
         send_to = \"127.0.0.1:{there}\"\n"
    );
    let off = documents::read("pilot", &body).expect("a document");
    let on = documents::read("pilot", &format!("{body}course_output = [\"xte\"]\n"));
    let on = on.expect("a document");
    let mut inputs = Inputs::start(&[gps_connection.clone(), other.clone(), on]);
    let mut gps = accept(&mut inputs, &gps_listener, Duration::from_secs(3));
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
    steer(&mut inputs);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(1500));
    assert_eq!(received_courses(&inputs), 0);

    assert!(inputs.apply(&[gps_connection, other, off]).is_empty());
    let device = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind");
    device
        .send_to(&line(XTE), (Ipv4Addr::LOCALHOST, there))
        .expect("send");
    run_until(&mut inputs, Duration::from_secs(2), "a course", |i| {
        received_courses(i) == 1
    });
}

#[test]
fn a_server_sends_the_course_to_every_client_and_cautions_when_there_is_none() {
    let (gps_listener, gps_address) = listener();
    let port = free_tcp_port();
    let text = format!(
        "schema = 1\nkind = \"listen\"\nport = {port}\nallow = [\"127.0.0.1\"]\n\
         course_output = [\"xte\"]\n"
    );
    let server = documents::read("boat", &text).expect("a document");
    let gps_connection = connection("gps", Kind::Tcp(gps_address));
    let mut inputs = Inputs::start(&[gps_connection.clone(), server]);
    let mut gps = accept(&mut inputs, &gps_listener, Duration::from_secs(3));
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
    steer(&mut inputs);
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(500));
    assert!(output_cautioned(&inputs), "no client");

    let mut clients: Vec<TcpStream> = (0..2)
        .map(|_| TcpStream::connect(("127.0.0.1", port)).expect("connect"))
        .collect();
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(1500));
    for client in &mut clients {
        assert!(hears_the_course(client, Duration::from_secs(2)));
    }

    // No client's course is taken while the server is written to, and it is again afterwards.
    for client in &mut clients {
        client.write_all(&line(XTE)).expect("write");
    }
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(500));
    assert_eq!(received_courses(&inputs), 0);
    let off = documents::read("boat", &text.replace("course_output = [\"xte\"]\n", ""));
    let off = off.expect("a document");
    assert!(inputs.apply(&[gps_connection, off]).is_empty());
    clients[1].write_all(&line(XTE)).expect("write");
    run_until(&mut inputs, Duration::from_secs(2), "a course", |i| {
        received_courses(i) == 1
    });
}

/// SPEC-0170 criterion 8: the reference changes with the document, on a connection that stays open.
#[test]
fn the_document_of_a_connection_changes_the_bearings_of_its_output() {
    use crate::inputs::course_output::{CourseBearings, CourseSentence};

    let (gps_listener, gps_address) = listener();
    let (pilot_listener, pilot_address) = listener();
    let gps_connection = connection("gps", Kind::Tcp(gps_address));
    let with = |course_bearings| Connection {
        course_output: vec![CourseSentence::Apb],
        course_bearings,
        ..connection("pilot", Kind::Tcp(pilot_address.clone()))
    };
    let off = connection("pilot", Kind::Tcp(pilot_address.clone()));
    let mut inputs = Inputs::start(&[gps_connection.clone(), off]);
    let mut gps = accept(&mut inputs, &gps_listener, Duration::from_secs(3));
    let mut pilot = accept(&mut inputs, &pilot_listener, Duration::from_secs(3));
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(300));
    steer(&mut inputs);
    let on = with(CourseBearings::True);
    assert!(inputs.apply(&[gps_connection.clone(), on]).is_empty());
    run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(1500));
    let mut heard = [0; 512];
    pilot
        .set_read_timeout(Some(Duration::from_secs(2)))
        .expect("timeout");
    let read = pilot.read(&mut heard).expect("sentences");
    let first = String::from_utf8_lossy(&heard[..read]).into_owned();
    assert!(first.contains(",T,MARK,"), "{first}");

    // The instruments' variation, for want of a model here.
    assert!(
        inputs
            .apply(&[gps_connection, with(CourseBearings::Magnetic)])
            .is_empty()
    );
    let mut heard_magnetic = false;
    for _ in 0..6 {
        run_with_fixes(&mut inputs, &mut gps, Duration::from_millis(600));
        // A sentence is due once a second, so a round may bring none.
        let read = pilot.read(&mut heard).unwrap_or(0);
        heard_magnetic |= String::from_utf8_lossy(&heard[..read]).contains(",M,MARK,");
    }
    assert!(heard_magnetic);
}
