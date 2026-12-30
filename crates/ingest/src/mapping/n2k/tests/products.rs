//! SPEC-0081, criteria 11 to 13: what devices say they are.

use engine_api::BusDevice;

use super::*;
use crate::n2k::Message;

/// A PGN 126996 from `source`: the model identifier and serial code in their 32 bytes each.
fn product(source: u8, model: &[u8], serial: &[u8]) -> Message {
    let field = |text: &[u8]| {
        let mut bytes = text.to_vec();
        bytes.resize(32, 0xff);
        bytes
    };
    let mut data = vec![0x34, 0x08, 0x01, 0x00];
    data.extend(field(model));
    data.extend(field(b"1.0"));
    data.extend(field(b"A"));
    data.extend(field(serial));
    data.extend([1, 2]);
    message(126_996, source, data)
}

fn claim(source: u8, name: u64) -> Message {
    message(60_928, source, name.to_le_bytes().to_vec())
}

fn message(pgn: u32, source: u8, data: Vec<u8>) -> Message {
    Message {
        pgn,
        priority: 6,
        source,
        destination: None,
        time: None,
        data,
    }
}

fn devices(mapper: &Mapper) -> Vec<BusDevice> {
    mapper.devices().collect()
}

fn named(mapper: &Mapper) -> Vec<(String, String, Option<String>)> {
    mapper
        .devices()
        .map(|d| (d.device.as_str().to_owned(), d.product, d.serial))
        .collect()
}

const NAME: u64 = 0xc050_8c00_2260_0001;

fn one(device: &str, product: &str, serial: &str) -> Vec<(String, String, Option<String>)> {
    vec![(
        device.to_owned(),
        product.to_owned(),
        Some(serial.to_owned()),
    )]
}

// Criterion 11.
#[test]
fn a_device_is_given_under_the_start_of_its_source_names() {
    let mut mapper = Mapper::new(Origin::new("bus"));
    let _ = mapper.claim(&claim(35, NAME));
    assert_eq!(devices(&mapper), []);
    let said = product(35, b"GPS 19x", b"123");
    mapper.product(&said);
    let device = "nmea2000:bus:nc0508c0022600001";
    assert_eq!(named(&mapper), one(device, "GPS 19x", "123"));
    let found = devices(&mapper).remove(0);
    assert!(found.owns(&mapper.source(&said)));
    assert!(!found.owns(&SourceId::new(&format!("{device}2:129025"))));
    mapper.product(&product(35, b"", b"123"));
    assert_eq!(devices(&mapper), []);
}

// Criterion 12.
#[test]
fn the_name_stays_with_the_device_over_claims() {
    let mut mapper = Mapper::new(Origin::new("bus"));
    mapper.product(&product(35, b"GPS 19x", b"123"));
    assert_eq!(named(&mapper), one("nmea2000:bus:35", "GPS 19x", "123"));
    let device = "nmea2000:bus:nc0508c0022600001";
    let _ = mapper.claim(&claim(35, NAME));
    assert_eq!(named(&mapper), one(device, "GPS 19x", "123"));
    let _ = mapper.claim(&claim(36, NAME));
    assert_eq!(named(&mapper), one(device, "GPS 19x", "123"));
    // Another device takes its address: it could not claim one.
    let _ = mapper.claim(&claim(36, NAME - 1));
    assert_eq!(devices(&mapper), []);
    let _ = mapper.claim(&claim(37, NAME));
    assert_eq!(named(&mapper), one(device, "GPS 19x", "123"));
}

// Criterion 13.
#[test]
fn what_is_given_is_bounded_and_printable() {
    let mut mapper = Mapper::new(Origin::new("bus"));
    mapper.product(&product(1, b" Plot\x07ter\n ", b"\x1b"));
    assert_eq!(
        named(&mapper),
        vec![("nmea2000:bus:1".to_owned(), "Plotter".to_owned(), None)]
    );
    for n in 0..600_u64 {
        let _ = mapper.claim(&claim(2, n + 10));
        mapper.product(&product(2, b"Sensor", b"1"));
        assert!(mapper.devices().count() <= 512);
    }
    mapper.product(&message(126_996, 3, vec![1, 2, 3]));
    assert!(mapper.devices().count() <= 512);
}
