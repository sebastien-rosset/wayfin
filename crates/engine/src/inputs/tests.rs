//! Tests for SPEC-0051, criteria 2, 5, 8 and 9: the pipeline, on a manual clock.

use std::time::Duration;

use ingest::nmea0183::checksum;
use navcore::store::{Freshness, Key, Monotonic};
use transport::{Event, Reason, State};

use super::*;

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
