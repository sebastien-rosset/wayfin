//! SPEC-0095, criterion 14: a replayed recording keeps the senders of one connection apart.

use std::net::IpAddr;

use ingest::record::tagged;

use super::*;

fn from(address: &str) -> Option<IpAddr> {
    Some(address.parse().expect("an address"))
}

fn played(log: bool, lines: &[(Option<IpAddr>, Vec<u8>)]) -> Vec<String> {
    let mut p = pipeline(&[]);
    p.add(&Source {
        name: "trip".to_owned(),
        log,
        ..Source::default()
    });
    for (n, (address, line_of)) in (0..).zip(lines) {
        let wall = Duration::from_millis(1_700_000_000_000 + n);
        let recorded = tagged(wall, "wifi", *address, line_of);
        line(&mut p, 0, 100 + n, recorded);
    }
    p.tick(ms(200));
    let mut found: Vec<String> = sources(&p)
        .into_iter()
        .filter(|name| name.contains("GPGLL"))
        .collect();
    found.sort();
    found
}

fn sources(p: &Pipeline) -> Vec<String> {
    let key = Key::own(POSITION).expect("path");
    let snapshot = p.cell().load();
    let read = snapshot.sources(&key, ms(200));
    read.into_iter()
        .map(|s| s.source.as_str().to_owned())
        .collect()
}

#[test]
fn two_recorded_senders_of_one_talker_are_two_sources_when_replayed() {
    let lines = [(from("10.0.0.5"), gll()), (from("10.0.0.7"), gll())];
    assert_eq!(
        played(true, &lines),
        ["nmea0183:trip:10-0-0-7/GPGLL", "nmea0183:trip:GPGLL"]
    );
}

#[test]
fn what_a_live_line_says_of_its_sender_is_not_taken() {
    let lines = [(from("10.0.0.5"), gll()), (from("10.0.0.7"), gll())];
    assert_eq!(played(false, &lines), ["nmea0183:trip:GPGLL"]);
}

#[test]
fn a_replayed_frame_says_its_sender_by_its_interface() {
    assert_eq!(
        recorded_sender(b"(1700000000.000000) 10.0.0.7 09F80102#01"),
        from("10.0.0.7")
    );
    assert_eq!(
        recorded_sender(b"(1700000000.000000) can0 09F80102#01"),
        None
    );
}
