//! Tests for SPEC-0160, through the pipeline on a manual clock.

use std::time::Duration;

use engine_api::Monotonic;
use ingest::n2k::stream::GatewayFormat;
use ingest::nmea0183::checksum;
use ingest::output::{Outgoing, RelayKind};
use transport::{ConnectionId, Event};

use super::RELAY_STOPPED;
use crate::inputs::Pipeline;

fn ms(millis: u64) -> Monotonic {
    Monotonic::from_millis(millis)
}

fn raw(p: &mut Pipeline, connection: ConnectionId, millis: u64, text: &str) {
    p.handle(&Event::Line {
        connection,
        at: Duration::from_millis(millis),
        sender: None,
        bytes: text.as_bytes().to_vec(),
    });
}

fn line(p: &mut Pipeline, connection: ConnectionId, millis: u64, body: &str) {
    raw(
        p,
        connection,
        millis,
        &format!("${body}*{:02X}", checksum(body)),
    );
}

fn pipeline() -> Pipeline {
    Pipeline::new(&["depth".to_owned(), "helm".to_owned(), "other".to_owned()])
}

fn relaying(kinds: &[RelayKind]) -> Pipeline {
    let mut p = pipeline();
    p.set_relay(&[(1, kinds.to_vec())], false).unwrap();
    p
}

fn tick(p: &mut Pipeline, millis: u64) -> Vec<(ConnectionId, String)> {
    p.tick(ms(millis));
    p.take_output()
        .into_iter()
        .map(|ready| match ready.outgoing {
            Outgoing::Sentence(sentence) => (ready.connection, sentence.as_str().to_owned()),
            Outgoing::Message(message) => (ready.connection, message.pgn().to_string()),
            Outgoing::Frames(frames) => panic!("frames: {frames:?}"),
        })
        .collect()
}

fn cautioned(p: &Pipeline) -> bool {
    p.alerts().load().iter().any(|alert| {
        alert.identity.kind == RELAY_STOPPED && alert.condition == engine_api::Condition::Active
    })
}

/// A depth of `metres` from connection `from` at `millis`.
fn depth(p: &mut Pipeline, from: ConnectionId, millis: u64, metres: &str) {
    line(p, from, millis, &format!("SDDPT,{metres},0.5"));
}

fn depths(said: &[(ConnectionId, String)]) -> Vec<&str> {
    said.iter()
        .filter(|(_, text)| text.starts_with("$ECDPT"))
        .map(|(_, text)| text.as_str())
        .collect()
}

#[test]
fn nothing_is_passed_on_unless_asked() {
    let mut p = pipeline();
    depth(&mut p, 0, 100, "4.2");
    assert!(tick(&mut p, 100).is_empty());
}

#[test]
fn a_new_value_is_written_once() {
    let mut p = relaying(&[RelayKind::Depth]);
    depth(&mut p, 0, 100, "4.2");
    let said = tick(&mut p, 150);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, 1);
    assert!(said[0].1.starts_with("$ECDPT,4.20,0.50*"), "{said:?}");
    // No new report, nothing again.
    assert!(tick(&mut p, 400).is_empty());
    assert!(tick(&mut p, 1400).is_empty());
}

#[test]
fn a_value_that_is_not_measured_or_not_selected_is_not_written() {
    let mut p = relaying(&[RelayKind::Heading, RelayKind::Depth]);
    // A magnetic heading with a deviation added is computed.
    line(&mut p, 0, 100, "HCHDG,101.1,2.0,E,,");
    assert!(tick(&mut p, 150).is_empty());
    // Connection 0 is preferred, so the depth of connection 2 is not selected.
    depth(&mut p, 0, 200, "4.0");
    tick(&mut p, 250);
    depth(&mut p, 2, 300, "9.0");
    assert!(tick(&mut p, 350).is_empty());
}

#[test]
fn a_value_is_never_written_where_it_came_from() {
    let mut p = relaying(&[RelayKind::Depth]);
    depth(&mut p, 1, 100, "4.2");
    assert!(tick(&mut p, 150).is_empty());
}

#[test]
fn what_comes_back_is_left_out() {
    let mut p = relaying(&[RelayKind::Depth]);
    depth(&mut p, 0, 100, "4.2");
    let said = tick(&mut p, 150);
    // The helm repeats it, and the first instrument dies.
    raw(&mut p, 1, 200, &said[0].1);
    tick(&mut p, 250);
    let data = p.cell().load();
    let key = engine_api::Key::own("environment.depth.belowTransducer").unwrap();
    let sources = data.sources(&key, ms(250));
    assert_eq!(sources.len(), 1, "{sources:?}");
}

#[test]
fn what_a_connection_says_is_taken_again_after_the_echo_time() {
    let mut p = relaying(&[RelayKind::Depth]);
    depth(&mut p, 0, 100, "4.2");
    tick(&mut p, 150);
    depth(&mut p, 1, 4000, "5.0");
    tick(&mut p, 4050);
    let data = p.cell().load();
    let key = engine_api::Key::own("environment.depth.belowTransducer").unwrap();
    assert_eq!(data.sources(&key, ms(4050)).len(), 2);
}

#[test]
fn a_void_or_suspect_report_is_not_written() {
    let mut p = relaying(&[RelayKind::Position]);
    line(&mut p, 0, 100, "GPGLL,4807.038,N,01131.000,E,123519,V");
    assert!(depths(&tick(&mut p, 150)).is_empty());
    line(&mut p, 0, 200, "GPGLL,4807.038,N,01131.000,E,123520,A");
    let said = tick(&mut p, 250);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].1.starts_with("$ECGLL,4807.0380,N,01131.0000,E,"));
}

#[test]
fn a_pair_goes_only_together() {
    let mut p = relaying(&[RelayKind::CogSog, RelayKind::Wind]);
    line(&mut p, 0, 100, "GPVTG,54.7,T,,M,5.5,N,10.2,K,A");
    line(&mut p, 0, 100, "WIMWV,45.0,R,,N,A");
    let said = tick(&mut p, 150);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].1.starts_with("$ECVTG,54.7,T,,M,5.5,N,"));
}

#[test]
fn a_kind_that_goes_quiet_raises_the_caution_and_it_ends() {
    let mut p = relaying(&[RelayKind::Depth]);
    for t in (0..=2000).step_by(500) {
        depth(&mut p, 0, t, "4.2");
        tick(&mut p, t);
    }
    assert!(!cautioned(&p));
    tick(&mut p, 7500);
    assert!(cautioned(&p));
    for t in (8000..=20_000).step_by(500) {
        depth(&mut p, 0, t, "4.2");
        tick(&mut p, t);
    }
    assert!(!cautioned(&p));
}

#[test]
fn a_replayed_log_stops_the_relay() {
    let mut p = relaying(&[RelayKind::Depth]);
    p.set_replaying(true);
    depth(&mut p, 0, 100, "4.2");
    assert!(tick(&mut p, 150).is_empty());
    assert!(cautioned(&p));
}

#[test]
fn a_connection_that_is_removed_takes_nothing_with_it() {
    let mut p = relaying(&[RelayKind::Depth]);
    p.remove(1);
    depth(&mut p, 0, 100, "4.2");
    assert!(tick(&mut p, 150).is_empty());
    assert!(cautioned(&p));
}

#[test]
fn a_gateway_is_given_messages_of_sentences_and_nothing_of_messages() {
    let names = [
        "old".to_owned(),
        "n2k".to_owned(),
        "bus".to_owned(),
        "ascii".to_owned(),
    ];
    let formats = [
        None,
        Some(GatewayFormat::ActisenseBinary),
        Some(GatewayFormat::YachtDevicesRaw),
        Some(GatewayFormat::ActisenseAscii),
    ];
    let mut p = Pipeline::with_formats(&names, &formats);
    p.set_relay(&[(1, vec![RelayKind::Depth])], false).unwrap();
    depth(&mut p, 0, 100, "4.2");
    assert_eq!(tick(&mut p, 150), [(1, "128267".to_owned())]);
    // PGN 128267 from the other gateway: never to NMEA 2000.
    raw(
        &mut p,
        2,
        5000,
        "17:33:21.141 R 0DF50B23 00 A4 01 00 00 00 00 FF",
    );
    assert!(tick(&mut p, 5050).is_empty());
    assert!(
        p.set_relay(&[(3, vec![RelayKind::Depth])], false).is_err(),
        "a gateway that takes no messages"
    );
}

// Criterion 2: a report that a tick has not published yet is passed on by the next one.
#[test]
fn a_report_between_two_publishes_is_not_lost() {
    let mut p = relaying(&[RelayKind::Depth]);
    line(&mut p, 0, 100, "HCHDM,100.0,M");
    tick(&mut p, 100);
    depth(&mut p, 0, 120, "4.2");
    let mut said = tick(&mut p, 120);
    said.extend(tick(&mut p, 160));
    assert_eq!(depths(&said).len(), 1, "{said:?}");
}

// Criterion 2: the two headings are reports of their own.
#[test]
fn both_headings_of_one_instant_are_written() {
    let mut p = relaying(&[RelayKind::Heading]);
    line(&mut p, 0, 100, "HEHDT,101.0,T");
    line(&mut p, 0, 100, "HCHDM,100.0,M");
    let said = tick(&mut p, 150);
    assert_eq!(said.len(), 2, "{said:?}");
}

// ADR-0013 rule 3: the mode of a position that comes back is not a fix quality of its own.
#[test]
fn an_echoed_position_brings_no_fix_quality() {
    let mut p = relaying(&[RelayKind::Position]);
    line(
        &mut p,
        0,
        100,
        "GPGGA,120000,4807.038,N,01131.000,E,1,08,0.9,5.0,M,46.9,M,,",
    );
    let said = tick(&mut p, 150);
    let gll = said.iter().find(|(_, text)| text.starts_with("$ECGLL"));
    raw(&mut p, 1, 200, &gll.expect("a position").1.clone());
    tick(&mut p, 250);
    let key = engine_api::Key::own("navigation.gnss.methodQuality").unwrap();
    let sources = p.cell().load().sources(&key, ms(250));
    assert_eq!(sources.len(), 1, "{sources:?}");
}

fn texts(said: &[(ConnectionId, String)]) -> Vec<&str> {
    said.iter().map(|(_, text)| text.as_str()).collect()
}

// Criterion 3: each kind is written with its own values.
#[test]
fn each_kind_is_written_with_its_values() {
    for (kind, heard, written) in [
        (
            RelayKind::Speed,
            "VWVHW,,T,,M,6.5,N,,K",
            "$ECVHW,,T,,M,6.5,N,",
        ),
        (RelayKind::Wind, "WIMWV,045.0,R,12.0,N,A", "$ECMWV,45.0,R,"),
        (
            RelayKind::WaterTemperature,
            "YXMTW,18.5,C",
            "$ECMTW,18.5,C*",
        ),
        (RelayKind::Rudder, "IIRSA,-5.0,A,,", "$ECRSA,-5.0,A,"),
        // A negative offset is the distance to the keel.
        (RelayKind::Depth, "SDDPT,4.2,-0.7", "$ECDPT,4.20,-0.70*"),
    ] {
        let mut p = relaying(&[kind]);
        line(&mut p, 0, 100, heard);
        let said = tick(&mut p, 150);
        assert_eq!(said.len(), 1, "{kind:?}: {said:?}");
        assert!(texts(&said)[0].starts_with(written), "{kind:?}: {said:?}");
    }
}

// Criterion 4: what comes from NMEA 2000 is written to NMEA 0183, and never to NMEA 2000.
#[test]
fn what_nmea_2000_says_goes_to_nmea_0183_only() {
    let names = ["bus".to_owned(), "helm".to_owned(), "n2k".to_owned()];
    let formats = [
        Some(GatewayFormat::YachtDevicesRaw),
        None,
        Some(GatewayFormat::ActisenseBinary),
    ];
    let mut p = Pipeline::with_formats(&names, &formats);
    let depth_only = vec![RelayKind::Depth];
    p.set_relay(&[(1, depth_only.clone()), (2, depth_only)], false)
        .unwrap();
    raw(
        &mut p,
        0,
        100,
        "17:33:21.141 R 0DF50B23 00 A4 01 00 00 00 00 FF",
    );
    let said = tick(&mut p, 150);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, 1);
    assert!(said[0].1.starts_with("$ECDPT,"), "{said:?}");
}

// Criterion 8: a write that fails raises the caution, which holds for a while.
#[test]
fn an_unsent_value_is_said_for_a_while() {
    let mut p = relaying(&[RelayKind::Depth]);
    assert_eq!(
        p.relayed_to(),
        std::collections::BTreeSet::from([1 as ConnectionId])
    );
    depth(&mut p, 0, 100, "4.2");
    tick(&mut p, 150);
    assert!(!cautioned(&p));
    p.relay_unsent(1, ms(200));
    tick(&mut p, 250);
    assert!(cautioned(&p));
    // Depths that keep coming, so that nothing else is wrong.
    for second in 1..=11 {
        let at = second * 1000;
        depth(&mut p, 0, at, &format!("4.{second}"));
        assert_eq!(depths(&tick(&mut p, at)).len(), 1);
    }
    tick(&mut p, 11_199);
    assert!(cautioned(&p));
    tick(&mut p, 11_200);
    assert!(!cautioned(&p));

    // With nowhere to write, there is nothing to say.
    let mut p = pipeline();
    p.relay_unsent(1, ms(100));
    tick(&mut p, 150);
    assert!(!cautioned(&p));
}

/// A position report of another station (SPEC-0164).
const AIS_REPORT: &str = "!AIVDM,1,1,,A,13u?etPv2;0n:dDPwUM1U1Cb069D,0*24";

fn kept(said: &[(ConnectionId, String)], start: &str) -> usize {
    said.iter().filter(|(_, s)| s.starts_with(start)).count()
}

// SPEC-0164 criteria 1 to 4: an AIS report is passed on once, only when asked.
#[test]
fn an_ais_report_is_passed_on_once() {
    let mut p = pipeline();
    raw(&mut p, 0, 1000, AIS_REPORT);
    assert_eq!(kept(&tick(&mut p, 1000), "!AIVDM"), 0);

    let mut p = relaying(&[RelayKind::Ais]);
    raw(&mut p, 0, 1000, AIS_REPORT);
    assert_eq!(kept(&tick(&mut p, 1000), "!AIVDM"), 1);
    assert_eq!(kept(&tick(&mut p, 2000), "!AIVDM"), 0);
    // A second receiver hears the same report.
    raw(&mut p, 2, 2100, AIS_REPORT);
    assert_eq!(kept(&tick(&mut p, 2100), "!AIVDM"), 0);
}

// SPEC-0164 criterion 4: it is not passed back, and what comes back is not taken.
#[test]
fn an_ais_report_is_not_passed_back() {
    let mut p = relaying(&[RelayKind::Ais]);
    raw(&mut p, 1, 1000, AIS_REPORT);
    assert_eq!(kept(&tick(&mut p, 1000), "!AIVDM"), 0);
}

// SPEC-0164 criterion 5: the own vessel is not relayed.
#[test]
fn a_report_of_the_own_vessel_is_not_passed_on() {
    let mut p = relaying(&[RelayKind::Ais]);
    p.set_own_mmsi(Some(265_547_250));
    raw(&mut p, 0, 1000, AIS_REPORT);
    assert_eq!(kept(&tick(&mut p, 1000), "!AIVDM"), 0);
}

// SPEC-0164 criteria 6 and 7: a call goes once, and never to a radio.
#[test]
fn a_call_is_passed_on_and_never_to_a_radio() {
    let distress = "CVDSC,12,3660000070,12,05,00,1440412268,1627,,,S,";
    let mut p = relaying(&[RelayKind::Dsc]);
    line(&mut p, 0, 1000, distress);
    assert_eq!(kept(&tick(&mut p, 1000), "$ECDSC"), 1);
    // The connection that is written to has given a call itself: it is a radio.
    let mut p = relaying(&[RelayKind::Dsc]);
    line(&mut p, 1, 1000, distress);
    line(&mut p, 0, 9000, distress);
    assert_eq!(kept(&tick(&mut p, 9000), "$ECDSC"), 0);
}

// SPEC-0164 criteria 3 and 4: what a connection was sent is not taken back from it, for as long as
// an echo may take, and the same report counts again once it is no longer the same moment.
#[test]
fn a_relayed_report_that_comes_back_is_left_out_for_a_while() {
    let mut p = relaying(&[RelayKind::Ais]);
    raw(&mut p, 0, 1000, AIS_REPORT);
    assert_eq!(kept(&tick(&mut p, 1000), "!AIVDM"), 1);
    // It comes back from where it went: not passed on again, even after the report may repeat.
    raw(&mut p, 1, 7000, AIS_REPORT);
    assert_eq!(kept(&tick(&mut p, 7000), "!AIVDM"), 0);
    // Much later the other receiver hears it again.
    raw(&mut p, 0, 40_000, AIS_REPORT);
    assert_eq!(kept(&tick(&mut p, 40_000), "!AIVDM"), 1);
}

#[test]
fn the_same_report_counts_once_for_five_seconds() {
    let mut p = relaying(&[RelayKind::Ais]);
    for (millis, written) in [(1000, 1), (6000, 0), (7000, 1)] {
        raw(&mut p, 0, millis, AIS_REPORT);
        assert_eq!(kept(&tick(&mut p, millis), "!AIVDM"), written, "{millis}");
    }
}

// SPEC-0164 criterion 4: what another station's report says is not an echo of this one.
#[test]
fn only_what_was_sent_there_is_an_echo() {
    let distress = "CVDSC,12,3660000070,12,05,00,1440412268,1627,,,S,";
    let mut p = relaying(&[RelayKind::Ais, RelayKind::Dsc]);
    raw(&mut p, 0, 1000, AIS_REPORT);
    assert_eq!(kept(&tick(&mut p, 1000), "!AIVDM"), 1);
    // A call from the connection the report went to is heard.
    line(&mut p, 1, 2000, distress);
    assert_eq!(kept(&tick(&mut p, 2000), "$ECDSC"), 0);
    line(&mut p, 0, 9000, distress);
    assert_eq!(kept(&tick(&mut p, 9000), "$ECDSC"), 0, "1 is a radio");
}

// Messages in several sentences are numbered in turn, from 1 to 9 and round again.
#[test]
fn messages_in_parts_are_numbered_in_turn() {
    let mut p = relaying(&[RelayKind::Ais]);
    let mut ids = Vec::new();
    for turn in 0..11_u64 {
        let millis = 10_000 * (turn + 1);
        raw(&mut p, 0, millis, AIS_STATIC_1);
        raw(&mut p, 0, millis + 10, AIS_STATIC_2);
        let said = tick(&mut p, millis + 10);
        let first = said.iter().find(|(_, s)| s.starts_with("!AIVDM,2,1,"));
        let id = first.and_then(|(_, s)| s.split(',').nth(3));
        ids.push(id.expect("two sentences").to_owned());
    }
    assert_eq!(ids, ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "1"]);
}

// SPEC-0164: a connection that goes takes its waiting reports, and what it was sent, with it.
#[test]
fn a_removed_connection_is_forgotten() {
    let mut p = relaying(&[RelayKind::Ais]);
    raw(&mut p, 0, 1000, AIS_REPORT);
    p.remove(0);
    assert_eq!(kept(&tick(&mut p, 1000), "!AIVDM"), 0);
}

const AIS_STATIC_1: &str =
    "!AIVDM,2,1,3,B,55P5TL01VIaAL@7WKO@mBplU@<PDhh000000001S;AJ::4A80?4i@E53,0*3E";
const AIS_STATIC_2: &str = "!AIVDM,2,2,3,B,1@0000000000000,2*55";

/// A class A position report of this MMSI, at 0 N 0 E.
fn report_of(mmsi: u32) -> String {
    let mut bits = [false; 168];
    let mut put = |from: usize, width: usize, value: u32| {
        for i in 0..width {
            bits[from + i] = value >> (width - 1 - i) & 1 == 1;
        }
    };
    put(0, 6, 1);
    put(8, 30, mmsi);
    let payload: String = bits
        .chunks(6)
        .map(|chunk| {
            let value = chunk.iter().fold(0u8, |v, bit| v * 2 + u8::from(*bit));
            char::from(value + if value < 40 { 48 } else { 56 })
        })
        .collect();
    let body = format!("AIVDM,1,1,,A,{payload},0");
    format!("!{body}*{:02X}", checksum(&body))
}

/// AIS passed to connections 1 and 2.
fn relaying_to_two() -> Pipeline {
    let mut p = pipeline();
    let ais = vec![RelayKind::Ais];
    p.set_relay(&[(1, ais.clone()), (2, ais)], false).unwrap();
    p
}

// SPEC-0164 criterion 4: what a station is said to do by the connection it was sent to is an echo
// for 3 s, and goes nowhere else either.
#[test]
fn an_echo_is_not_passed_to_another_connection() {
    // The station of `AIS_REPORT`, saying something else.
    let other = report_of(265_547_250);
    for (after, passed) in [(3000, 0), (3100, 1)] {
        let mut p = relaying_to_two();
        raw(&mut p, 0, 1000, AIS_REPORT);
        assert_eq!(kept(&tick(&mut p, 1000), "!AIVDM"), 2);
        raw(&mut p, 1, 1000 + after, &other);
        assert_eq!(
            kept(&tick(&mut p, 1000 + after), "!AIVDM"),
            passed,
            "{after}"
        );
    }
    // Another station's report from there is no echo.
    let mut p = relaying_to_two();
    raw(&mut p, 0, 1000, AIS_REPORT);
    tick(&mut p, 1000);
    raw(&mut p, 1, 1100, &report_of(235_000_007));
    assert_eq!(kept(&tick(&mut p, 1100), "!AIVDM"), 1);
}

#[test]
fn removing_one_connection_keeps_what_the_others_were_sent() {
    let mut p = relaying_to_two();
    raw(&mut p, 0, 1000, AIS_REPORT);
    assert_eq!(kept(&tick(&mut p, 1000), "!AIVDM"), 2);
    p.remove(2);
    raw(&mut p, 0, 2000, AIS_REPORT);
    assert_eq!(kept(&tick(&mut p, 2000), "!AIVDM"), 0);
}

#[test]
fn what_was_sent_is_forgotten_when_nothing_is_passed_on_any_more() {
    let mut p = relaying(&[RelayKind::Ais]);
    raw(&mut p, 0, 1000, AIS_REPORT);
    assert_eq!(kept(&tick(&mut p, 1000), "!AIVDM"), 1);
    p.set_relay(&[], false).unwrap();
    p.set_relay(&[(1, vec![RelayKind::Ais])], false).unwrap();
    raw(&mut p, 0, 2000, AIS_REPORT);
    assert_eq!(kept(&tick(&mut p, 2000), "!AIVDM"), 1);
}

#[test]
fn a_flood_of_reports_waits_no_more_than_five_hundred() {
    let mut p = relaying(&[RelayKind::Ais]);
    for mmsi in 0..600 {
        raw(&mut p, 0, 1000, &report_of(235_000_000 + mmsi));
    }
    assert_eq!(kept(&tick(&mut p, 1000), "!AIVDM"), 500);
}

#[test]
fn a_report_from_an_nmea_0183_device_goes_to_a_gateway() {
    let names = ["old".to_owned(), "n2k".to_owned()];
    let formats = [None, Some(GatewayFormat::ActisenseBinary)];
    let mut p = Pipeline::with_formats(&names, &formats);
    p.set_relay(&[(1, vec![RelayKind::Ais])], false).unwrap();
    raw(&mut p, 0, 100, AIS_REPORT);
    assert_eq!(tick(&mut p, 150), [(1, "129038".to_owned())]);
}

// SPEC-0169, criterion 8: two gateways may be on one bus, so what another one says of a path just
// written to a gateway is the engine's own.
#[test]
fn what_another_gateway_says_of_a_relayed_path_is_left_out_for_a_while() {
    let names = ["old".to_owned(), "n2k".to_owned(), "bus".to_owned()];
    let formats = [
        None,
        Some(GatewayFormat::ActisenseBinary),
        Some(GatewayFormat::YachtDevicesRaw),
    ];
    let mut p = Pipeline::with_formats(&names, &formats);
    p.set_relay(&[(1, vec![RelayKind::Depth])], false).unwrap();
    let echo = "17:33:21.141 R 0DF50B23 00 A4 01 00 00 00 00 FF";
    let key = engine_api::Key::own("environment.depth.belowTransducer").unwrap();
    let heard = |p: &Pipeline, millis: u64| {
        let sources = p.cell().load().sources(&key, ms(millis));
        sources
            .iter()
            .map(|reading| reading.source.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    depth(&mut p, 0, 100, "4.2");
    assert_eq!(tick(&mut p, 150).len(), 1);
    raw(&mut p, 2, 200, echo);
    assert!(tick(&mut p, 250).is_empty());
    assert_eq!(heard(&p, 250), ["nmea0183:old:SDDPT"]);
    // After the echo time it is a sensor of that bus again.
    raw(&mut p, 2, 4000, echo);
    tick(&mut p, 4050);
    assert_eq!(
        heard(&p, 4050),
        ["nmea0183:old:SDDPT", "nmea2000:bus:35:128267"]
    );
}

// SPEC-0169, criterion 9: a sensor on the bus that is written to says something else, and is heard,
// however often the other instrument is relayed there.
#[test]
fn a_sensor_on_the_bus_that_is_relayed_to_is_heard_and_takes_over() {
    let names = ["old".to_owned(), "n2k".to_owned(), "bus".to_owned()];
    let formats = [
        None,
        Some(GatewayFormat::ActisenseBinary),
        Some(GatewayFormat::YachtDevicesRaw),
    ];
    // Another gateway on the same bus hears the sensor.
    let mut p = Pipeline::with_formats(&names, &formats);
    p.set_relay(&[(1, vec![RelayKind::Depth])], false).unwrap();
    // 4.5 m, while 4.2 m is relayed.
    let sensor = "17:33:21.141 R 0DF50B23 00 C2 01 00 00 00 00 FF";
    let mut written = 0;
    for millis in (1000..=20_000).step_by(1000) {
        depth(&mut p, 0, millis, "4.2");
        written += tick(&mut p, millis + 10).len();
        raw(&mut p, 2, millis + 100, sensor);
        written += tick(&mut p, millis + 150).len();
    }
    let key = engine_api::Key::own("environment.depth.belowTransducer").unwrap();
    let selected = p.cell().load().selected(&key).cloned().unwrap();
    assert_eq!(selected.as_str(), "nmea2000:bus:35:128267");
    assert!(written < 10, "the relaying stops: {written}");
}

// SPEC-0169, criterion 9: also on the connection that is written to.
#[test]
fn another_value_from_the_connection_that_is_written_to_is_taken() {
    let mut p = relaying(&[RelayKind::Depth]);
    depth(&mut p, 0, 100, "4.2");
    tick(&mut p, 150);
    depth(&mut p, 1, 200, "4.5");
    tick(&mut p, 250);
    let key = engine_api::Key::own("environment.depth.belowTransducer").unwrap();
    assert_eq!(p.cell().load().sources(&key, ms(250)).len(), 2);
}
