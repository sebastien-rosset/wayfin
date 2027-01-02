//! Tests for SPEC-0086, criteria 1 to 8: an engine started and read through `engine` and
//! `engine-api` alone.

#![allow(clippy::expect_used, clippy::panic)]

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use database::library::Library;
use engine_api::{
    Alert, AlertId, AnchorRefused, Change, Condition, CourseRefused, DownReason, Engine, Event,
    Freshness, Id, Key, Leg, LibraryChange, LinkState, NotAcknowledged, NotEnded, NotRaised,
    NotSilenced, Placed, Priority, Quality, Route, RoutePoint, Safety, SourceHealth,
    StatementOrigin, Subject, Value, View,
};
use geodesy::Position;

const RMC: &str = "GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W";
const RMC_LATER: &str = "GPRMC,123521,A,4808.038,N,01131.000,E,022.4,084.4,230394,003.1,W";

fn checksum(body: &str) -> u8 {
    body.bytes().fold(0, |sum, byte| sum ^ byte)
}

fn sentence(start: char, body: &str) -> String {
    format!("{start}{body}*{:02X}\r\n", checksum(body))
}

fn timed(seconds: u64, body: &str) -> String {
    let tag = format!("c:{seconds}");
    format!("\\{tag}*{:02X}\\{}", checksum(&tag), sentence('$', body))
}

/// An AIS type 1 report of this MMSI at 48 N 11 E, making 10 knots to the east.
fn ais(mmsi: i64) -> String {
    let fields: [(i64, u32); 14] = [
        (1, 6),
        (0, 2),
        (mmsi, 30),
        (0, 4),
        (-128, 8),
        (100, 10),
        (0, 1),
        (11 * 600_000, 28),
        (48 * 600_000, 27),
        (900, 12),
        (511, 9),
        (60, 6),
        (0, 6),
        (0, 19),
    ];
    let mut bits = String::new();
    for (value, length) in fields {
        let masked = (value as u64) & ((1u64 << length) - 1);
        write!(bits, "{masked:0width$b}", width = length as usize).expect("a string");
    }
    let payload: String = bits
        .as_bytes()
        .chunks(6)
        .map(|six| {
            let value = six.iter().fold(0u8, |v, b| (v << 1) | (b - b'0'));
            char::from(value + if value < 40 { 48 } else { 56 })
        })
        .collect();
    sentence('!', &format!("AIVDM,1,1,,A,{payload},0"))
}

/// A new, empty data directory.
fn data(name: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("api-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(directory.join("connections")).expect("directory");
    directory
}

fn connect(data: &Path, id: &str, body: &str) {
    let file = data.join("connections").join(format!("{id}.toml"));
    std::fs::write(file, format!("schema = 1\n{body}\n")).expect("document");
}

fn log(data: &Path, id: &str, text: &str) {
    let file = data.join(format!("{id}.log"));
    std::fs::write(&file, text).expect("log");
    connect(
        data,
        id,
        &format!("kind = \"log\"\nfile = {:?}", file.display().to_string()),
    );
}

fn tcp(address: &str) -> String {
    let (host, port) = address.rsplit_once(':').expect("host:port");
    format!("kind = \"tcp\"\nhost = \"{host}\"\nport = {port}")
}

fn listener() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let address = listener.local_addr().expect("address").to_string();
    (listener, address)
}

/// What `found` gives once it gives something.
fn wait<T>(what: &str, limit: Duration, mut found: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + limit;
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(Instant::now() < deadline, "not in {limit:?}: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn accept(listener: &TcpListener) -> TcpStream {
    listener.set_nonblocking(true).expect("nonblocking");
    let stream = wait("a connection", Duration::from_secs(5), || {
        listener.accept().ok()
    })
    .0;
    stream.set_nonblocking(false).expect("blocking");
    stream
}

fn position() -> Key {
    Key::own("navigation.position").expect("a path")
}

fn latitude(view: &View) -> Option<f64> {
    match view.get(&position())?.value {
        Value::Position(position) => Some(position.latitude_degrees()),
        _ => None,
    }
}

// Criterion 1.
#[test]
fn a_log_is_read_with_source_age_freshness_quality_and_targets() {
    let data = data("log");
    let text = sentence('$', RMC) + &ais(211_000_001);
    log(&data, "trip", &text);
    let engine = engine::start(&data).expect("it starts");
    let view = wait("the log", Duration::from_secs(5), || {
        engine.is_finished().then(|| engine.read())
    });

    let reading = view.get(&position()).expect("a position");
    assert_eq!(reading.source.as_str(), "nmea0183:trip:GPRMC");
    assert!(reading.age < Duration::from_secs(5), "{:?}", reading.age);
    assert_eq!(reading.freshness, Freshness::Fresh);
    assert_eq!(reading.quality, Quality::Good);
    assert!(view.keys().contains(&position()));
    let sources = view.sources(&position());
    assert_eq!(sources.len(), 1);
    assert!(sources[0].selected);
    assert_eq!(sources[0].health, SourceHealth::Good);

    let target = view.target(211_000_001).expect("the target");
    assert_eq!(view.targets().count(), 1);
    let motion = view.motion(target).expect("it moves");
    assert_eq!(motion.freshness, Freshness::Fresh);
    assert!(motion.group.value.position.is_some());

    let connections = engine.connections();
    assert_eq!(connections.len(), 1);
    assert_eq!(connections[0].name, "trip");
    assert_eq!(connections[0].lines, 2);
    assert_eq!(connections[0].used, 2);
    assert_eq!(connections[0].dropped, 0);
    assert_eq!(connections[0].over_standard, 0);
    assert!(!engine.has_failed());
}

// SPEC-0141: what a connection's sources send that the store refuses.
#[test]
fn a_connection_says_which_values_were_refused() {
    let data = data("refused");
    let text = sentence('$', "IIXDR,A,500.0,D,ROLL").repeat(2) + &sentence('$', RMC);
    log(&data, "trip", &text);
    let engine = engine::start(&data).expect("it starts");
    wait("the log", Duration::from_secs(5), || {
        engine.is_finished().then_some(())
    });

    let connections = engine.connections();
    let refused: Vec<_> = connections[0]
        .refused
        .iter()
        .map(|r| (r.path.as_str(), r.source.as_str(), r.count))
        .collect();
    assert_eq!(
        refused,
        [("navigation.attitude.roll", "nmea0183:trip:IIXDR", 2)]
    );
}

// SPEC-0099, criterion 13: 260 vessels in distress, four more than the list holds.
#[test]
fn a_client_reads_how_many_alerts_were_refused() {
    let data = data("alerts-refused");
    let (listener, address) = listener();
    connect(&data, "vhf", &tcp(&address));
    let engine = engine::start(&data).expect("it starts");
    let mut stream = accept(&listener);
    let text: String = (0..260_u64)
        .map(|n| {
            let mmsi = 3_380_400_000 + n * 10;
            sentence(
                '$',
                &format!("CDDSC,12,{mmsi:010},12,06,00,1423108312,2019,,,S,"),
            )
        })
        .collect();
    stream.write_all(text.as_bytes()).expect("write");
    let view = wait("a refusal", Duration::from_secs(10), || {
        Some(engine.read()).filter(|view| view.alerts_refused() > 0)
    });
    assert_eq!(view.alerts().len(), 256);
}

// SPEC-0108, criterion 14.
#[test]
fn a_client_reads_the_approach_of_a_target_that_is_no_danger() {
    let data = data("approach");
    let (listener, address) = listener();
    connect(&data, "ais", &tcp(&address));
    let engine = engine::start(&data).expect("it starts");
    let mut stream = accept(&listener);
    let text = sentence('$', RMC) + &ais(211_000_001);
    stream.write_all(text.as_bytes()).expect("write");
    let view = wait("the approach", Duration::from_secs(5), || {
        Some(engine.read()).filter(|view| view.approach(211_000_001).is_some())
    });
    let approach = view.approach(211_000_001).expect("assessed");
    assert!(approach.distance > 0.0 && approach.cpa <= approach.distance + 1.0);
    assert_eq!(view.approach(211_000_002), None);
}

// SPEC-0142: what is read from a connection says so, and one sentence's values are one observation.
#[test]
fn what_an_input_gives_says_so_and_one_sentence_is_one_observation() {
    let data = data("origin");
    log(&data, "trip", &sentence('$', RMC));
    let engine = engine::start(&data).expect("it starts");
    let view = wait("the log", Duration::from_secs(5), || {
        engine.is_finished().then(|| engine.read())
    });
    let speed = Key::own("navigation.speedOverGround").expect("a path");
    let position = view.get(&position()).expect("a position");
    let speed = view.get(&speed).expect("a speed");
    assert_eq!(position.origin, StatementOrigin::Input);
    assert_eq!(position.observation, speed.observation);
}

// Criterion 2.
#[test]
fn a_value_not_renewed_is_stale_and_a_key_with_no_value_has_no_reading() {
    let data = data("stale");
    log(&data, "trip", &sentence('$', RMC));
    let engine = engine::start(&data).expect("it starts");
    let first = wait("a position", Duration::from_secs(5), || {
        engine.read().get(&position())
    });
    assert_eq!(first.freshness, Freshness::Fresh);
    let stale = wait("a stale position", Duration::from_secs(15), || {
        engine
            .read()
            .sources(&position())
            .into_iter()
            .filter_map(|source| source.reading)
            .find(|reading| reading.freshness == Freshness::Stale)
    });
    assert!(stale.age > first.age);
    let depth = Key::own("environment.depth.belowKeel").expect("a path");
    assert!(engine.read().get(&depth).is_none());
    assert!(engine.read().sources(&depth).is_empty());
}

// Criteria 3 and 4.
#[test]
fn a_held_snapshot_does_not_change_and_an_unpublished_one_is_not_copied() {
    let data = data("held");
    let text = timed(1_700_000_000, RMC) + &timed(1_700_000_002, RMC_LATER);
    log(&data, "trip", &text);
    let engine = engine::start(&data).expect("it starts");
    let old = wait("a position", Duration::from_secs(5), || {
        Some(engine.read()).filter(|view| latitude(view).is_some())
    });
    let held = latitude(&old);
    let new = wait("the next position", Duration::from_secs(10), || {
        Some(engine.read()).filter(|view| latitude(view) != held)
    });
    assert!(new.data().sequence() > old.data().sequence());
    assert!(!Arc::ptr_eq(old.data(), new.data()));
    assert_eq!(latitude(&old), held);

    wait(
        "two reads with no publish between",
        Duration::from_secs(5),
        || {
            let (a, b) = (engine.read(), engine.read());
            (a.data().sequence() == b.data().sequence()).then(|| {
                assert!(Arc::ptr_eq(a.data(), b.data()), "it was copied");
            })
        },
    );
}

// Criterion 5.
#[test]
fn a_connection_that_goes_down_says_so_and_why() {
    let (server, address) = listener();
    let data = data("down");
    connect(&data, "gps", &tcp(&address));
    let engine = engine::start(&data).expect("it starts");
    let peer = accept(&server);
    wait("connected", Duration::from_secs(5), || {
        (engine.connections().first()?.state == Some(LinkState::Connected)).then_some(())
    });
    drop(server);
    drop(peer);
    let why = wait("down", Duration::from_secs(5), || {
        engine.connections().first()?.down
    });
    assert!(
        matches!(why, DownReason::Closed | DownReason::OpenFailed(_)),
        "{why:?}"
    );
    wait("the notice", Duration::from_secs(5), || {
        engine
            .notices(0)
            .into_iter()
            .find(|notice| {
                matches!(&notice.event, Event::Disconnected { connection, .. } if connection == "gps")
            })
            .map(|_| ())
    });
}

// Criterion 6.
#[test]
fn what_cannot_be_read_is_said_through_the_api() {
    let data = data("problems");
    std::fs::write(data.join("vessel.toml"), "schema = 1\nmmsi = \"twelve\"\n").expect("settings");
    connect(&data, "wrong", "kind = \"carrier pigeon\"");
    let engine = engine::start(&data).expect("it starts");
    let notices = engine.notices(0);
    let said = |part: &str| {
        notices
            .iter()
            .any(|notice| matches!(&notice.event, Event::Problem(text) if text.contains(part)))
    };
    assert!(said("mmsi"), "{notices:?}");
    assert!(said("wrong"), "{notices:?}");
    // Each is read once: none after the last.
    let last = notices.last().expect("a notice").number;
    assert!(engine.notices(last).iter().all(|n| n.number > last));
    assert_eq!(
        engine.notices(0).first().map(|n| n.number),
        Some(notices[0].number)
    );
}

#[test]
fn a_data_directory_that_is_not_there_does_not_start() {
    let missing = data("missing").join("nothing");
    assert!(engine::start(&missing).is_err());
}

/// How many notices say this.
fn said(engine: &engine::Handle, event: impl Fn(&Event) -> bool) -> usize {
    engine
        .notices(0)
        .iter()
        .filter(|notice| event(&notice.event))
        .count()
}

fn problems(engine: &engine::Handle, part: &str) -> usize {
    said(
        engine,
        |event| matches!(event, Event::Problem(text) if text.contains(part)),
    )
}

// Criterion 6: what goes wrong while it runs is said once, however often it is looked at.
#[test]
fn a_wrong_or_unreadable_document_and_a_port_in_use_are_said_once() {
    let taken = TcpListener::bind("0.0.0.0:0").expect("bind");
    let port = taken.local_addr().expect("address").port();
    let data = data("once");
    connect(
        &data,
        "phone",
        &format!("kind = \"listen\"\nport = {port}\nallow = [\"127.0.0.1\"]"),
    );
    for (folder, file) in [("actions", "horn"), ("recordings", "logbook")] {
        std::fs::create_dir_all(data.join(folder)).expect("folder");
        std::fs::write(
            data.join(folder).join(format!("{file}.toml")),
            "schema = 1\nx = 1\n",
        )
        .expect("document");
    }
    let engine = engine::start(&data).expect("it starts");
    let expected = ["phone: ", "actions/horn.toml", "recordings/logbook.toml"];
    for part in expected {
        assert!(
            problems(&engine, part) > 0,
            "{part}: {:?}",
            engine.notices(0)
        );
    }
    let first = engine.notices(0).len();
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(engine.notices(0).len(), first, "{:?}", engine.notices(0));

    for folder in ["actions", "recordings"] {
        std::fs::remove_dir_all(data.join(folder)).expect("remove");
        std::fs::write(data.join(folder), "").expect("in the way");
    }
    wait("both folders", Duration::from_secs(5), || {
        (problems(&engine, "actions: ") > 0 && problems(&engine, "recordings: ") > 0).then_some(())
    });
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(problems(&engine, "actions: "), 1);
    assert_eq!(problems(&engine, "recordings: "), 1);
}

// Criterion 6, and SPEC-0029.
#[test]
fn a_sender_of_long_sentences_is_said_once_and_counted() {
    let data = data("long");
    let long = format!("GPTXT,01,01,01,{}", "x".repeat(80));
    let text = timed(1, &long) + &timed(2, &long) + &sentence('$', RMC);
    log(&data, "trip", &text);
    log(&data, "short", &sentence('$', RMC));
    let engine = engine::start(&data).expect("it starts");
    wait("the end", Duration::from_secs(10), || {
        engine.is_finished().then_some(())
    });
    let long = |name: &'static str| {
        said(
            &engine,
            move |event| matches!(event, Event::OverStandardLength { connection } if connection == name),
        )
    };
    assert_eq!((long("trip"), long("short")), (1, 0));
    let trip = engine.connections().into_iter().find(|c| c.name == "trip");
    assert_eq!(trip.map(|c| c.over_standard), Some(2));
}

#[test]
fn the_default_directory_is_the_users() {
    let directory = engine::default_directory().expect("a test has a home");
    let repository = env!("CARGO_PKG_REPOSITORY").rsplit('/').next();
    assert_eq!(directory.file_name().and_then(|n| n.to_str()), repository);
}

// Criterion 7.
#[test]
fn reads_follow_a_document_that_is_added_changed_and_removed() {
    let (first, first_address) = listener();
    let (second, second_address) = listener();
    let data = data("documents");
    let engine = engine::start(&data).expect("it starts");
    assert!(engine.connections().is_empty());

    connect(&data, "gps", &tcp(&first_address));
    let mut peer = accept(&first);
    peer.write_all(sentence('$', RMC).as_bytes())
        .expect("write");
    wait("its position", Duration::from_secs(5), || {
        latitude(&engine.read())
    });

    connect(&data, "gps", &tcp(&second_address));
    let mut peer = accept(&second);
    peer.write_all(sentence('$', RMC_LATER).as_bytes())
        .expect("write");
    wait("the other's position", Duration::from_secs(5), || {
        latitude(&engine.read()).filter(|latitude| *latitude > 48.125)
    });

    std::fs::remove_file(data.join("connections/gps.toml")).expect("remove");
    wait("no connection", Duration::from_secs(5), || {
        engine.connections().is_empty().then_some(())
    });
    wait("no live value", Duration::from_secs(5), || {
        engine.read().get(&position()).is_none().then_some(())
    });
}

// Criterion 8.
#[test]
fn dropping_the_handle_stops_every_connection() {
    let (server, address) = listener();
    let data = data("drop");
    connect(&data, "gps", &tcp(&address));
    let engine = engine::start(&data).expect("it starts");
    let mut peer = accept(&server);
    peer.set_read_timeout(Some(Duration::from_secs(2)))
        .expect("timeout");
    let dropped = Instant::now();
    drop(engine);
    assert_eq!(peer.read(&mut [0]).expect("closed"), 0);
    assert!(dropped.elapsed() < Duration::from_secs(2));
}

/// Two receivers of the position, `a` preferred, each a TCP peer that the test writes to.
struct Receivers {
    a: TcpStream,
    b: TcpStream,
}

impl Receivers {
    fn start(name: &str) -> (engine::Handle, Self) {
        let data = data(name);
        let (server_a, address_a) = listener();
        let (server_b, address_b) = listener();
        connect(&data, "a", &tcp(&address_a));
        connect(&data, "b", &tcp(&address_b));
        let engine = engine::start(&data).expect("it starts");
        let receivers = Self {
            a: accept(&server_a),
            b: accept(&server_b),
        };
        (engine, receivers)
    }

    /// Writes a position from each receiver named until something is found.
    fn until<T>(&mut self, what: &str, from: &str, mut found: impl FnMut() -> Option<T>) -> T {
        wait(what, Duration::from_secs(20), || {
            let line = sentence('$', RMC);
            if from.contains('a') {
                self.a.write_all(line.as_bytes()).expect("written");
            }
            if from.contains('b') {
                self.b.write_all(line.as_bytes()).expect("written");
            }
            found().or_else(|| {
                std::thread::sleep(Duration::from_millis(100));
                None
            })
        })
    }

    /// `a` goes silent once it serves the position, which raises the caution.
    fn lose_a(&mut self, engine: &engine::Handle) -> Alert {
        self.until("a position from a", "ab", || {
            let reading = engine.read().get(&position())?;
            reading.source.as_str().contains(":a:").then_some(())
        });
        self.until("a caution", "b", || engine.read().alerts().first().cloned())
    }
}

// SPEC-0104, criteria 1 and 2.
#[test]
fn a_lost_source_is_an_alert_that_is_read_and_followed() {
    let (engine, mut receivers) = Receivers::start("alerts-follow");
    let caution = receivers.lose_a(&engine);
    assert_eq!(caution.priority, Priority::Caution);
    assert_eq!(caution.identity.kind, "source.replaced");
    assert_eq!(
        caution.identity.subject,
        Subject::Source("nmea0183:a:GPRMC".into())
    );
    assert!(caution.details.keys.contains_key(&position()));
    assert!(engine.read().age(caution.raised) < Duration::from_secs(5));

    let transitions = receivers.until("the end", "ab", || {
        let all = engine.alert_transitions(0);
        all.iter().any(|t| t.change == Change::Ended).then_some(all)
    });
    assert_eq!(transitions.first().map(|t| t.change), Some(Change::Raised));
    assert!(
        transitions
            .windows(2)
            .all(|w| w[0].sequence < w[1].sequence)
    );
    let last = transitions.last().expect("a transition").sequence;
    assert!(engine.alert_transitions(last).is_empty());

    let safety = engine.safety("a");
    assert_eq!(safety.silence(caution.id), Err(NotSilenced::Ended));
}

// SPEC-0104, criteria 4 and 5.
#[test]
fn a_client_with_safety_silences_and_acknowledges_under_its_name() {
    let (engine, mut receivers) = Receivers::start("alerts-take");
    let id = receivers.lose_a(&engine).id;
    let safety = engine.safety("deck");
    let unknown = AlertId(id.0 + 100);
    assert_eq!(
        safety.acknowledge(unknown),
        Err(NotAcknowledged::NoSuchAlert)
    );
    assert_eq!(safety.silence(unknown), Err(NotSilenced::NoSuchAlert));

    assert_eq!(safety.silence(id), Ok(()));
    let view = engine.read();
    let silence = view.alerts()[0].silence.clone().expect("silenced");
    assert_eq!(silence.actor, "deck");
    assert!(view.age(silence.at) < Duration::from_secs(5));
    assert_eq!(silence.until, silence.at.plus(Duration::from_secs(30)));

    assert_eq!(safety.acknowledge(id), Ok(()));
    let acknowledged = engine.read().alerts()[0].acknowledged.clone();
    assert_eq!(acknowledged.expect("acknowledged").actor, "deck");
    assert_eq!(safety.acknowledge(id), Err(NotAcknowledged::Already));
    assert_eq!(safety.silence(id), Err(NotSilenced::Acknowledged));
    let changes: Vec<Change> = engine
        .alert_transitions(0)
        .iter()
        .map(|t| t.change)
        .collect();
    assert_eq!(
        changes,
        [Change::Raised, Change::Silenced, Change::Acknowledged]
    );

    drop(engine);
    assert_eq!(safety.acknowledge(id), Err(NotAcknowledged::EngineStopped));
    assert_eq!(safety.silence(id), Err(NotSilenced::EngineStopped));
}

// SPEC-0106, criteria 7, 8, 9 and 13.
#[test]
fn an_anchor_watch_is_set_changed_kept_over_a_restart_and_stopped() {
    const HEADING: &str = "GPHDT,0.0,T";
    let data = data("anchor");
    std::fs::write(data.join("vessel.toml"), "schema = 1\ngnss_from_bow = 12\n").expect("settings");
    let (server, address) = listener();
    connect(&data, "gps", &tcp(&address));
    let engine = engine::start(&data).expect("it starts");
    let mut peer = accept(&server);
    let safety = engine.safety("deck");
    assert_eq!(
        safety.set_anchor(None, 40.0),
        Err(AnchorRefused::NoPosition)
    );
    assert_eq!(safety.set_anchor(None, 5.0), Err(AnchorRefused::Radius));
    assert_eq!(
        safety.set_anchor_radius(40.0),
        Err(AnchorRefused::NotWatching)
    );
    assert_eq!(safety.stop_anchor(), Err(AnchorRefused::NotWatching));
    assert!(engine.read().anchor().is_none());

    let both = sentence('$', RMC) + &sentence('$', HEADING);
    wait("a position and a heading", Duration::from_secs(5), || {
        peer.write_all(both.as_bytes()).expect("written");
        let view = engine.read();
        let heading = Key::own("navigation.headingTrue").expect("a path");
        view.get(&position()).and(view.get(&heading))
    });
    assert_eq!(safety.set_anchor(None, 40.0), Ok(Placed::Ahead));
    let watch = engine.read().anchor().cloned().expect("a watch");
    assert_eq!(watch.by, "deck");
    assert!((watch.radius - 40.0).abs() < 1e-9);
    // 12 m north of the antenna.
    let latitude = 48.0 + 7.038 / 60.0;
    let north = (watch.anchor.latitude_degrees() - latitude) * 111_200.0;
    assert!((north - 12.0).abs() < 0.2);

    assert_eq!(safety.set_anchor_radius(600.0), Err(AnchorRefused::Radius));
    assert_eq!(safety.set_anchor_radius(60.0), Ok(()));
    let changed = engine.read().anchor().cloned().expect("a watch");
    assert_eq!(changed.anchor, watch.anchor);
    assert!((changed.radius - 60.0).abs() < 1e-9);

    drop(engine);
    assert_eq!(safety.stop_anchor(), Err(AnchorRefused::EngineStopped));
    assert_eq!(
        safety.set_anchor(None, 40.0),
        Err(AnchorRefused::EngineStopped)
    );
    let engine = engine::start(&data).expect("it starts again");
    let restored = engine.read().anchor().cloned().expect("the watch is on");
    assert_eq!(restored.radius, changed.radius);
    assert_eq!(restored.distance, None);
    let given = Position::from_degrees(48.0, 11.0).expect("a position");
    let safety = engine.safety("deck");
    assert_eq!(safety.set_anchor(Some(given), 30.0), Ok(Placed::Given));
    assert_eq!(safety.stop_anchor(), Ok(()));
    assert!(engine.read().anchor().is_none());
    assert!(!data.join("anchor.toml").exists());
}

fn alarm(engine: &impl Engine, kind: &str) -> Option<Condition> {
    let view = engine.read();
    view.alerts()
        .iter()
        .find(|a| a.identity.kind == kind && a.condition != Condition::Ended)
        .map(|a| a.condition)
}

// SPEC-0106, criteria 9 and 10: a watch from the file alarms, and a file that breaks is said.
#[test]
fn a_watch_written_by_hand_alarms_and_a_broken_file_is_blindness() {
    let data = data("anchor-file");
    let document = data.join("anchor.toml");
    std::fs::write(
        &document,
        "schema = 1\nlatitude = 47.0\nlongitude = 11.0\nradius = 40\n",
    )
    .expect("written");
    let (server, address) = listener();
    connect(&data, "gps", &tcp(&address));
    let engine = engine::start(&data).expect("it starts");
    let mut peer = accept(&server);
    let line = sentence('$', RMC);
    wait("the drag alarm", Duration::from_secs(30), || {
        peer.write_all(line.as_bytes()).expect("written");
        std::thread::sleep(Duration::from_millis(200));
        alarm(&engine, "anchor.drag")
    });
    assert_eq!(alarm(&engine, "anchor.blind"), None);

    std::fs::write(&document, "schema = 1\nradius = 5\n").expect("written");
    wait("blindness", Duration::from_secs(10), || {
        alarm(&engine, "anchor.blind")
    });
    assert!(
        engine
            .notices(0)
            .iter()
            .any(|n| format!("{n:?}").contains("anchor.toml")),
        "{:?}",
        engine.notices(0)
    );
    assert!(engine.read().anchor().is_some());

    std::fs::remove_file(&document).expect("removed");
    wait("the watch to stop", Duration::from_secs(10), || {
        engine.read().anchor().is_none().then_some(())
    });
    wait("the alarms to end", Duration::from_secs(10), || {
        (alarm(&engine, "anchor.drag").is_none() && alarm(&engine, "anchor.blind").is_none())
            .then_some(())
    });
}

// SPEC-0114, criteria 6 and 7.
#[test]
fn a_client_presses_the_button_and_ends_the_alarm() {
    let data = data("mob");
    let engine = engine::start(&data).expect("it starts");
    let safety = engine.safety("deck");
    assert_eq!(safety.raise_mob(), Ok(()));
    let alarm = engine.read().alerts()[0].clone();
    assert_eq!(alarm.identity.kind, "mob");
    assert_eq!(safety.raise_mob(), Err(NotRaised::Already));
    assert_eq!(safety.end_alert(AlertId(999)), Err(NotEnded::NoSuchAlert));
    assert_eq!(safety.end_alert(alarm.id), Ok(()));
    assert_eq!(engine.read().alerts()[0].condition, Condition::Ended);
    drop(engine);
    assert_eq!(safety.raise_mob(), Err(NotRaised::EngineStopped));
    assert_eq!(safety.end_alert(alarm.id), Err(NotEnded::EngineStopped));
}

// SPEC-0143, criteria 8 to 10.
#[test]
fn a_course_is_set_kept_over_a_restart_and_stopped() {
    let data = data("course");
    let mut library = Library::open(&data).expect("a library");
    let point = |latitude, name: &str| RoutePoint {
        extras: Default::default(),
        position: Position::from_degrees(latitude, 11.516_667).expect("a position"),
        name: name.to_owned(),
        waypoint: None,
        leg: Leg::default(),
        margins: None,
    };
    let plan = Route {
        profile: None,
        extras: Default::default(),
        name: "North".to_owned(),
        note: String::new(),
        points: vec![point(48.2, "One"), point(48.3, "Two")],
    };
    let saved = library.add_route(&plan).expect("a route");
    let (server, address) = listener();
    connect(&data, "gps", &tcp(&address));
    let engine = engine::start(&data).expect("it starts");
    let mut peer = accept(&server);
    let safety = engine.safety("deck");
    assert_eq!(
        safety.follow(&saved.id, false, 0),
        Err(CourseRefused::NoPosition)
    );
    let line = sentence('$', RMC);
    wait("a position", Duration::from_secs(5), || {
        peer.write_all(line.as_bytes()).expect("written");
        engine.read().get(&position()).map(|_| ())
    });
    let unknown = Id::parse(&"f".repeat(32)).expect("an id");
    // The course needs a fresh position at each call, and the disk work between the calls can take
    // longer than a fix stays fresh (#1038): fixes keep coming until the engine is gone.
    let mut feed = peer.try_clone().expect("a second writer");
    let fixes = line.clone();
    let feeding = std::thread::spawn(move || {
        while feed.write_all(fixes.as_bytes()).is_ok() {
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    assert_eq!(
        safety.follow(&unknown, false, 0),
        Err(CourseRefused::UnknownRoute)
    );
    assert_eq!(
        safety.follow(&saved.id, false, 2),
        Err(CourseRefused::NoSuchPoint)
    );
    assert_eq!(safety.follow(&saved.id, false, 0), Ok(()));
    let course = engine.read().course().cloned().expect("a course");
    assert_eq!(course.destination.name, "One");
    // SPEC-0158 criterion 1: dated by the computer's clock, as no satellite time was accepted.
    let activated = course.route.as_ref().and_then(|route| route.activated);
    assert!(activated.is_some(), "{course:?}");
    assert!(!course.restored);
    assert!(course.values.expect("values").distance > 1_000.0);

    let mut edited = plan.clone();
    edited.points[0].name = "Uno".to_owned();
    library
        .replace_route(&saved.id, saved.revision, &edited)
        .expect("replaced");
    wait("the edit is seen", Duration::from_secs(10), || {
        let course = engine.read().course().cloned()?;
        course.route?.differs.then_some(())
    });
    assert_eq!(safety.apply_route_changes(), Ok(()));
    let course = engine.read().course().cloned().expect("a course");
    assert_eq!(course.destination.name, "Uno");
    assert_eq!(safety.next_point(), Ok(()));
    assert_eq!(safety.previous_point(), Ok(()));
    assert_eq!(safety.next_point(), Ok(()));

    drop(engine);
    feeding.join().expect("the fixes stop with the engine");
    assert_eq!(safety.stop_course(), Err(CourseRefused::EngineStopped));
    let engine = engine::start(&data).expect("it starts again");
    let restored = engine.read().course().cloned().expect("the course");
    assert!(restored.restored);
    // SPEC-0158 criterion 4.
    assert_eq!(restored.route.as_ref().and_then(|r| r.activated), activated);
    assert_eq!(restored.destination.name, "Two");
    assert_eq!(restored.values, None);
    let safety = engine.safety("deck");
    assert_eq!(safety.stop_course(), Ok(()));
    assert!(engine.read().course().is_none());
    drop(engine);
    let engine = engine::start(&data).expect("it starts a third time");
    assert!(engine.read().course().is_none());
}

// SPEC-0143, criterion 11.
#[test]
fn a_saved_course_that_cannot_be_read_is_said_and_left_as_it_is() {
    let data = data("course-broken");
    let file = data.join("library.db");
    std::fs::write(&file, b"not a database, not at all").expect("written");
    let engine = engine::start(&data).expect("it starts");
    let said = engine.notices(0).iter().any(|notice| {
        matches!(&notice.event, Event::Problem(text) if text.starts_with("the active course"))
    });
    assert!(said);
    assert!(engine.read().course().is_none());
    drop(engine);
    let left = std::fs::read(&file).expect("still there");
    assert_eq!(left, b"not a database, not at all");
}

// SPEC-0100, criterion 14: `alarm.toml` reaches the alerts of a running engine.
#[test]
fn a_silence_lasts_as_long_as_the_settings_say() {
    let data = data("silence");
    std::fs::write(data.join("alarm.toml"), "schema = 1\nsilence = 90\n").expect("written");
    let (listener, address) = listener();
    connect(&data, "vhf", &tcp(&address));
    let engine = engine::start(&data).expect("it starts");
    let mut stream = accept(&listener);
    let call = sentence('$', "CDDSC,12,3380400790,12,06,00,1423108312,2019,,,S,");
    stream.write_all(call.as_bytes()).expect("write");
    let view = wait("the call", Duration::from_secs(5), || {
        Some(engine.read()).filter(|view| !view.alerts().is_empty())
    });
    let safety = engine.safety("crew");
    safety.silence(view.alerts()[0].id).expect("silenced");
    let view = wait("the silence", Duration::from_secs(5), || {
        Some(engine.read()).filter(|view| view.alerts()[0].silence.is_some())
    });
    let silence = view.alerts()[0].silence.as_ref().expect("a silence");
    assert_eq!(silence.until.since(silence.at), Duration::from_secs(90));
}

// SPEC-0280, criterion 8: a client of a running engine reads what a passage would ask from here.
#[test]
fn a_running_engine_says_what_a_passage_would_ask() {
    use engine_api::{JobChange, JobRead, JobRequest, NewJob, Passage, PassageEnd};

    let (engine, mut receivers) = Receivers::start("passage-plan");
    // On an unmarked connection it is held, so nothing is asked of any server.
    let passage = Passage {
        model: engine_api::ForecastModel::Gfs,
        destination: PassageEnd::Point(
            engine_api::Position::from_degrees(48.0, -5.0).expect("a position"),
        ),
        speed: 3.0,
        wind: true,
        waves: true,
    };
    engine
        .jobs()
        .expect("jobs")
        .add(&NewJob {
            request: JobRequest::Passage(passage),
            priority: 0,
            not_before: None,
            every: None,
            regardless: false,
        })
        .expect("added");
    let (plan, size) = receivers.until("a plan", "a", || {
        let job = engine
            .jobs()
            .expect("jobs")
            .jobs()
            .expect("listed")
            .remove(0);
        job.plan.zip(job.size)
    });
    // From 11.5 east to 5 west.
    assert!(plan.area.west < -5.0 && plan.area.east > 11.5, "{plan:?}");
    assert!(size > 0);
}
