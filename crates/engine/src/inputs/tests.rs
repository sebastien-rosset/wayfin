//! Tests for SPEC-0051, criteria 2, 5, 8 and 9: the pipeline, on a manual clock.

use std::time::Duration;

use engine_api::{Freshness, Key, Monotonic};
use ingest::nmea0183::checksum;
use transport::{Event, Reason, State};

use engine_api::Condition;
use engine_api::Subject;

use super::*;

mod alert_sentences;
mod can_output;
mod course_date;
mod course_magnetic;
mod date;
mod datum;
mod dsc_bus;
mod dsc_datum;
mod engine_relay;
mod j1939;
mod magnetic;
mod priority;
mod products;
mod radar;
mod received_routes;
mod receivers;
mod recorded_senders;
mod restart;
mod safety;
mod senders;
mod serial_speed;
mod tag_time;
mod way_back;

const POSITION: &str = "navigation.position";

fn sentence(body: &str) -> Vec<u8> {
    format!("${body}*{:02X}", checksum(body)).into_bytes()
}

/// A sentence that fills the position and nothing else.
fn gll() -> Vec<u8> {
    sentence("GPGLL,4807.038,N,01131.000,E,123519,A")
}

fn ms(millis: u64) -> Monotonic {
    Monotonic::from_millis(millis)
}

fn line(pipeline: &mut Pipeline, connection: u16, millis: u64, bytes: Vec<u8>) {
    pipeline.handle(&Event::Line {
        connection,
        at: Duration::from_millis(millis),
        sender: None,
        bytes,
    });
}

fn pipeline(names: &[&str]) -> Pipeline {
    let names: Vec<String> = names.iter().map(|&n| n.to_owned()).collect();
    Pipeline::new(&names)
}

fn selected(pipeline: &Pipeline) -> Option<String> {
    let key = Key::own(POSITION).expect("path");
    pipeline
        .cell()
        .load()
        .selected(&key)
        .map(|s| s.as_str().to_owned())
}

#[test]
fn a_line_is_applied_at_the_time_of_its_event() {
    let mut p = pipeline(&["gps"]);
    line(&mut p, 0, 1234, gll());
    p.tick(ms(1300));
    let key = Key::own(POSITION).expect("path");
    let reading = p.cell().load().get(&key, ms(1300)).expect("a position");
    assert_eq!(reading.source.as_str(), "nmea0183:gps:GPGLL");
    assert_eq!(reading.received, ms(1234));
}

#[test]
fn the_first_named_connection_is_selected_fails_over_and_returns() {
    let a = "nmea0183:a:GPGLL";
    let b = "nmea0183:b:GPGLL";
    let mut p = pipeline(&["a", "b"]);
    // The second arrives first: the order of the names decides, not the order of arrival.
    line(&mut p, 1, 900, gll());
    line(&mut p, 0, 1000, gll());
    p.tick(ms(1000));
    assert_eq!(selected(&p).as_deref(), Some(a));

    // `a` goes silent; `b` keeps sending. The position times out after 5 s.
    for t in (2000..=6000).step_by(1000) {
        line(&mut p, 1, t, gll());
        p.tick(ms(t));
        assert_eq!(selected(&p).as_deref(), Some(a), "at {t}");
    }
    line(&mut p, 1, 6100, gll());
    p.tick(ms(6100));
    assert_eq!(selected(&p).as_deref(), Some(b));

    // `a` returns and is selected again after the failback time (5 s).
    for t in (10_000..15_000).step_by(1000) {
        line(&mut p, 0, t, gll());
        line(&mut p, 1, t, gll());
        p.tick(ms(t));
        assert_eq!(selected(&p).as_deref(), Some(b), "at {t}");
    }
    line(&mut p, 0, 15_000, gll());
    line(&mut p, 1, 15_000, gll());
    p.tick(ms(15_000));
    assert_eq!(selected(&p).as_deref(), Some(a));
}

#[test]
fn the_order_of_the_names_is_the_order_of_preference() {
    let mut p = pipeline(&["b", "a"]);
    line(&mut p, 1, 1000, gll());
    line(&mut p, 0, 1000, gll());
    p.tick(ms(1100));
    assert_eq!(selected(&p).as_deref(), Some("nmea0183:b:GPGLL"));
}

#[test]
fn ticks_alone_age_values_and_fail_over() {
    let mut p = pipeline(&["a"]);
    line(&mut p, 0, 1000, gll());
    p.tick(ms(1000));
    assert!(selected(&p).is_some());
    p.tick(ms(6050));
    assert_eq!(selected(&p), None);
    let key = Key::own(POSITION).expect("path");
    let sources = p.cell().load().sources(&key, ms(6050));
    let reading = sources[0].reading.as_ref().expect("the last reading");
    assert_eq!(reading.freshness, Freshness::Stale);
}

#[test]
fn source_changes_are_taken_from_the_store_and_counted_once() {
    let mut p = pipeline(&["a", "b"]);
    assert_eq!(p.source_changes(), 0);
    line(&mut p, 0, 1000, gll());
    line(&mut p, 1, 1000, gll());
    p.tick(ms(1000));
    assert_eq!(p.source_changes(), 1);
    for t in [1100, 1200, 1300] {
        p.tick(ms(t));
    }
    assert_eq!(p.source_changes(), 1);
    line(&mut p, 1, 5000, gll());
    p.tick(ms(6100));
    assert_eq!(p.source_changes(), 2, "failover from a to b");
    p.tick(ms(6200));
    assert_eq!(p.source_changes(), 2);
}

// SPEC-0099, criterion 11: a recovery is told among the source changes and is not one of them.
#[test]
fn a_recovered_source_is_not_counted_as_a_source_change() {
    let mut p = pipeline(&["a", "b"]);
    line(&mut p, 1, 1000, gll());
    p.tick(ms(1000));
    p.tick(ms(7000));
    line(&mut p, 0, 8000, gll());
    p.tick(ms(8000));
    assert_eq!(p.source_changes(), 3, "first, lost, first again");
    for t in (9000..=16_000).step_by(1000) {
        line(&mut p, 0, t, gll());
        line(&mut p, 1, t, gll());
        p.tick(ms(t));
    }
    assert_eq!(p.source_changes(), 3);
    let alerts = p.alerts().load();
    let caution = alerts.iter().next().expect("the caution");
    assert_eq!(caution.condition, engine_api::Condition::Ended);
}

#[test]
fn lines_are_counted_by_connection_and_outcome() {
    let mut p = pipeline(&["a", "b"]);
    line(&mut p, 0, 10, gll());
    line(&mut p, 0, 20, vec![0xFF, 0xFE]);
    line(&mut p, 0, 30, b"junk".to_vec());
    line(&mut p, 0, 40, b"junk again".to_vec());
    line(&mut p, 0, 50, sentence("GPXYZ,1"));
    line(&mut p, 1, 60, sentence("HEHDT,,T"));
    assert_eq!(p.statuses().len(), 2);
    let a = Status {
        state: None,
        down: None,
        lines: 5,
        used: 1,
        not_text: 1,
        invalid: 2,
        unsupported: 1,
        no_values: 0,
        incomplete: 0,
        crowded: 0,
    };
    let b = Status {
        lines: 1,
        no_values: 1,
        ..Status::default()
    };
    assert_eq!(p.statuses(), [a, b]);
}

#[test]
fn the_state_and_reason_of_a_connection_are_kept() {
    let mut p = pipeline(&["a", "b"]);
    let state = State::Disconnected(Reason::Closed);
    for state in [State::Connected, state] {
        p.handle(&Event::State {
            connection: 1,
            at: Duration::ZERO,
            state,
        });
    }
    assert_eq!(p.statuses()[0].state, None);
    assert_eq!(p.statuses()[1].state, Some(state));
}

#[test]
fn the_reason_stays_while_retrying_and_goes_once_connected() {
    let mut p = pipeline(&["a"]);
    let mut state = |state| {
        p.handle(&Event::State {
            connection: 0,
            at: Duration::ZERO,
            state,
        });
        p.statuses()[0].down
    };
    let reason = Reason::Closed;
    assert_eq!(state(State::Disconnected(reason)), Some(reason));
    assert_eq!(state(State::Connecting), Some(reason));
    assert_eq!(state(State::Connected), None);
}

#[test]
fn an_event_of_an_unknown_connection_changes_nothing() {
    let mut p = pipeline(&["a"]);
    line(&mut p, 1, 10, gll());
    line(&mut p, u16::MAX, 10, gll());
    p.handle(&Event::State {
        connection: 9,
        at: Duration::ZERO,
        state: State::Connected,
    });
    p.tick(ms(100));
    assert!(p.cell().load().is_empty());
    assert_eq!(p.statuses(), [Status::default()]);
}

// --- SPEC-0065, criteria 5 and 6: an NMEA 2000 gateway ---------------------------------------------

fn gateways(names: &[&str], formats: &[Option<ingest::n2k::stream::GatewayFormat>]) -> Pipeline {
    let names: Vec<String> = names.iter().map(|&n| n.to_owned()).collect();
    Pipeline::with_formats(&names, formats)
}

const RAW: Option<ingest::n2k::stream::GatewayFormat> =
    Some(ingest::n2k::stream::GatewayFormat::YachtDevicesRaw);

/// The Yacht Devices lines of a 129029 from address 35: a GNSS fix at 45 degrees north, 90 west.
fn gnss_frames() -> Vec<Vec<u8>> {
    let mut data = vec![0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];
    data.extend(450_000_000_000_000_000_i64.to_le_bytes());
    data.extend((-900_000_000_000_000_000_i64).to_le_bytes());
    data.extend(i64::MAX.to_le_bytes());
    // Type GPS, method GNSS fix; then integrity and the rest unknown.
    data.push(0x10);
    data.resize(43, 0xff);
    let mut frames = Vec::new();
    let mut rest = data.as_slice();
    for counter in 0_u8.. {
        let mut frame = vec![counter];
        if counter == 0 {
            frame.push(43);
        }
        let (now, later) = rest.split_at(rest.len().min(8 - frame.len()));
        frame.extend_from_slice(now);
        frame.resize(8, 0xff);
        let bytes: Vec<String> = frame.iter().map(|b| format!("{b:02X}")).collect();
        frames.push(format!("17:33:21.108 R 0DF80523 {}", bytes.join(" ")).into_bytes());
        rest = later;
        if rest.is_empty() {
            break;
        }
    }
    frames
}

#[test]
fn a_fast_packet_reaches_the_store_with_its_last_frame() {
    let mut p = gateways(&["n2k"], &[RAW]);
    let frames = gnss_frames();
    let (last, first) = frames.split_last().expect("frames");
    for frame in first {
        line(&mut p, 0, 1000, frame.clone());
    }
    p.tick(ms(1000));
    assert_eq!(selected(&p), None);
    line(&mut p, 0, 1010, last.clone());
    p.tick(ms(1050));
    assert_eq!(selected(&p).as_deref(), Some("nmea2000:n2k:35:129029"));
    let status = &p.statuses()[0];
    assert_eq!(status.lines, frames.len() as u64);
    assert_eq!(status.used, 1);
    assert_eq!(
        (status.invalid, status.no_values, status.unsupported),
        (0, 0, 0)
    );
}

#[test]
fn a_gateway_takes_over_from_a_silent_nmea0183_connection() {
    let rapid = b"17:33:21.108 R 09F80123 80 74 D2 1A 00 17 5B CA".to_vec();
    let mut p = gateways(&["gps", "n2k"], &[None, RAW]);
    // The sentences are preferred, though the gateway's message has the better rank (SPEC-0169).
    p.prefer(&[(0, 0), (1, 1)]);
    line(&mut p, 0, 0, gll());
    line(&mut p, 1, 0, rapid.clone());
    p.tick(ms(0));
    assert_eq!(selected(&p).as_deref(), Some("nmea0183:gps:GPGLL"));
    for millis in (1000..=6000).step_by(1000) {
        line(&mut p, 1, millis, rapid.clone());
        p.tick(ms(millis));
    }
    assert_eq!(selected(&p).as_deref(), Some("nmea2000:n2k:35:129025"));
}

// SPEC-0081, criterion 9: the sources that a claim renames are not shown on.
#[test]
fn an_address_claim_takes_the_values_of_the_old_name_out() {
    let rapid = b"17:33:21.108 R 09F80123 80 74 D2 1A 00 17 5B CA".to_vec();
    let claim = b"17:33:21.108 R 18EEFF23 01 00 60 22 00 8C 50 C0".to_vec();
    let mut p = gateways(&["n2k"], &[RAW]);
    line(&mut p, 0, 1000, rapid.clone());
    p.tick(ms(1000));
    assert_eq!(selected(&p).as_deref(), Some("nmea2000:n2k:35:129025"));
    line(&mut p, 0, 1500, claim.clone());
    p.tick(ms(1500));
    assert_eq!(selected(&p), None);
    line(&mut p, 0, 2000, rapid.clone());
    p.tick(ms(2000));
    let named = "nmea2000:n2k:nc0508c0022600001:129025";
    assert_eq!(selected(&p).as_deref(), Some(named));
    // The same claim again changes nothing.
    line(&mut p, 0, 2500, claim);
    p.tick(ms(2500));
    assert_eq!(selected(&p).as_deref(), Some(named));
}

// --- SPEC-0066: AIS targets ----------------------------------------------------------------------

/// The payload of an AIS message made of fields: each a value and its length in bits.
fn armored(fields: &[(i64, u32)]) -> String {
    let mut bits: Vec<bool> = fields
        .iter()
        .flat_map(|&(value, length)| (0..length).rev().map(move |i| value >> i & 1 == 1))
        .collect();
    while !bits.len().is_multiple_of(6) {
        bits.push(false);
    }
    bits.chunks(6)
        .map(|six| {
            six.iter()
                .fold(0u8, |value, bit| value << 1 | u8::from(*bit))
        })
        .map(|value| char::from(value + if value < 40 { 48 } else { 56 }))
        .collect()
}

/// A type 1 at this place, making 10 knots to the east, with every other field not available.
fn position_report(mmsi: i64, latitude: f64, longitude: f64) -> String {
    let raw = |degrees: f64| (degrees * 600_000.0).round() as i64;
    armored(&[
        (1, 6),
        (0, 2),
        (mmsi, 30),
        (0, 4),
        (-128, 8),
        (100, 10),
        (0, 1),
        (raw(longitude), 28),
        (raw(latitude), 27),
        (900, 12),
        (511, 9),
        (7, 6),
        (0, 25),
    ])
}

/// A type 5 with this name and nothing else, 424 bits: two sentences of 62 and 9 characters.
fn static_data(mmsi: i64, name: &str) -> String {
    let mut fields = vec![(5, 6), (0, 2), (mmsi, 30), (0, 2), (0, 30), (0, 42)];
    fields.extend((0..20).map(|i| {
        let letter = name.as_bytes().get(i).copied().unwrap_or(b'@');
        (i64::from(letter % 64), 6)
    }));
    fields.push((0, 60));
    fields.extend([(0, 60), (0, 60), (0, 12)]);
    armored(&fields)
}

/// The two sentences of a [`static_data`] payload, without their line ends.
fn two_sentences(payload: &str, sequence: u8) -> [String; 2] {
    let (first, second) = payload.split_at(60);
    [
        ais(&format!("AIVDM,2,1,{sequence},A,{first},0")),
        ais(&format!("AIVDM,2,2,{sequence},A,{second},2")),
    ]
}

fn ais(body: &str) -> String {
    format!("!{body}*{:02X}", checksum(body))
}

const SHIP: i64 = 211_000_001;

// Criterion 10.
#[test]
fn each_connection_joins_its_own_sentences() {
    let mut p = pipeline(&["a", "b"]);
    let a = two_sentences(&static_data(SHIP, "ANNA"), 3);
    let b = two_sentences(&static_data(SHIP + 1, "BERTA"), 3);
    for (time, connection, sentence) in [
        (10, 0, &a[0]),
        (20, 1, &b[0]),
        (30, 0, &a[1]),
        (40, 1, &b[1]),
    ] {
        line(&mut p, connection, time, sentence.clone().into_bytes());
    }
    p.tick(ms(100));
    let snapshot = p.cell().load();
    let found: Vec<_> = snapshot
        .targets()
        .map(|target| {
            let name = target.name().expect("a name");
            (
                target.mmsi(),
                name.value.clone(),
                name.source.as_str().to_owned(),
                name.received,
            )
        })
        .collect();
    let expected = [
        (
            211_000_001,
            Some("ANNA".into()),
            "nmea0183:a:AIVDM".to_owned(),
            ms(30),
        ),
        (
            211_000_002,
            Some("BERTA".into()),
            "nmea0183:b:AIVDM".to_owned(),
            ms(40),
        ),
    ];
    assert_eq!(found, expected);
    assert!(p.statuses().iter().all(|status| status.used == 2));
}

#[test]
fn an_ais_line_is_used_unless_it_cannot_be_read() {
    let mut p = pipeline(&["a"]);
    let position = position_report(SHIP, 53.5, 9.9);
    let [first, second] = two_sentences(&static_data(SHIP, "ANNA"), 3);
    let lines = [
        ais(&format!("AIVDM,1,1,,A,{position},0")),
        ais(&format!("AIVDO,1,1,,A,{position},0")),
        // It says nothing about targets, and it is whole.
        first.replace("AIVDM", "AIVDO"),
        first.clone(),
        second.clone(),
        ais("AIVDM,1,1,,A,15,0"),
        second,
    ];
    for (time, text) in (10..).step_by(10).zip(lines) {
        let body = text
            .trim_start_matches('!')
            .split('*')
            .next()
            .expect("a body");
        line(&mut p, 0, time, ais(body).into_bytes());
    }
    p.tick(ms(100));
    let status = &p.statuses()[0];
    assert_eq!((status.lines, status.used, status.invalid), (7, 5, 2));
    assert_eq!(status.incomplete, 0);
    // The first sentence of the own message still waits; after 3 s it is given up.
    p.tick(ms(4000));
    assert_eq!(p.statuses()[0].incomplete, 1);
    let snapshot = p.cell().load();
    let target = snapshot.target(211_000_001).expect("the ship");
    assert!(target.is_own());
    // Counts of the store.
    assert_eq!((p.ignored_reports(), p.replaced_targets()), (0, 0));
    let late = ais(&format!("AIVDM,1,1,,A,{position},0")).into_bytes();
    line(&mut p, 0, 5, late);
    assert_eq!(p.ignored_reports(), 1);
}

// --- SPEC-0069: the received course ----------------------------------------------------------------

fn rmb(name: &str) -> Vec<u8> {
    sentence(&format!("GPRMB,A,0.30,R,,{name},,,,,2.5,075.0,3.2,V,A"))
}

// Criterion 12.
#[test]
fn a_connection_that_the_engine_sends_a_course_to_gives_none() {
    let mut p = pipeline(&["a", "b"]);
    // Also what was received just before.
    line(&mut p, 0, 0, rmb("BEFORE"));
    p.tick(ms(5));
    assert_eq!(p.cell().load().received_courses(ms(5)).len(), 1);
    p.set_sends_course(0, true);
    line(&mut p, 0, 10, rmb("ECHO"));
    p.tick(ms(100));
    assert!(p.cell().load().received_courses(ms(100)).is_empty());
    assert_eq!(p.statuses()[0].used, 2);
    line(&mut p, 1, 200, rmb("PLOTTER"));
    p.tick(ms(200));
    let found = p.cell().load().received_course(ms(200)).expect("a course");
    assert_eq!(found.sender.as_str(), "nmea0183:b:GP");
    // To the first one, away from it, and to the second one.
    assert_eq!(p.source_changes(), 3);
    p.set_sends_course(0, false);
    line(&mut p, 0, 300, rmb("REAL"));
    p.tick(ms(300));
    assert_eq!(p.cell().load().received_courses(ms(300)).len(), 2);
}

// --- SPEC-0074: late connections --------------------------------------------------------------------

fn late(names: &[&str], connection: u16, seconds: u64) -> Pipeline {
    let mut p = pipeline(names);
    p.set_late(connection, Duration::from_secs(seconds));
    p
}

fn ship_at(p: &mut Pipeline, connection: u16, millis: u64, latitude: f64) {
    let body = format!("AIVDM,1,1,,A,{},0", position_report(SHIP, latitude, 9.9));
    line(p, connection, millis, ais(&body).into_bytes());
}

#[test]
fn late_positions_of_a_ship_are_old_and_not_fresh() {
    let mut p = late(&["feed"], 0, 300);
    ship_at(&mut p, 0, 1_000_000, 53.5);
    p.tick(ms(1_000_000));
    let snapshot = p.cell().load();
    let target = snapshot.target(211_000_001).expect("the ship");
    let motion = target.motion(ms(1_000_000)).expect("a motion");
    assert_eq!(motion.group.received, ms(700_000));
    assert_eq!(motion.freshness, Freshness::Stale);
}

#[test]
fn late_positions_do_not_move_a_ship_heard_since() {
    let mut p = late(&["own", "feed"], 1, 300);
    ship_at(&mut p, 0, 900_000, 53.5);
    p.tick(ms(900_000));
    ship_at(&mut p, 1, 1_000_000, 54.0);
    p.tick(ms(1_000_000));
    let snapshot = p.cell().load();
    let target = snapshot.target(211_000_001).expect("the ship");
    let motion = target.motion(ms(1_000_000)).expect("a motion");
    assert_eq!(motion.group.source.as_str(), "nmea0183:own:AIVDM");
    assert_eq!(motion.group.received, ms(900_000));
}

#[test]
fn late_by_a_little_is_live_and_ages_sooner() {
    let mut p = late(&["gps"], 0, 2);
    line(&mut p, 0, 10_000, gll());
    p.tick(ms(10_000));
    let key = Key::own(POSITION).expect("path");
    let snapshot = p.cell().load();
    let reading = snapshot.get(&key, ms(10_000)).expect("a position");
    assert_eq!(reading.received, ms(8_000));
    assert_eq!(reading.freshness, Freshness::Fresh);
    let reading = snapshot.get(&key, ms(13_001)).expect("a position");
    assert_eq!(reading.freshness, Freshness::Stale);
}

#[test]
fn late_beyond_the_timeout_is_never_selected_and_gives_no_course() {
    let mut p = late(&["feed"], 0, 10);
    line(&mut p, 0, 100_000, gll());
    line(&mut p, 0, 100_000, rmb("FAR"));
    p.tick(ms(100_000));
    assert_eq!(selected(&p), None);
    assert!(p.cell().load().received_courses(ms(100_000)).is_empty());
}

#[test]
fn late_lines_from_before_the_start_are_counted_and_not_taken() {
    let mut p = late(&["feed"], 0, 300);
    ship_at(&mut p, 0, 299_999, 53.5);
    line(&mut p, 0, 299_999, gll());
    p.tick(ms(299_999));
    let snapshot = p.cell().load();
    assert_eq!(snapshot.targets().count(), 0);
    let key = Key::own(POSITION).expect("path");
    assert!(snapshot.sources(&key, ms(299_999)).is_empty());
    assert_eq!(p.statuses()[0].lines, 2);
    assert_eq!(p.statuses()[0].used, 2);
}

// --- SPEC-0075: assigned transducers ----------------------------------------------------------------

#[test]
fn assigned_path_is_fresh_for_its_time() {
    const FRIDGE: &str = "environment.inside.refrigerator.temperature";
    let fridge = ingest::mapping::assigned::Assignment::new('C', "T", FRIDGE).expect("paired");
    let mut p = Pipeline::with_transducers(&["eng".to_owned()], &[vec![fridge]]);
    line(&mut p, 0, 1_000, sentence("IIXDR,C,4,C,T"));
    p.tick(ms(1_000));
    let key = Key::own(FRIDGE).expect("path");
    let snapshot = p.cell().load();
    let at = |millis| snapshot.get(&key, ms(millis)).expect("a value").freshness;
    assert_eq!(at(61_000), Freshness::Fresh);
    assert_eq!(at(61_001), Freshness::Stale);
    assert_eq!(p.statuses()[0].used, 1);
}

// SPEC-0075, criterion 6.
#[test]
fn assigned_path_is_of_one_connection() {
    const FRIDGE: &str = "environment.inside.refrigerator.temperature";
    let fridge = ingest::mapping::assigned::Assignment::new('C', "T", FRIDGE).expect("paired");
    let names = ["eng".to_owned(), "other".to_owned()];
    let mut p = Pipeline::with_transducers(&names, &[vec![fridge]]);
    line(&mut p, 1, 1_000, sentence("IIXDR,C,4,C,T"));
    p.tick(ms(1_000));
    let key = Key::own(FRIDGE).expect("path");
    assert!(p.cell().load().sources(&key, ms(1_000)).is_empty());
}

// --- SPEC-0077: connections that come, go and change place ------------------------------------------

fn added(pipeline: &mut Pipeline, name: &str) -> u16 {
    pipeline
        .add(&Source {
            name: name.to_owned(),
            format: None,
            interface: None,
            late: Duration::ZERO,
            transducers: Vec::new(),
            log: false,
            ..Source::default()
        })
        .expect("a free place")
}

// Criterion 7.
#[test]
fn a_new_order_is_followed_at_once() {
    let mut p = pipeline(&["a", "b"]);
    line(&mut p, 0, 0, gll());
    line(&mut p, 1, 0, gll());
    p.tick(ms(100));
    assert_eq!(selected(&p).as_deref(), Some("nmea0183:a:GPGLL"));
    p.prefer(&[(1, 0), (0, 1)]);
    p.tick(ms(200));
    assert_eq!(selected(&p).as_deref(), Some("nmea0183:b:GPGLL"));
}

// Criterion 8.
#[test]
fn a_removed_connection_is_not_live_and_the_next_takes_over() {
    let mut p = pipeline(&["a", "b"]);
    line(&mut p, 0, 0, gll());
    line(&mut p, 1, 0, gll());
    p.tick(ms(100));
    p.remove(0);
    p.tick(ms(200));
    assert_eq!(selected(&p).as_deref(), Some("nmea0183:b:GPGLL"));
    // What it had read before it went is not applied.
    line(&mut p, 0, 250, gll());
    p.tick(ms(300));
    assert_eq!(selected(&p).as_deref(), Some("nmea0183:b:GPGLL"));
    p.remove(1);
    p.tick(ms(400));
    assert_eq!(selected(&p), None);
}

#[test]
fn a_connection_that_comes_back_under_its_name_is_heard_even_when_later() {
    let mut p = pipeline(&["a"]);
    line(&mut p, 0, 20_000, gll());
    p.tick(ms(20_000));
    p.remove(0);
    let again = added(&mut p, "a");
    p.set_late(again, Duration::from_secs(2));
    p.prefer(&[(again, 0)]);
    line(&mut p, again, 20_100, gll());
    p.tick(ms(20_100));
    assert_eq!(selected(&p).as_deref(), Some("nmea0183:a:GPGLL"));
}

#[test]
fn a_removed_connection_takes_its_course_and_own_mmsi_with_it() {
    let mut p = pipeline(&["a"]);
    line(&mut p, 0, 0, rmb("WPT1"));
    let own = position_report(211_000_001, 53.5, 9.9);
    line(
        &mut p,
        0,
        0,
        ais(&format!("AIVDO,1,1,,A,{own},0")).into_bytes(),
    );
    line(
        &mut p,
        0,
        0,
        ais(&format!("AIVDM,1,1,,A,{own},0")).into_bytes(),
    );
    p.tick(ms(100));
    let snapshot = p.cell().load();
    assert!(snapshot.received_course(ms(100)).is_some());
    assert!(snapshot.target(211_000_001).is_some());
    p.remove(0);
    p.tick(ms(200));
    let snapshot = p.cell().load();
    assert!(snapshot.received_course(ms(200)).is_none());
    // The target it heard stays; only that it was the own vessel is forgotten.
    let target = snapshot.target(211_000_001).expect("still there");
    assert!(!target.is_own());
}

#[test]
fn a_new_connection_takes_no_number_that_is_still_in_use() {
    let mut p = pipeline(&["a", "b"]);
    let c = added(&mut p, "c");
    assert_eq!(c, 2);
    p.remove(1);
    assert_eq!(added(&mut p, "d"), 1);
}

// A connection that is opened anew does not get its old places back with its name.
#[test]
fn a_receiver_that_was_opened_anew_does_not_hold_the_ships_it_moved() {
    let mut p = pipeline(&["a", "b"]);
    ship_at(&mut p, 0, 1_000, 53.5);
    p.remove(0);
    let again = added(&mut p, "a");
    p.prefer(&[(again, 0), (1, 1)]);
    ship_at(&mut p, 1, 2_000, 54.0);
    p.tick(ms(2_100));
    let target = p.cell().load().target(211_000_001).cloned().expect("ship");
    let motion = target.motion(ms(2_100)).expect("motion");
    assert_eq!(motion.group.source.as_str(), "nmea0183:b:AIVDM");
}

#[test]
fn removing_a_connection_does_not_cut_short_another_ones_failback() {
    let mut p = pipeline(&["a", "x", "b"]);
    line(&mut p, 2, 0, gll());
    line(&mut p, 1, 0, gll());
    p.tick(ms(100));
    line(&mut p, 2, 8_000, gll());
    p.tick(ms(8_000));
    assert_eq!(selected(&p).as_deref(), Some("nmea0183:b:GPGLL"));
    // `a` has just come.
    line(&mut p, 0, 8_100, gll());
    p.tick(ms(8_100));
    p.remove(1);
    p.tick(ms(8_200));
    assert_eq!(selected(&p).as_deref(), Some("nmea0183:b:GPGLL"));
}

// Criterion 7: the course follows too.
#[test]
fn a_new_order_is_followed_at_once_by_the_received_course() {
    let mut p = pipeline(&["a", "b"]);
    line(&mut p, 0, 0, rmb("ONE"));
    line(&mut p, 1, 0, rmb("TWO"));
    p.tick(ms(100));
    p.prefer(&[(1, 0), (0, 1)]);
    p.tick(ms(200));
    let course = p.cell().load().received_course(ms(200)).expect("a course");
    assert_eq!(course.sender.as_str(), "nmea0183:b:GP");
}

#[test]
fn an_id_whose_events_may_still_come_is_not_given_again() {
    let mut p = pipeline(&["a", "b"]);
    p.remove(0);
    let source = Source {
        name: "c".to_owned(),
        ..Source::default()
    };
    assert_eq!(p.add_avoiding(&source, &BTreeSet::from([0])), Some(2));
    assert_eq!(p.add_avoiding(&source, &BTreeSet::new()), Some(0));
}

// Criterion 9.
#[test]
fn a_change_of_the_link_opens_anew_and_a_change_of_order_or_name_does_not() {
    let base = documents::read(
        "a",
        "schema = 1\nkind = \"serial\"\npath = \"/dev/x\"\nspeed = 4800\n",
    )
    .expect("a document");
    let changed = |change: fn(&mut Connection)| {
        let mut other = base.clone();
        change(&mut other);
        same_link(&base, &other)
    };
    assert!(changed(|c| c.priority = 1));
    assert!(changed(|c| c.label = "Mast".to_owned()));
    assert!(!changed(
        |c| c.kind = Kind::Serial("/dev/x".to_owned(), Baud::Auto)
    ));
    assert!(!changed(|c| c.format = Some(GatewayFormat::Ikonvert)));
    assert!(!changed(|c| c.late = Duration::from_secs(1)));
    assert!(!changed(|c| {
        c.transducers = Assignment::new('A', "R", "steering.rudderAngle")
            .into_iter()
            .collect();
    }));
}

// --- SPEC-0085: the course and the AIS of an NMEA 2000 gateway --------------------------------------

const ACTISENSE: Option<ingest::n2k::stream::GatewayFormat> =
    Some(ingest::n2k::stream::GatewayFormat::ActisenseAscii);

/// An Actisense ASCII line for `pgn` from address 0x23, with each field set to a raw number.
fn n2k(pgn: u32, len: usize, codes: &[(&str, u64)]) -> Vec<u8> {
    let definition = &ingest::n2k::pgn::definitions(pgn)[0];
    let mut data = vec![0u8; len];
    for (id, code) in codes {
        let f = definition
            .fields
            .iter()
            .find(|f| f.id == *id)
            .unwrap_or_else(|| panic!("no field {id}"));
        for bit in 0..usize::from(f.bit_length) {
            if (code >> bit) & 1 == 1 {
                let at = usize::from(f.bit_offset) + bit;
                data[at / 8] |= 1 << (at % 8);
            }
        }
    }
    let hex: String = data.iter().map(|b| format!("{b:02X}")).collect();
    format!("A173321.107 23FF3 {pgn:05X} {hex}").into_bytes()
}

fn off_track() -> Vec<u8> {
    n2k(129_283, 8, &[("xte", 10_000)])
}

fn shown_course(p: &Pipeline, millis: u64) -> Option<String> {
    let snapshot = p.cell().load();
    let course = snapshot.received_course(ms(millis))?;
    Some(course.sender.as_str().to_owned())
}

// Criterion 5.
#[test]
fn the_order_of_the_connections_picks_the_course_of_either_network() {
    for (names, formats, first, second) in [
        (
            ["bus", "gps"],
            [ACTISENSE, None],
            "nmea2000:bus:35",
            "nmea0183:gps:GP",
        ),
        (
            ["gps", "bus"],
            [None, ACTISENSE],
            "nmea0183:gps:GP",
            "nmea2000:bus:35",
        ),
    ] {
        let mut p = gateways(&names, &formats);
        let bus = u16::from(formats[1].is_some());
        // The least preferred one is heard first.
        for connection in [1, 0] {
            let bytes = if connection == bus {
                off_track()
            } else {
                rmb("MARK")
            };
            line(&mut p, connection, 0, bytes);
        }
        p.tick(ms(100));
        assert_eq!(shown_course(&p, 100).as_deref(), Some(first));
        p.prefer(&[(1, 0), (0, 1)]);
        p.tick(ms(200));
        assert_eq!(shown_course(&p, 200).as_deref(), Some(second));
    }
}

#[test]
fn a_gateway_that_the_engine_sends_a_course_to_gives_none() {
    let mut p = gateways(&["bus"], &[ACTISENSE]);
    line(&mut p, 0, 0, off_track());
    p.tick(ms(5));
    assert_eq!(shown_course(&p, 5).as_deref(), Some("nmea2000:bus:35"));
    p.set_sends_course(0, true);
    line(&mut p, 0, 10, off_track());
    p.tick(ms(100));
    assert_eq!(shown_course(&p, 100), None);
}

#[test]
fn an_address_claim_takes_the_course_of_the_old_name_out() {
    let claim = b"A173321.107 23FF6 0EE00 01006022008C50C0".to_vec();
    let mut p = gateways(&["bus"], &[ACTISENSE]);
    line(&mut p, 0, 1000, off_track());
    p.tick(ms(1000));
    assert_eq!(shown_course(&p, 1000).as_deref(), Some("nmea2000:bus:35"));
    line(&mut p, 0, 1500, claim);
    p.tick(ms(1500));
    assert_eq!(shown_course(&p, 1500), None);
}

// The place of a gateway among the connections also holds for its AIS targets (SPEC-0072).
#[test]
fn a_gateway_listed_first_keeps_a_ship_from_a_later_connection() {
    let report = n2k(129_038, 28, &[("userId", SHIP as u64)]);
    let mut p = gateways(&["bus", "feed"], &[ACTISENSE, None]);
    line(&mut p, 0, 0, report);
    ship_at(&mut p, 1, 1000, 54.0);
    p.tick(ms(1000));
    let snapshot = p.cell().load();
    let target = snapshot.target(211_000_001).expect("the ship");
    let motion = target.motion(ms(1000)).expect("a motion");
    assert_eq!(motion.group.source.as_str(), "nmea2000:bus:35:129038");
}

// SPEC-0098: the pipeline computes both true winds from sentences.
#[test]
fn true_wind_is_computed_from_sentences_and_an_instrument_wins() {
    let mut p = pipeline(&["a"]);
    let send = |p: &mut Pipeline, at: u64, body: &str| line(p, 0, at, sentence(body));
    let speed = |p: &Pipeline, path: &str, at: u64| {
        let key = Key::own(path).expect("path");
        let reading = p.cell().load().get(&key, ms(at))?;
        Some(reading.source.as_str().to_owned())
    };
    send(&mut p, 1000, "IIMWV,045.0,R,8.0,M,A");
    send(&mut p, 1000, "IIVHW,000.0,T,,M,9.7,N,,K");
    send(&mut p, 1000, "IIHDT,000.0,T");
    send(&mut p, 1000, "GPVTG,030.0,T,,M,11.7,N,,K,A");
    p.tick(ms(1000));
    p.tick(ms(1100));
    for (path, source) in [
        ("environment.wind.speedTrue", "derived:true-wind-water"),
        ("environment.wind.angleTrueWater", "derived:true-wind-water"),
        ("environment.wind.directionTrue", "derived:true-wind-ground"),
        (
            "environment.wind.speedOverGround",
            "derived:true-wind-ground",
        ),
        (
            "environment.wind.angleTrueGround",
            "derived:true-wind-ground",
        ),
    ] {
        assert_eq!(speed(&p, path, 1100).as_deref(), Some(source), "{path}");
    }
    // The instrument's own true wind is preferred, from its first failback on.
    for at in (2000..=8000).step_by(1000) {
        send(&mut p, at, "IIMWV,045.0,R,8.0,M,A");
        send(&mut p, at, "IIMWV,080.0,T,6.0,M,A");
        send(&mut p, at, "IIVHW,000.0,T,,M,9.7,N,,K");
        p.tick(ms(at));
    }
    assert_eq!(
        speed(&p, "environment.wind.speedTrue", 8000).as_deref(),
        Some("nmea0183:a:IIMWV")
    );
}

// SPEC-0099, criterion 1, end to end.
#[test]
fn a_silent_gps_raises_a_caution_and_a_removed_connection_does_not() {
    let mut p = pipeline(&["a", "b"]);
    line(&mut p, 0, 1000, gll());
    line(&mut p, 1, 1000, gll());
    p.tick(ms(1000));
    assert!(p.alerts().load().is_empty());
    line(&mut p, 1, 7000, gll());
    p.tick(ms(7000));
    let alerts = p.alerts().load();
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].identity.kind, "source.replaced");
    assert_eq!(p.acknowledge(alerts[0].id, "crew", ms(7100)), Ok(()));
    assert_eq!(p.drain_alert_transitions().len(), 2);
    p.remove(0);
    p.tick(ms(7200));
    assert!(p.alerts().load().is_empty());
    p.remove(1);
    p.tick(ms(7300));
    assert!(p.alerts().load().is_empty());
}

// SPEC-0100: the pipeline passes a silence on, and its ticks end it.
#[test]
fn a_silenced_caution_sounds_again_after_thirty_seconds() {
    let mut p = pipeline(&["a", "b"]);
    line(&mut p, 0, 1000, gll());
    line(&mut p, 1, 1000, gll());
    p.tick(ms(1000));
    line(&mut p, 1, 7000, gll());
    p.tick(ms(7000));
    let id = p.alerts().load()[0].id;
    assert_eq!(p.silence(id, "crew", ms(7000)), Ok(()));
    line(&mut p, 1, 37_000, gll());
    p.tick(ms(37_000));
    assert_eq!(p.alerts().load()[0].silence, None);
}

// SPEC-0099: a device that only gets its name is not lost.
#[test]
fn an_address_claim_raises_no_caution() {
    let rapid = b"17:33:21.108 R 09F80123 80 74 D2 1A 00 17 5B CA".to_vec();
    let claim = b"17:33:21.108 R 18EEFF23 01 00 60 22 00 8C 50 C0".to_vec();
    let mut p = gateways(&["n2k"], &[RAW]);
    line(&mut p, 0, 1000, rapid);
    p.tick(ms(1000));
    line(&mut p, 0, 1500, claim);
    p.tick(ms(1500));
    assert!(p.alerts().load().is_empty());
}

// SPEC-0113, criterion 1, from a sentence.
#[test]
fn an_own_transmission_with_another_number_is_a_warning() {
    let mut p = pipeline(&["ais"]);
    p.set_own_mmsi(Some(211_000_001));
    let vdo = ais_own(244_000_002);
    line(&mut p, 0, 1000, vdo);
    p.tick(ms(1100));
    let alerts = p.alerts().load();
    let found = alerts
        .iter()
        .find(|a| a.identity.kind == "ais.own-mmsi-mismatch");
    let values = &found.expect("a warning").details.values;
    assert_eq!(values[1], ("sent".into(), 244_000_002.0));
}

/// A position report of class A of the own transponder, as `!AIVDO`.
fn ais_own(mmsi: u32) -> Vec<u8> {
    let mut bits = vec![0_u8, 0, 0, 0, 0, 1, 0, 0];
    bits.extend((0..30).rev().map(|bit| u8::from((mmsi >> bit) & 1 == 1)));
    bits.resize(168, 0);
    let payload: String = bits
        .chunks(6)
        .map(|six| {
            let value = six.iter().fold(0_u8, |v, bit| (v << 1) | bit);
            char::from(if value < 40 { value + 48 } else { value + 56 })
        })
        .collect();
    let body = format!("AIVDO,1,1,,,{payload},0");
    let sum = body.bytes().fold(0_u8, |sum, byte| sum ^ byte);
    format!("!{body}*{sum:02X}").into_bytes()
}

// SPEC-0110, criteria 1 and 3, end to end.
#[test]
fn a_shallow_depth_from_a_sentence_is_an_alarm_that_goes_unknown() {
    let mut p = pipeline(&["gps"]);
    let limit = crate::limits::read(
        "shallow",
        "schema = 1\npath = \"environment.depth.belowTransducer\"\nbelow = 3\ndelay = 0\n",
    )
    .expect("a limit");
    p.set_limits(&[limit], ms(0));
    line(&mut p, 0, 1000, sentence("SDDBT,6.6,f,2.0,M,1.1,F"));
    p.tick(ms(1100));
    let live = |p: &Pipeline| {
        let list = p.alerts().load();
        let found = list.iter().find(|a| a.identity.kind == "limit");
        found.map(|a| a.condition)
    };
    assert_eq!(live(&p), Some(Condition::Active));
    p.tick(ms(60_000));
    assert_eq!(live(&p), Some(Condition::Unknown));
}

// --- SPEC-0114: man overboard and distress beacons ------------------------------------------------

fn beacons(p: &Pipeline) -> Vec<(String, engine_api::Condition)> {
    p.alerts()
        .load()
        .iter()
        .filter(|a| a.identity.kind == "mob" || a.identity.kind.starts_with("ais."))
        .map(|a| (a.identity.kind.to_string(), a.condition))
        .collect()
}

/// A position report of class A, as `!AIVDM`.
fn ais_moving(mmsi: u32, latitude: f64, longitude: f64, knots: f64, course: f64) -> Vec<u8> {
    let mut bits = Vec::new();
    let mut put = |value: i64, width: u32| {
        for bit in (0..width).rev() {
            bits.push((value >> bit) & 1);
        }
    };
    let tenth_of = |value: f64| (value * 10.0).round() as i64;
    let angle = |degrees: f64| (degrees * 600_000.0).round() as i64;
    put(1, 6);
    put(0, 2);
    put(i64::from(mmsi), 30);
    put(0, 4);
    put(-128, 8);
    put(tenth_of(knots), 10);
    put(0, 1);
    put(angle(longitude), 28);
    put(angle(latitude), 27);
    put(tenth_of(course), 12);
    put(511, 9);
    put(60, 6);
    put(0, 25);
    let payload: String = bits
        .chunks(6)
        .map(|six| {
            let value = six
                .iter()
                .fold(0_u8, |v, bit| (v << 1) | u8::from(*bit == 1));
            char::from(if value < 40 { value + 48 } else { value + 56 })
        })
        .collect();
    let body = format!("AIVDM,1,1,,A,{payload},0");
    let sum = body.bytes().fold(0_u8, |sum, byte| sum ^ byte);
    format!("!{body}*{sum:02X}").into_bytes()
}

// SPEC-0113, criterion 2: the same from NMEA 2000.
#[test]
fn an_own_transmission_on_the_bus_with_another_number_is_a_warning() {
    let mut p = gateways(&["bus"], &[ACTISENSE]);
    p.set_own_mmsi(Some(211_000_001));
    let own = n2k(
        129_038,
        28,
        &[("userId", 244_000_002), ("aisTransceiverInformation", 2)],
    );
    line(&mut p, 0, 1000, own);
    p.tick(ms(1100));
    let alerts = p.alerts().load();
    let found = alerts
        .iter()
        .find(|a| a.identity.kind == "ais.own-mmsi-mismatch");
    assert!(found.is_some(), "{alerts:?}");
}

// SPEC-0113, criterion 9.
#[test]
fn taking_the_connection_away_ends_the_own_mmsi_warning() {
    let mut p = pipeline(&["ais"]);
    p.set_own_mmsi(Some(211_000_001));
    line(&mut p, 0, 1000, ais_own(244_000_002));
    p.tick(ms(1100));
    p.remove(0);
    p.tick(ms(1200));
    let alerts = p.alerts().load();
    let found = alerts
        .iter()
        .find(|a| a.identity.kind == "ais.own-mmsi-mismatch");
    assert_eq!(found.map(|a| a.condition), Some(Condition::Ended));
}

// SPEC-0108, criterion 2, end to end.
#[test]
fn a_vessel_coming_head_on_is_an_alarm_from_its_sentences() {
    let mut p = pipeline(&["gps"]);
    // At 48°07.038'N 011°31.000'E, going north at 5 knots.
    let rmc = sentence("GPRMC,123519,A,4807.038,N,01131.000,E,005.0,000.0,230394,,,A");
    line(&mut p, 0, 1000, rmc);
    let other = ais_moving(244_000_001, 48.1473, 11.0 + 31.0 / 60.0, 5.0, 180.0);
    line(&mut p, 0, 1000, other);
    p.tick(ms(1100));
    let alerts = p.alerts().load();
    let alarm = alerts.iter().find(|a| a.identity.kind == "ais.cpa");
    let alarm = alarm.expect("an alarm");
    assert_eq!(alarm.identity.subject, Subject::Target(244_000_001));
}

// --- SPEC-0112: engine and transmission warnings --------------------------------------------------

/// The kinds of the alerts and their conditions, in order.
fn warnings(p: &Pipeline) -> Vec<(String, engine_api::Condition)> {
    p.alerts()
        .load()
        .iter()
        .filter(|a| {
            let kind = &a.identity.kind;
            kind.starts_with("engine.") || kind.starts_with("transmission.")
        })
        .map(|a| (a.identity.kind.to_string(), a.condition))
        .collect()
}

// Criteria 5, 6 and 9.
#[test]
fn a_replayed_notification_and_the_button_raise_emergencies() {
    use engine_api::Condition::{Active, Ended};
    let mut p = gateways(&["n2k"], &[ACTISENSE]);
    let notification = |status| {
        n2k(
            127_233,
            35,
            &[("mobEmitterId", 9), ("manOverboardStatus", status)],
        )
    };
    line(&mut p, 0, 100, notification(2));
    p.tick(ms(100));
    assert_eq!(beacons(&p), [], "a test");
    line(&mut p, 0, 150, ais_position(970_000_002, 15));
    p.tick(ms(150));
    line(&mut p, 0, 200, notification(1));
    p.tick(ms(200));
    assert_eq!(beacons(&p), [("mob".to_owned(), Active)]);
    line(&mut p, 0, 300, notification(3));
    p.tick(ms(300));
    assert_eq!(beacons(&p), [("mob".to_owned(), Ended)]);
    assert_eq!(p.statuses()[0].used, 3, "{:?}", p.statuses());

    assert_eq!(p.raise_mob("deck", ms(400)), Ok(()));
    assert_eq!(beacons(&p)[1], ("mob".to_owned(), Active));
    let id = p.alerts().load()[1].id;
    assert_eq!(p.end_alert(id, "deck", ms(500)), Ok(()));
    assert_eq!(beacons(&p)[1], ("mob".to_owned(), Ended));
}

/// A position report (type 1) of `mmsi` with this navigation status, as a receiver gives it.
fn ais_position(mmsi: u32, status: u32) -> Vec<u8> {
    let mut bits = Vec::new();
    let mut push = |value: i64, width: u32| {
        bits.extend((0..width).rev().map(|bit| u8::from(value >> bit & 1 == 1)));
    };
    push(1, 6);
    push(0, 2);
    push(mmsi.into(), 30);
    push(status.into(), 4);
    push(-128, 8); // rate of turn not available
    push(0, 10); // speed
    push(0, 1);
    push(-4 * 600_000, 28); // longitude
    push(48 * 600_000, 27);
    push(0, 12);
    push(511, 9);
    push(1, 6); // time stamp
    push(0, 6 + 19 - 2);
    bits.resize(168, 0);
    let armoured: String = bits
        .chunks(6)
        .map(|six| {
            let value = six.iter().fold(0_u8, |all, &bit| all << 1 | bit);
            char::from(if value < 40 { value + 48 } else { value + 56 })
        })
        .collect();
    let body = format!("AIVDM,1,1,,A,{armoured},0");
    format!("!{body}*{:02X}", checksum(&body)).into_bytes()
}

// Criteria 1, 4 and 9: a beacon heard by the receiver.
#[test]
fn a_heard_beacon_raises_and_is_unknown_after_ten_silent_minutes() {
    use engine_api::Condition::{Active, Unknown};
    let mut p = pipeline(&["ais"]);
    line(&mut p, 0, 1000, ais_position(970_000_001, 14));
    p.tick(ms(1000));
    assert_eq!(
        beacons(&p),
        [("ais.sart".to_owned(), Active)],
        "{:?}",
        p.statuses()
    );
    let alert = p.alerts().load()[0].clone();
    let position = alert.details.position.expect("a position");
    assert!((position.latitude_degrees() - 48.0).abs() < 1e-6);
    p.tick(ms(600_999));
    assert_eq!(beacons(&p), [("ais.sart".to_owned(), Active)]);
    p.tick(ms(601_000));
    assert_eq!(beacons(&p), [("ais.sart".to_owned(), Unknown)]);
}

// Criterion 6: the button takes the position that can be relied on, and no other.
#[test]
fn the_button_takes_a_fresh_position_and_no_stale_one() {
    for (at, fixed) in [(1500, true), (60_000, false)] {
        let mut p = pipeline(&["gps"]);
        line(&mut p, 0, 1000, gll());
        p.tick(ms(1000));
        p.tick(ms(at));
        p.raise_mob("deck", ms(at)).expect("raised");
        let alert = p
            .alerts()
            .load()
            .iter()
            .find(|a| a.identity.kind == "mob")
            .cloned();
        let position = alert.expect("the alarm").details.position;
        assert_eq!(position.is_some(), fixed, "at {at}");
    }
}

// Criteria 4 and 9: an engine overheats, recovers, and another goes silent.
#[test]
fn a_replayed_overheating_raises_one_alarm_that_ends() {
    use engine_api::Condition::{Active, Ended, Unknown};
    let mut p = gateways(&["n2k"], &[ACTISENSE]);
    let status = |bits| {
        n2k(
            127_489,
            26,
            &[
                ("instance", 0),
                ("discreteStatus1", bits),
                ("discreteStatus2", 0),
            ],
        )
    };
    for t in 1..=20_u64 {
        let bits = if (5..10).contains(&t) { 0b10 } else { 0 };
        line(&mut p, 0, t * 1000, status(bits));
        p.tick(ms(t * 1000));
    }
    assert_eq!(
        warnings(&p),
        [("engine.over-temperature".to_owned(), Ended)]
    );
    assert_eq!(p.statuses()[0].used, 20);

    let gearbox = |bits| n2k(127_493, 8, &[("instance", 1), ("discreteStatus1", bits)]);
    line(&mut p, 0, 21_000, gearbox(0b100));
    p.tick(ms(21_000));
    let pressure = "transmission.low-oil-pressure".to_owned();
    assert_eq!(warnings(&p)[1], (pressure.clone(), Active));
    // Criterion 6: a byte that is not given changes nothing.
    line(&mut p, 0, 22_000, gearbox(0xff));
    p.tick(ms(51_999));
    assert_eq!(warnings(&p).len(), 2);
    p.tick(ms(52_000));
    assert_eq!(warnings(&p)[1], (pressure, Unknown));
}

// Criteria 6, 7 and 10: the values of a message with a status, a short one, and an address claim.
#[test]
fn a_status_message_fills_its_paths_and_an_address_claim_leaves_no_alarm_behind() {
    use engine_api::Condition::{Active, Ended};
    let mut p = gateways(&["n2k"], &[ACTISENSE]);
    let status = |len: usize| {
        let codes = [
            ("instance", 0),
            ("temperature", 35_500),
            ("discreteStatus1", 2),
        ];
        let mut line = n2k(127_489, 26, &codes);
        line.truncate(line.len() - 2 * (26 - len));
        line
    };
    // Cut before the status words.
    line(&mut p, 0, 500, status(18));
    p.tick(ms(500));
    assert_eq!(warnings(&p), []);
    line(&mut p, 0, 1000, status(26));
    p.tick(ms(1000));
    let key = Key::own("propulsion.engine0.temperature").expect("a path");
    assert!(
        p.cell()
            .load()
            .get(&key, Monotonic::from_millis(1000))
            .is_some()
    );
    let overheating = "engine.over-temperature".to_owned();
    assert_eq!(warnings(&p), [(overheating.clone(), Active)]);

    let claim = n2k(60_928, 8, &[("uniqueNumber", 7)]);
    line(&mut p, 0, 1100, claim);
    line(&mut p, 0, 1200, status(26));
    p.tick(ms(1200));
    assert_eq!(
        warnings(&p),
        [(overheating.clone(), Ended), (overheating, Active)]
    );
}

// Criterion 7: the traffic that sentences of NMEA 0183 carry.
#[test]
fn a_wrapped_status_raises_too() {
    let mut p = pipeline(&["a"]);
    let body = "PCDIN,01F205,00000000,22,01FFFFFFFFFF04FF";
    line(&mut p, 0, 10, sentence(body));
    p.tick(ms(10));
    assert_eq!(warnings(&p).len(), 1, "{:?}", p.statuses());
}

// SPEC-0109, criteria 1 to 3 and 11: a distress call, its expansion and its cancel.
#[test]
fn a_distress_call_from_sentences_is_an_emergency_with_the_finer_position() {
    use engine_api::{Condition, Expansion};
    let mut p = pipeline(&["vhf"]);
    let alert = |p: &Pipeline| {
        let list = p.alerts().load();
        let found = list.iter().find(|a| a.identity.kind == "dsc.distress");
        let call = found.and_then(|a| a.details.call.as_ref());
        found.map(|a| {
            (
                a.condition,
                call.expect("a call").expansion,
                a.details.position,
            )
        })
    };
    let call = "CDDSC,12,3380400790,12,06,00,1423108312,2019,,,S,E";
    line(&mut p, 0, 1000, sentence(call));
    p.tick(ms(1000));
    let (condition, expansion, coarse) = alert(&p).expect("raised");
    assert_eq!(
        (condition, expansion),
        (Condition::Active, Expansion::Waiting)
    );
    let extra = "CDDSE,1,1,A,3380400790,00,45894494";
    line(&mut p, 0, 2000, sentence(extra));
    p.tick(ms(2000));
    let (_, expansion, finer) = alert(&p).expect("still");
    assert_eq!(expansion, Expansion::Added);
    assert!(finer != coarse);
    let cancel = "CDDSC,12,3380400790,12,06,00,1423108312,2021,3380400790,,S,";
    line(&mut p, 0, 3000, sentence(cancel));
    p.tick(ms(3000));
    assert_eq!(alert(&p).expect("stays").0, Condition::Ended);
}

#[test]
fn an_expansion_that_does_not_come_is_said_missing() {
    use engine_api::Expansion;
    let mut p = pipeline(&["vhf"]);
    let call = "CDDSC,12,3380400790,12,06,00,1423108312,2019,,,S,E";
    line(&mut p, 0, 1000, sentence(call));
    p.tick(ms(4100));
    let list = p.alerts().load();
    let found = list.iter().find_map(|a| a.details.call.as_ref());
    assert_eq!(found.expect("a call").expansion, Expansion::Missing);
}

// SPEC-0111, criteria 1, 6 and 10: both protocols from a log.
#[test]
fn alarms_of_other_devices_from_sentences_and_messages() {
    use engine_api::Condition::{Active, Ended, Unknown};
    let mut p = gateways(&["bus", "plain"], &[ACTISENSE, None]);
    let state = |code| {
        n2k(
            126_983,
            28,
            &[("alertType", 2), ("alertId", 9), ("alertState", code)],
        )
    };
    let devices = |p: &Pipeline| {
        p.alerts()
            .load()
            .iter()
            .filter(|a| a.identity.kind == "device.alert")
            .map(|a| (a.condition, a.details.text.clone()))
            .collect::<Vec<_>>()
    };
    line(&mut p, 0, 100, state(2));
    line(&mut p, 1, 100, sentence("IIALR,123519,051,A,V,Bilge pump"));
    p.tick(ms(100));
    let text = Some("Bilge pump".to_owned());
    assert_eq!(devices(&p), [(Active, None), (Active, text.clone())]);
    line(&mut p, 1, 200, sentence("IIALR,123520,051,V,V,Bilge pump"));
    p.tick(ms(200));
    assert_eq!(devices(&p)[1], (Ended, text));
    p.tick(ms(60_100));
    assert_eq!(devices(&p)[0].0, Unknown);
}

// SPEC-0111, criterion 8: a device with too many is named once, until it is taken.
#[test]
fn a_device_with_too_many_alarms_is_named_once() {
    let mut p = pipeline(&["plain"]);
    for number in 100..140 {
        let body = format!("IIALR,123519,{number},A,V,Bilge");
        line(&mut p, 0, 100, sentence(&body));
    }
    assert_eq!(p.statuses()[0].used, 40);
    assert_eq!(p.take_device_problems().len(), 1);
    assert!(p.take_device_problems().is_empty());
}

// SPEC-0109: a person ends a distress through the engine.
#[test]
fn a_distress_call_is_ended_by_hand() {
    use engine_api::Condition;
    let mut p = pipeline(&["vhf"]);
    let call = "CDDSC,12,3380400790,12,06,00,1423108312,2019,,,S,";
    line(&mut p, 0, 1000, sentence(call));
    p.tick(ms(1000));
    let id = p.alerts().load()[0].id;
    assert_eq!(p.end_alert(id, "crew", ms(2000)), Ok(()));
    assert_eq!(p.alerts().load()[0].condition, Condition::Ended);
}

// SPEC-0169, criteria 5 and 7: a late connection comes after a live one, whatever the numbers and
// the messages say, and a new priority is followed at once.
#[test]
fn a_late_connection_comes_after_a_live_one() {
    let live = documents::tier(100, Duration::ZERO, false);
    let late = documents::tier(1, Duration::from_secs(5), false);
    assert!(live < late);
    let mut p = pipeline(&["a", "b"]);
    p.prefer(&[(1, live), (0, late)]);
    // The late one has the better sentence.
    let gga = "GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,5.0,M,46.9,M,,";
    let gga = format!("${gga}*{:02X}", checksum(gga)).into_bytes();
    line(&mut p, 0, 0, gga.clone());
    line(&mut p, 1, 0, gll());
    p.tick(ms(100));
    assert_eq!(selected(&p).as_deref(), Some("nmea0183:b:GPGLL"));
    p.prefer(&[(0, documents::tier(1, Duration::ZERO, false)), (1, live)]);
    p.tick(ms(200));
    assert_eq!(selected(&p).as_deref(), Some("nmea0183:a:GPGGA"));
}
