//! Tests for SPEC-0115: each sender of a UDP connection is read on its own.

use std::net::IpAddr;
use std::time::Duration;

use engine_api::{Key, Monotonic};
use navcore::store::Store;
use proptest::prelude::*;

use super::*;
use crate::mapping::statement::as_entry;
use crate::mapping::{source_prefixes, store_config};
use crate::n2k::stream::GatewayFormat;
use crate::nmea0183::checksum;
use crate::receive::{Gateway, Received, Sentences};

const POSITION: &str = "navigation.position";
const SATELLITES: &str = "navigation.gnss.satellites";

fn ip(last: u8) -> Option<IpAddr> {
    Some(IpAddr::from([10, 0, 0, last]))
}

fn secs(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

fn sentence(body: &str) -> Vec<u8> {
    format!("${body}*{:02X}", checksum(body)).into_bytes()
}

fn rmc() -> Vec<u8> {
    sentence("GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W")
}

fn gga(quality: u8, satellites: u8) -> Vec<u8> {
    sentence(&format!(
        "GPGGA,123519,4807.038,N,01131.000,E,{quality},{satellites:02},0.9,545.4,M,46.9,M,,"
    ))
}

fn origin() -> Origin {
    Origin::new("wifi")
}

fn read(
    senders: &mut Senders<Sentences>,
    at: Duration,
    from: Option<IpAddr>,
    line: &[u8],
) -> Received {
    let turn = senders
        .turn(at, from, Sentences::new)
        .expect("there is room");
    turn.reader.receive(at, line).expect("the line is read")
}

fn sources(received: Received) -> Vec<String> {
    let Received::Values(entries) = received else {
        panic!("values, not {received:?}");
    };
    entries
        .iter()
        .map(|e| e.source.as_str().to_owned())
        .collect()
}

/// The source of the RMC that `from` sends at `at`.
fn name_of(senders: &mut Senders<Sentences>, at: Duration, from: Option<IpAddr>) -> String {
    sources(read(senders, at, from, &rmc())).remove(0)
}

fn apply(store: &mut Store, at: Duration, received: Received) {
    let Received::Values(entries) = received else {
        return;
    };
    let at = Monotonic::from_nanos(u64::try_from(at.as_nanos()).unwrap());
    for statement in entries {
        store.apply_statement(at, statement);
    }
}

fn selected(store: &Store, path: &str) -> Option<String> {
    let key = Key::own(path).unwrap();
    let snapshot = store.cell().load();
    snapshot.selected(&key).map(|s| s.as_str().to_owned())
}

#[test]
fn one_sender_has_the_names_of_today() {
    let mut senders = Senders::new(origin());
    assert_eq!(name_of(&mut senders, secs(1), ip(5)), "nmea0183:wifi:GPRMC");
    assert_eq!(name_of(&mut senders, secs(2), ip(5)), "nmea0183:wifi:GPRMC");
}

#[test]
fn lines_without_a_sender_have_the_names_of_today() {
    let mut senders = Senders::new(origin());
    assert_eq!(name_of(&mut senders, secs(1), None), "nmea0183:wifi:GPRMC");
}

#[test]
fn a_further_sender_is_named_by_its_address() {
    let mut senders = Senders::new(origin());
    name_of(&mut senders, secs(1), ip(5));
    assert_eq!(
        name_of(&mut senders, secs(2), ip(7)),
        "nmea0183:wifi:10-0-0-7/GPRMC"
    );
    let v6 = Some("fe80::1".parse().unwrap());
    assert_eq!(
        name_of(&mut senders, secs(3), v6),
        "nmea0183:wifi:fe80--1/GPRMC"
    );
}

#[test]
fn an_ipv4_address_in_ipv6_form_is_the_same_sender() {
    let mut senders = Senders::new(origin());
    name_of(&mut senders, secs(1), ip(5));
    let mapped = Some("::ffff:10.0.0.5".parse().unwrap());
    assert_eq!(
        name_of(&mut senders, secs(2), mapped),
        "nmea0183:wifi:GPRMC"
    );
}

#[test]
fn every_source_of_a_sender_starts_like_its_connection() {
    let mut senders = Senders::new(origin());
    name_of(&mut senders, secs(1), ip(5));
    let name = name_of(&mut senders, secs(2), ip(7));
    let prefixes = source_prefixes(&origin());
    assert!(prefixes.iter().any(|p| name.starts_with(p.as_str())));
}

#[test]
fn two_senders_are_two_sources_that_fail_over() {
    let mut store = Store::new(store_config(&[origin()]));
    let mut senders = Senders::new(origin());
    for second in 0..3 {
        for from in [ip(5), ip(7)] {
            let got = read(&mut senders, secs(second), from, &rmc());
            apply(&mut store, secs(second), got);
        }
    }
    store.tick(Monotonic::from_millis(2_500));
    assert_eq!(
        selected(&store, POSITION).as_deref(),
        Some("nmea0183:wifi:GPRMC")
    );
    // The first goes silent for longer than the 5 s of the position.
    for second in 3..10 {
        let got = read(&mut senders, secs(second), ip(7), &rmc());
        apply(&mut store, secs(second), got);
        store.tick(Monotonic::from_millis(second * 1000 + 500));
    }
    assert_eq!(
        selected(&store, POSITION).as_deref(),
        Some("nmea0183:wifi:10-0-0-7/GPRMC")
    );
}

#[test]
fn the_figures_of_a_fix_come_from_the_sender_of_the_position() {
    let mut store = Store::new(store_config(&[origin()]));
    let mut senders = Senders::new(origin());
    // The first sender gives a position and no count of satellites, the second both.
    let got = read(&mut senders, secs(1), ip(5), &rmc());
    apply(&mut store, secs(1), got);
    let got = read(&mut senders, secs(1), ip(7), &gga(1, 9));
    apply(&mut store, secs(1), got);
    store.tick(Monotonic::from_millis(1_500));
    // The GGA wins the position by rank, and its own satellites go with it, also when the other
    // sender counts satellites later.
    let got = read(&mut senders, secs(1), ip(5), &gga(1, 4));
    apply(&mut store, secs(1), got);
    store.tick(Monotonic::from_millis(1_600));
    for path in [POSITION, SATELLITES] {
        assert_eq!(
            selected(&store, path).as_deref(),
            Some("nmea0183:wifi:10-0-0-7/GPGGA")
        );
    }
}

#[test]
fn a_sender_without_figures_does_not_borrow_anothers() {
    let mut store = Store::new(store_config(&[origin()]));
    let mut senders = Senders::new(origin());
    let got = read(&mut senders, secs(1), ip(5), &rmc());
    apply(&mut store, secs(1), got);
    // A second sender with satellites and no position: a GGA without one.
    let line = sentence("GPGGA,123519,,,,,1,09,0.9,,M,,M,,");
    let got = read(&mut senders, secs(1), ip(7), &line);
    apply(&mut store, secs(1), got);
    store.tick(Monotonic::from_millis(1_500));
    assert_eq!(
        selected(&store, POSITION).as_deref(),
        Some("nmea0183:wifi:GPRMC")
    );
    assert_eq!(selected(&store, SATELLITES), None);
}

#[test]
fn the_parts_of_two_messages_do_not_mix() {
    let parts = [
        "!AIVDM,2,1,3,B,55P5TL01VIaAL@7WKO@mBplU@<PDhh000000001S;AJ::4A80?4i@E53,0*3E",
        "!AIVDM,2,2,3,B,1@0000000000000,2*55",
    ];
    let mut senders = Senders::new(origin());
    let mut got = Vec::new();
    for part in parts {
        for from in [ip(5), ip(7)] {
            got.push(read(&mut senders, secs(1), from, part.as_bytes()));
        }
    }
    assert!(matches!(got[0], Received::Waiting));
    assert!(matches!(got[1], Received::Waiting));
    assert!(matches!(got[2], Received::Ais(..)), "{:?}", got[2]);
    assert!(matches!(got[3], Received::Ais(..)), "{:?}", got[3]);
}

#[test]
fn what_one_sender_is_not_measuring_does_not_withhold_another() {
    let mut senders = Senders::new(origin());
    read(&mut senders, secs(1), ip(5), &gga(8, 0));
    let Received::Values(entries) = read(&mut senders, secs(2), ip(7), &rmc()) else {
        panic!("values");
    };
    let entries: Vec<_> = entries.into_iter().map(as_entry).collect();
    let position = entries
        .iter()
        .find(|e| e.key == Key::own(POSITION).unwrap())
        .unwrap();
    assert_ne!(position.report, navcore::store::Report::NoValidData);
}

fn gateway(origin: Origin) -> Gateway {
    Gateway::new(origin, GatewayFormat::ActisenseAscii)
}

fn n2k(senders: &mut Senders<Gateway>, from: Option<IpAddr>, line: &str) -> Received {
    let turn = senders.turn(secs(1), from, gateway).unwrap();
    turn.reader.receive(secs(1), line.as_bytes()).unwrap()
}

/// PGN 129025 from bus address 0x23.
const RAPID: &str = "A000000.000 23FF2 1F801 00C8CB1C80474F06";

#[test]
fn two_gateways_with_one_bus_address_are_two_sources() {
    let mut senders = Senders::new(origin());
    let first = sources(n2k(&mut senders, ip(5), RAPID));
    let second = sources(n2k(&mut senders, ip(7), RAPID));
    assert_eq!(first[0], "nmea2000:wifi:35:129025");
    assert_eq!(second[0], "nmea2000:wifi:10-0-0-7/35:129025");
}

#[test]
fn a_claim_on_one_gateway_does_not_rename_the_others_device() {
    let claim = "A000000.000 23FF6 0EE00 0102030405060708";
    let mut senders = Senders::new(origin());
    n2k(&mut senders, ip(5), RAPID);
    n2k(&mut senders, ip(7), RAPID);
    let Received::Withdraw(gone) = n2k(&mut senders, ip(7), claim) else {
        panic!("the claim renames");
    };
    assert!(
        gone.iter()
            .all(|p| p.starts_with("nmea2000:wifi:10-0-0-7/35")),
        "{gone:?}"
    );
    assert_eq!(
        sources(n2k(&mut senders, ip(5), RAPID))[0],
        "nmea2000:wifi:35:129025"
    );
}

#[test]
fn a_new_address_takes_the_plain_name_after_sixty_seconds_of_silence() {
    let mut senders = Senders::new(origin());
    name_of(&mut senders, secs(0), ip(5));
    assert_eq!(
        name_of(&mut senders, secs(59), ip(6)),
        "nmea0183:wifi:10-0-0-6/GPRMC"
    );
    assert_eq!(
        name_of(&mut senders, secs(60), ip(7)),
        "nmea0183:wifi:GPRMC"
    );
    // A sender keeps its name, and the one that lost the plain name gets another.
    assert_eq!(
        name_of(&mut senders, secs(61), ip(6)),
        "nmea0183:wifi:10-0-0-6/GPRMC"
    );
    assert_eq!(
        name_of(&mut senders, secs(61), ip(5)),
        "nmea0183:wifi:10-0-0-5/GPRMC"
    );
}

/// Eight senders, the one of address `n` heard at second `n`.
fn full() -> Senders<Sentences> {
    let mut senders = Senders::new(origin());
    for n in 1..=8 {
        name_of(&mut senders, secs(u64::from(n)), ip(n));
    }
    senders
}

#[test]
fn a_ninth_sender_is_dropped_while_all_eight_speak() {
    let mut senders = full();
    assert!(senders.turn(secs(50), ip(9), Sentences::new).is_none());
    assert_eq!(senders.dropped(), 1);
    assert_eq!(senders.len(), MAX_SENDERS);
}

#[test]
fn a_ninth_sender_replaces_the_longest_silent_one() {
    let mut senders = full();
    // All but the second have spoken since.
    for n in [1, 3, 4, 5, 6, 7, 8] {
        name_of(&mut senders, secs(30), ip(n));
    }
    let turn = senders.turn(secs(62), ip(9), Sentences::new).unwrap();
    assert_eq!(
        turn.withdraw,
        [
            "nmea0183:wifi:10-0-0-2/".to_owned(),
            "nmea2000:wifi:10-0-0-2/".to_owned()
        ]
    );
    assert_eq!(senders.len(), MAX_SENDERS);
    assert_eq!(senders.dropped(), 0);
}

#[test]
fn handing_on_the_plain_name_takes_nothing_out() {
    let mut senders = Senders::new(origin());
    name_of(&mut senders, secs(0), ip(5));
    let turn = senders.turn(secs(60), ip(7), Sentences::new).unwrap();
    assert!(turn.withdraw.is_empty());
    assert!(turn.retired.is_some());
}

/// The frames of one PGN 129029 from bus address 0x23, as a `YDRAW` gateway writes them.
fn fast_packet() -> Vec<String> {
    let data: Vec<u8> = (0..43).collect();
    let mut frames = vec![[&[0, 43][..], &data[..6]].concat()];
    for (number, chunk) in (1u8..).zip(data[6..].chunks(7)) {
        let mut frame = [&[number][..], chunk].concat();
        frame.resize(8, 0xFF);
        frames.push(frame);
    }
    frames
        .iter()
        .map(|frame| {
            let bytes: Vec<String> = frame.iter().map(|b| format!("{b:02X}")).collect();
            format!("00:00:01.000 R 09F80523 {}", bytes.join(" "))
        })
        .collect()
}

#[test]
fn the_frames_of_two_fast_packets_do_not_mix() {
    let yacht_devices = |origin| Gateway::new(origin, GatewayFormat::YachtDevicesRaw);
    let mut senders = Senders::new(origin());
    let mut last = Vec::new();
    for frame in fast_packet() {
        last = [ip(5), ip(7)]
            .map(|from| {
                let turn = senders.turn(secs(1), from, yacht_devices).unwrap();
                turn.reader.receive(secs(1), frame.as_bytes())
            })
            .to_vec();
    }
    for got in &last {
        assert_ne!(*got, Ok(Received::Incomplete), "a message is whole");
    }
}

proptest! {
    #[test]
    fn any_senders_and_times_keep_at_most_eight(
        lines in prop::collection::vec(
            (any::<u8>(), 0u64..200, prop::collection::vec(any::<u8>(), 0..90)),
            0..200,
        )
    ) {
        let mut senders = Senders::new(origin());
        let mut at = Duration::ZERO;
        for (address, step, line) in lines {
            at += secs(step % 17);
            if let Some(turn) = senders.turn(at, ip(address % 20), Sentences::new) {
                let _ = turn.reader.receive(at, &line);
            }
            prop_assert!(senders.len() <= MAX_SENDERS);
        }
    }
}
