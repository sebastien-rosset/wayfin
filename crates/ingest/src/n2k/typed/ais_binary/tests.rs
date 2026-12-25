//! Tests for SPEC-0088.

use proptest::prelude::*;

use super::*;
use crate::n2k::typed::tests::hand_written;
use crate::n2k::typed::{AisTransceiver, Typed, typed};
use crate::nmea0183::ais::application::Application;

const ADDRESSED: u32 = 129_795;
const BROADCAST: u32 = 129_797;

/// The application data of an inland ship (200/10), from the 129797 message of
/// `third-party-data/nmea2000/canboat/samples/sample-single.raw.txt`.
const INLAND: [u8; 16] = [
    0x32, 0x0a, 0xc3, 0x2c, 0xf0, 0xe3, 0x6d, 0x38, 0x08, 0xa8, 0x6d, 0x07, 0xc5, 0x0f, 0x00, 0x00,
];

/// The whole recorded payload.
const RECORDED: [u8; 24] = [
    0x08, 0x00, 0x38, 0x8c, 0x0e, 0x01, 0x80, 0x00, 0x32, 0x0a, 0xc3, 0x2c, 0xf0, 0xe3, 0x6d, 0x38,
    0x08, 0xa8, 0x6d, 0x07, 0xc5, 0x0f, 0x00, 0x00,
];

fn value(pgn: u32, payload: &[u8]) -> AisBinary {
    match typed(pgn, payload) {
        Some(Typed::AisBinary(v)) => v,
        other => panic!("expected {pgn}, got {other:?}"),
    }
}

fn broadcast(bits: u16, data: &[u8]) -> Vec<u8> {
    let mut p = vec![8 | (1 << 6)];
    p.extend_from_slice(&244_660_378_u32.to_le_bytes());
    p.push(1 | (1 << 1));
    p.extend_from_slice(&bits.to_le_bytes());
    p.extend_from_slice(data);
    p
}

fn addressed(bits: u16, data: &[u8]) -> Vec<u8> {
    let mut p = vec![6];
    p.extend_from_slice(&244_660_378_u32.to_le_bytes());
    // Reserved, channel A, sequence number 2.
    p.push(1 | (2 << 6));
    p.extend_from_slice(&211_000_001_u32.to_le_bytes());
    p.push(1 << 6);
    p.extend_from_slice(&bits.to_le_bytes());
    p.extend_from_slice(data);
    p
}

// Criterion 1.
#[test]
fn a_broadcast_has_its_header() {
    let v = value(BROADCAST, &broadcast(128, &INLAND));
    assert_eq!(v.header.message_type, Some(8));
    assert_eq!(v.header.repeat, Some(1));
    assert_eq!(v.header.mmsi, Some(Mmsi(244_660_378)));
    assert_eq!(v.header.transceiver, Some(AisTransceiver::ReceivedB));
    assert_eq!(v.addressed, None);
}

// Criterion 1.
#[test]
fn an_addressed_message_has_its_destination() {
    let v = value(ADDRESSED, &addressed(128, &INLAND));
    assert_eq!(v.header.message_type, Some(6));
    assert_eq!(v.header.transceiver, Some(AisTransceiver::ReceivedA));
    let a = v.addressed.expect("addressed");
    assert_eq!(a.sequence_id, Some(2));
    assert_eq!(a.destination, Some(Mmsi(211_000_001)));
    assert_eq!(a.retransmit, Some(true));
}

// Criterion 1: unknown and cut off are absent.
#[test]
fn what_is_unknown_or_cut_off_is_absent() {
    let mut p = addressed(128, &INLAND);
    p[1..5].copy_from_slice(&u32::MAX.to_le_bytes());
    p[6..10].copy_from_slice(&u32::MAX.to_le_bytes());
    let v = value(ADDRESSED, &p);
    assert_eq!(v.header.mmsi, None);
    let a = v.addressed.expect("addressed");
    assert_eq!(a.destination, None);

    let v = value(ADDRESSED, &[6]);
    assert_eq!(v.header.message_type, Some(6));
    assert_eq!((v.header.mmsi, v.header.transceiver), (None, None));
    let a = v.addressed.expect("addressed");
    assert_eq!(
        (a.sequence_id, a.destination, a.retransmit),
        (None, None, None)
    );
    assert_eq!(v.application, None);

    let v = value(BROADCAST, &[]);
    assert_eq!(v.header.message_type, None);
    assert_eq!(v.application, None);
}

// Criterion 2.
#[test]
fn the_data_has_the_stated_number_of_bits() {
    let v = value(BROADCAST, &broadcast(128, &INLAND));
    let a = v.application.expect("application");
    assert_eq!((a.area_code, a.function), (200, 10));
    assert_eq!(a.data.len(), 112);

    // Fewer bits than the bytes hold: only those.
    let a = value(BROADCAST, &broadcast(20, &INLAND))
        .application
        .expect("application");
    assert_eq!(a.data.len(), 4);
    let a = value(BROADCAST, &broadcast(16, &INLAND))
        .application
        .expect("application");
    assert!(a.data.is_empty());
}

// Criterion 2.
#[test]
fn a_number_of_bits_that_does_not_fit_gives_no_data() {
    for bits in [0, 15, 129, u16::MAX] {
        let v = value(BROADCAST, &broadcast(bits, &INLAND));
        assert_eq!(v.application, None, "{bits}");
    }
    let v = value(BROADCAST, &broadcast(128, &[]));
    assert_eq!(v.application, None);
}

// Criterion 3: the same numbers and bits read as from NMEA 0183, by the form of the message.
#[test]
fn the_content_is_that_of_nmea_0183() {
    for (pgn, payload, addressed) in [
        (BROADCAST, broadcast(128, &INLAND), false),
        (ADDRESSED, addressed(128, &INLAND), true),
    ] {
        let v = value(pgn, &payload);
        let a = v.application.clone().expect("application");
        let carrier = Carrier {
            addressed,
            slot: false,
        };
        assert_eq!(v.content(), read(carrier, a.area_code, a.function, &a.data));
    }
    // 200/10 is a broadcast message.
    assert_eq!(value(ADDRESSED, &addressed(128, &INLAND)).content(), None);
}

// Criterion 4.
#[test]
fn the_recorded_inland_ship_is_read() {
    let v = value(BROADCAST, &RECORDED);
    assert_eq!(v.header.mmsi, Some(Mmsi(0x0e8c_3800)));
    let Some(Application::InlandShip(ship)) = v.content() else {
        panic!("expected 200/10, got {:?}", v.content());
    };
    assert_eq!(ship.number.as_deref(), Some("02308648"));
    assert_eq!(ship.length, Some(27.7));
    assert_eq!(ship.beam, Some(5.4));
    assert_eq!(ship.ship_type, Some(8440));
    assert_eq!(ship.draught, Some(1.2));
    assert_eq!(ship.loaded, None);
}

// Criterion 6.
#[test]
fn the_slot_binary_messages_are_not_typed() {
    for pgn in [129_814, 129_815] {
        assert_eq!(hand_written(pgn, &broadcast(128, &INLAND)), None);
    }
}

proptest! {
    // Criterion 7.
    #[test]
    fn no_payload_panics(
        addressed in any::<bool>(),
        payload in proptest::collection::vec(any::<u8>(), 0..300),
    ) {
        let pgn = if addressed { ADDRESSED } else { BROADCAST };
        let v = value(pgn, &payload);
        let _ = v.content();
        if let Some(a) = v.application {
            prop_assert!(a.data.len() <= payload.len() * 8);
        }
    }
}

// Criterion 1: the database's unknown, out of range and reserved codes are absent, as in the other
// AIS values.
#[test]
fn the_special_codes_are_absent() {
    for code in [u32::MAX, u32::MAX - 1, u32::MAX - 2] {
        let mut p = addressed(128, &INLAND);
        p[1..5].copy_from_slice(&code.to_le_bytes());
        p[6..10].copy_from_slice(&code.to_le_bytes());
        let v = value(ADDRESSED, &p);
        assert_eq!(v.header.mmsi, None, "{code}");
        assert_eq!(v.addressed.expect("addressed").destination, None, "{code}");
    }
    for message_type in [62, 63] {
        let mut p = broadcast(128, &INLAND);
        p[0] = message_type;
        assert_eq!(value(BROADCAST, &p).header.message_type, None);
    }
}
