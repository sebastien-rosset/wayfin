//! Tests for SPEC-0190, criteria 1, 2 and 8 to 12, through the pipeline on a manual clock.

use std::time::Duration;

use engine_api::Monotonic;
use ingest::n2k::claim::Identity;
use ingest::n2k::stream::GatewayFormat;
use ingest::output::{Outgoing, RelayKind};
use transport::{Event, State};

use crate::inputs::Pipeline;
use crate::inputs::course_output::OUTPUT_STOPPED;
use crate::inputs::join::Joins;

fn ms(millis: u64) -> Monotonic {
    Monotonic::from_millis(millis)
}

/// A depth sounder on connection 0 and a Yacht Devices gateway on connection 1.
fn pipeline() -> Pipeline {
    let mut p = Pipeline::with_formats(
        &["depth".to_owned(), "bus".to_owned()],
        &[None, Some(GatewayFormat::YachtDevicesRaw)],
    );
    p.set_identity(Identity {
        unique: 1,
        address: 100,
    });
    p.handle(&Event::State {
        connection: 1,
        at: Duration::ZERO,
        state: State::Connected,
    });
    p
}

fn line(p: &mut Pipeline, connection: u16, millis: u64, text: &str) {
    p.handle(&Event::Line {
        connection,
        at: Duration::from_millis(millis),
        sender: None,
        bytes: text.as_bytes().to_vec(),
    });
}

fn relaying() -> Pipeline {
    let mut p = pipeline();
    p.set_relay(&[(1, vec![RelayKind::Depth])], false).unwrap();
    p
}

/// The lines written at this time.
fn tick(p: &mut Pipeline, millis: u64) -> Vec<String> {
    p.tick(ms(millis));
    p.take_output()
        .into_iter()
        .flat_map(|ready| {
            assert_eq!(ready.connection, 1);
            let Outgoing::Frames(frames) = ready.outgoing else {
                panic!("frames");
            };
            let text = String::from_utf8(frames.raw_lines()).unwrap();
            text.lines().map(str::to_owned).collect::<Vec<_>>()
        })
        .collect()
}

/// The gateway says it put these lines on the bus.
fn echo(p: &mut Pipeline, millis: u64, lines: &[String]) {
    for sent in lines {
        line(p, 1, millis, &format!("12:00:00.000 T {sent}"));
    }
}

/// The parameter group of a written line.
fn pgn(written: &str) -> u32 {
    let id = u32::from_str_radix(&written[..8], 16).unwrap();
    let group = id >> 8 & 0x3FFFF;
    if group >> 8 & 0xFF < 240 {
        group & 0x3FF00
    } else {
        group
    }
}

fn source(written: &str) -> u8 {
    u8::from_str_radix(&written[6..8], 16).unwrap()
}

fn depth(p: &mut Pipeline, millis: u64) {
    let body = "SDDPT,4.2,0.5";
    let sum = ingest::nmea0183::checksum(body);
    line(p, 0, millis, &format!("${body}*{sum:02X}"));
}

fn cautioned(p: &Pipeline) -> bool {
    p.alerts().load().iter().any(|alert| {
        alert.identity.kind == OUTPUT_STOPPED && alert.condition == engine_api::Condition::Active
    })
}

/// Joins, with the gateway sending every line back.
fn join(p: &mut Pipeline) {
    for millis in [0, 1000, 2000] {
        let written = tick(p, millis);
        echo(p, millis, &written);
    }
}

/// Criterion 1.
#[test]
fn nothing_is_written_with_nothing_switched_on() {
    let mut p = pipeline();
    for second in 0..10 {
        depth(&mut p, second * 1000);
        assert!(tick(&mut p, second * 1000).is_empty());
    }
}

/// Criteria 2 and 8.
#[test]
fn the_request_the_claim_and_then_the_values() {
    let mut p = relaying();
    let first = tick(&mut p, 0);
    assert_eq!(first.iter().map(|w| pgn(w)).collect::<Vec<_>>(), [59_904]);
    echo(&mut p, 0, &first);
    depth(&mut p, 500);
    assert!(tick(&mut p, 500).is_empty());
    let claim = tick(&mut p, 1000);
    assert_eq!(claim.iter().map(|w| pgn(w)).collect::<Vec<_>>(), [60_928]);
    echo(&mut p, 1000, &claim);
    assert!(tick(&mut p, 1900).is_empty());
    let asked = tick(&mut p, 2000);
    assert_eq!(asked.iter().map(|w| pgn(w)).collect::<Vec<_>>(), [59_904]);
    echo(&mut p, 2000, &asked);
    depth(&mut p, 2100);
    let values = tick(&mut p, 2100);
    assert_eq!(values.iter().map(|w| pgn(w)).collect::<Vec<_>>(), [128_267]);
    assert_eq!(source(&values[0]), 100);
}

/// Criterion 9.
#[test]
fn without_a_line_sent_back_it_stops_until_a_claim_comes_back() {
    let mut p = relaying();
    join(&mut p);
    depth(&mut p, 2100);
    assert!(!tick(&mut p, 2100).is_empty());
    tick(&mut p, 4200);
    assert!(cautioned(&p));
    depth(&mut p, 4300);
    let held = tick(&mut p, 4300);
    assert!(held.iter().all(|w| pgn(w) == 60_928), "{held:?}");
    let again = tick(&mut p, 9300);
    assert_eq!(again.iter().map(|w| pgn(w)).collect::<Vec<_>>(), [60_928]);
    echo(&mut p, 9300, &again);
    depth(&mut p, 9400);
    let values = tick(&mut p, 9400);
    assert_eq!(pgn(&values[0]), 128_267);
    echo(&mut p, 9500, &values);
    tick(&mut p, 21_000);
    assert!(!cautioned(&p));
}

/// Criterion 9.
#[test]
fn another_source_address_stops_it() {
    let mut p = relaying();
    join(&mut p);
    depth(&mut p, 2100);
    let values = tick(&mut p, 2100);
    let changed = format!("{}37{}", &values[0][..6], &values[0][8..]);
    echo(&mut p, 2200, &[changed]);
    depth(&mut p, 2400);
    assert!(tick(&mut p, 2400).iter().all(|w| pgn(w) != 128_267));
    assert!(cautioned(&p));
}

/// Criterion 10.
#[test]
fn its_own_frames_are_no_input() {
    let mut p = pipeline();
    let mut other = Pipeline::with_formats(
        &["other".to_owned()],
        &[Some(GatewayFormat::YachtDevicesRaw)],
    );
    p.set_relay(&[(1, vec![RelayKind::Depth])], false).unwrap();
    join(&mut p);
    depth(&mut p, 2100);
    let values = tick(&mut p, 2100);
    let heard = |p: &mut Pipeline| {
        line(p, 0, 2200, &format!("12:00:00.000 R {}", values[0]));
        p.tick(ms(2200));
        p.cell().load()
    };
    // Another engine takes the value; the one that wrote it does not.
    let theirs = {
        line(
            &mut other,
            0,
            2200,
            &format!("12:00:00.000 R {}", values[0]),
        );
        other.tick(ms(2200));
        other.cell().load()
    };
    assert!(!theirs.is_empty());
    let mut own = Pipeline::with_formats(
        &["a".to_owned(), "bus".to_owned()],
        &[
            Some(GatewayFormat::YachtDevicesRaw),
            Some(GatewayFormat::YachtDevicesRaw),
        ],
    );
    own.set_identity(Identity {
        unique: 1,
        address: 100,
    });
    own.handle(&Event::State {
        connection: 1,
        at: Duration::ZERO,
        state: State::Connected,
    });
    own.set_relay(&[(1, vec![RelayKind::Depth])], false)
        .unwrap();
    join(&mut own);
    assert!(heard(&mut own).is_empty());
}

/// Criterion 11.
#[test]
fn a_connection_opened_again_is_joined_again() {
    let mut p = relaying();
    join(&mut p);
    for state in [
        State::Disconnected(transport::Reason::Closed),
        State::Connected,
    ] {
        p.handle(&Event::State {
            connection: 1,
            at: Duration::from_millis(3000),
            state,
        });
    }
    depth(&mut p, 3000);
    let again = tick(&mut p, 3000);
    assert_eq!(again.iter().map(|w| pgn(w)).collect::<Vec<_>>(), [59_904]);
}

/// Criterion 12.
#[test]
fn switched_off_or_replayed_nothing_of_the_boat_is_written() {
    let mut p = relaying();
    join(&mut p);
    p.set_replaying(true);
    depth(&mut p, 2100);
    assert!(tick(&mut p, 2100).is_empty());
    p.set_replaying(false);
    p.set_relay(&[], false).unwrap();
    depth(&mut p, 3000);
    assert!(tick(&mut p, 3000).is_empty());
}

fn state(p: &mut Pipeline, millis: u64, state: State) {
    p.handle(&Event::State {
        connection: 1,
        at: Duration::from_millis(millis),
        state,
    });
}

/// Criterion 9: a gateway that is down is no quieter than one that takes nothing.
#[test]
fn a_gateway_that_stays_down_is_said() {
    let mut p = relaying();
    join(&mut p);
    state(&mut p, 2500, State::Disconnected(transport::Reason::Closed));
    tick(&mut p, 3000);
    assert!(!cautioned(&p));
    // It keeps being tried, and keeps failing.
    state(&mut p, 6000, State::Disconnected(transport::Reason::Closed));
    tick(&mut p, 9000);
    assert!(cautioned(&p));
    tick(&mut p, 40_000);
    assert!(cautioned(&p));
    state(&mut p, 41_000, State::Connected);
    for millis in [41_000, 42_000, 43_000] {
        let written = tick(&mut p, millis);
        echo(&mut p, millis, &written);
    }
    tick(&mut p, 52_000);
    assert!(!cautioned(&p));
}

/// Criterion 9: only the very frame that was written proves that it reached the bus.
#[test]
fn a_frame_of_other_data_proves_nothing() {
    let mut p = relaying();
    join(&mut p);
    depth(&mut p, 2100);
    let mut values = tick(&mut p, 2100);
    let last = values[0].pop().unwrap();
    values[0].push(if last == '0' { '1' } else { '0' });
    echo(&mut p, 2200, &values);
    tick(&mut p, 4200);
    assert!(cautioned(&p));
}

/// Criterion 9: the caution ends once all has been well for 11 s.
#[test]
fn the_caution_ends_after_eleven_seconds_of_being_well() {
    let mut p = relaying();
    join(&mut p);
    depth(&mut p, 2100);
    tick(&mut p, 2100);
    tick(&mut p, 4200);
    let again = tick(&mut p, 9300);
    echo(&mut p, 9300, &again);
    tick(&mut p, 20_299);
    assert!(cautioned(&p));
    tick(&mut p, 20_300);
    assert!(!cautioned(&p));
}

/// Criteria 10 and 11: the engine has no NAME until it joins, and what waited for a connection that
/// is lost is not written when another is.
#[test]
fn only_the_lost_connections_frames_are_dropped() {
    let mut joins = Joins::default();
    assert_eq!(joins.own().name, None);
    joins.choose(&[1, 2].into());
    assert!(joins.own().name.is_some());
    let mut alerts = navcore::alerts::Alerts::default();
    joins.step(false, |_| true, &mut alerts, ms(0));
    joins.lost(1);
    let to: Vec<u16> = joins.take().iter().map(|r| r.connection).collect();
    assert_eq!(to, [2]);
}
