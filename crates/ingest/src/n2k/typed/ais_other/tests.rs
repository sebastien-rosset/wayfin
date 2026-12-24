//! Tests for SPEC-0080. Payloads are built from the vendored layouts (`pgn::definitions`) and the string
//! framing of SPEC-0042.

use proptest::prelude::*;

use super::*;
use crate::n2k::typed::tests::{blank, code, info, set, unknown, write};
use crate::n2k::typed::{AisTransceiver, Typed, typed};

const SAR: u32 = 129_798;
const ADDRESSED: u32 = 129_801;
const BROADCAST: u32 = 129_802;
const LONG: u32 = 129_813;

fn sar(p: &[u8]) -> AisSarPosition {
    match typed(SAR, p) {
        Some(Typed::AisSarPosition(v)) => v,
        other => panic!("expected 129798, got {other:?}"),
    }
}

fn addressed(p: &[u8]) -> AisAddressedSafety {
    match typed(ADDRESSED, p) {
        Some(Typed::AisAddressedSafety(v)) => v,
        other => panic!("expected 129801, got {other:?}"),
    }
}

fn broadcast(p: &[u8]) -> AisSafetyBroadcast {
    match typed(BROADCAST, p) {
        Some(Typed::AisSafetyBroadcast(v)) => v,
        other => panic!("expected 129802, got {other:?}"),
    }
}

fn long_range(p: &[u8]) -> AisLongRange {
    match typed(LONG, p) {
        Some(Typed::AisLongRange(v)) => v,
        other => panic!("expected 129813, got {other:?}"),
    }
}

/// A `STRING_LAU` of one-byte characters (SPEC-0042).
fn lau(text: &[u8]) -> Vec<u8> {
    let mut v = vec![(text.len() + 2) as u8, 1];
    v.extend_from_slice(text);
    v
}

fn is(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() < 1e-6)
}

fn full_sar() -> Vec<u8> {
    let mut p = blank(27);
    code(&mut p, SAR, "messageId", 9);
    code(&mut p, SAR, "repeatIndicator", 1);
    code(&mut p, SAR, "userId", 111_232_001);
    set(&mut p, SAR, "longitude", -70.5);
    set(&mut p, SAR, "latitude", 41.25);
    code(&mut p, SAR, "positionAccuracy", 1);
    code(&mut p, SAR, "raim", 0);
    code(&mut p, SAR, "timeStamp", 33);
    set(&mut p, SAR, "cog", 2.5);
    set(&mut p, SAR, "sog", 61.5);
    code(&mut p, SAR, "communicationState", 0x5_1234);
    code(&mut p, SAR, "aisTransceiverInformation", 1);
    set(&mut p, SAR, "altitude", 305.0);
    code(&mut p, SAR, "dte", 0);
    p
}

// Criteria 1 to 3.
#[test]
fn an_aircraft_report_has_every_field() {
    let v = sar(&full_sar());
    assert_eq!((v.header.message_type, v.header.repeat), (Some(9), Some(1)));
    assert_eq!(v.header.mmsi, Some(Mmsi(111_232_001)));
    let p = v.position.expect("position");
    assert!(is(Some(p.latitude_degrees()), 41.25) && is(Some(p.longitude_degrees()), -70.5));
    assert_eq!((v.high_accuracy, v.raim), (Some(true), Some(false)));
    assert_eq!(v.time_stamp, Some(TimeStamp::Second(33)));
    assert!(is(v.course.map(|a| a.radians()), 2.5));
    assert!(is(v.speed, 61.5));
    assert!(is(v.altitude, 305.0));
    assert_eq!(v.dte_available, Some(true));
    assert_eq!(v.communication_state, Some(0x5_1234));
    assert_eq!(v.header.transceiver, Some(AisTransceiver::ReceivedB));
}

#[test]
fn what_an_aircraft_report_does_not_know_is_absent() {
    let mut p = full_sar();
    for id in ["longitude", "cog", "sog", "altitude"] {
        unknown(&mut p, SAR, id);
    }
    // The time stamp says "not available" with its own code.
    code(&mut p, SAR, "timeStamp", 60);
    let v = sar(&p);
    assert_eq!(v.position, None);
    assert_eq!((v.course, v.speed, v.altitude), (None, None, None));
    assert_eq!(v.time_stamp, Some(TimeStamp::NotAvailable));
    let empty = sar(&[]);
    assert_eq!(empty.header.mmsi, None);
    assert_eq!(empty.communication_state, None);
    assert_eq!(empty.header.transceiver, None);
    assert_eq!(empty.dte_available, None);
    // The state is 19 bits from bit 144: 20 bytes do not hold them all.
    assert_eq!(sar(&full_sar()[..20]).communication_state, None);
    assert_eq!(sar(&full_sar()[..21]).communication_state, Some(0x5_1234));
}

// Criterion 2.
#[test]
fn the_transceiver_information_says_how_the_message_came() {
    let want = [
        Some(AisTransceiver::ReceivedA),
        Some(AisTransceiver::ReceivedB),
        Some(AisTransceiver::TransmittedA),
        Some(AisTransceiver::TransmittedB),
        Some(AisTransceiver::NotBroadcast),
    ];
    for raw in 0..32u64 {
        let mut p = full_sar();
        code(&mut p, SAR, "aisTransceiverInformation", raw);
        let want = usize::try_from(raw)
            .ok()
            .and_then(|i| want.get(i).copied().flatten());
        assert_eq!(sar(&p).header.transceiver, want, "{raw}");
    }
}

fn head(pgn: u32, len: usize, message_type: u64) -> Vec<u8> {
    let mut p = blank(len);
    code(&mut p, pgn, "messageId", message_type);
    code(&mut p, pgn, "repeatIndicator", 2);
    code(&mut p, pgn, "sourceId", 235_000_001);
    code(&mut p, pgn, "aisTransceiverInformation", 0);
    p
}

fn full_addressed(text: &[u8]) -> Vec<u8> {
    let mut p = head(ADDRESSED, 11, 12);
    code(&mut p, ADDRESSED, "sequenceNumber", 2);
    code(&mut p, ADDRESSED, "destinationId", 244_000_002);
    code(&mut p, ADDRESSED, "retransmitFlag", 1);
    assert_eq!(
        usize::from(info(ADDRESSED, "safetyRelatedText").bit_offset),
        88
    );
    p.extend(lau(text));
    p
}

fn full_broadcast(text: &[u8]) -> Vec<u8> {
    let mut p = head(BROADCAST, 6, 14);
    assert_eq!(
        usize::from(info(BROADCAST, "safetyRelatedText").bit_offset),
        48
    );
    p.extend(lau(text));
    p
}

#[test]
fn an_addressed_safety_message_has_every_field() {
    let v = addressed(&full_addressed(b"MIND THE TOW"));
    assert_eq!(v.header.message_type, Some(12));
    assert_eq!(v.header.repeat, Some(2));
    assert_eq!(v.header.mmsi, Some(Mmsi(235_000_001)));
    assert_eq!(v.header.transceiver, Some(AisTransceiver::ReceivedA));
    assert_eq!(v.sequence_id, Some(2));
    assert_eq!(v.destination, Some(Mmsi(244_000_002)));
    assert_eq!(v.retransmit, Some(true));
    assert_eq!(v.text.as_deref(), Some("MIND THE TOW"));
}

#[test]
fn a_safety_broadcast_has_every_field() {
    let v = broadcast(&full_broadcast(b"SECURITE LOG ADRIFT"));
    assert_eq!(v.header.message_type, Some(14));
    assert_eq!(v.header.mmsi, Some(Mmsi(235_000_001)));
    assert_eq!(v.text.as_deref(), Some("SECURITE LOG ADRIFT"));
}

#[test]
fn a_text_that_is_empty_or_cut_is_absent() {
    assert_eq!(broadcast(&full_broadcast(b"")).text, None);
    let p = full_broadcast(b"SECURITE");
    assert_eq!(broadcast(&p[..p.len() - 1]).text, None);
    assert_eq!(broadcast(&p[..6]).text, None);
    assert_eq!(addressed(&full_addressed(b"")).text, None);
    assert_eq!(broadcast(&[]).header.mmsi, None);
}

fn full_long() -> Vec<u8> {
    let mut p = blank(20);
    code(&mut p, LONG, "sequenceId", 7);
    code(&mut p, LONG, "messageId", 27);
    code(&mut p, LONG, "repeatIndicator", 3);
    code(&mut p, LONG, "userId", 538_000_001);
    set(&mut p, LONG, "longitude", 150.0);
    set(&mut p, LONG, "latitude", -20.5);
    code(&mut p, LONG, "positionAccuracy", 0);
    code(&mut p, LONG, "raim", 1);
    code(&mut p, LONG, "navStatus", 1);
    code(&mut p, LONG, "positionLatency", 0);
    set(&mut p, LONG, "sog", 6.5);
    set(&mut p, LONG, "cog", 0.75);
    code(&mut p, LONG, "aisTransceiverInformation", 0);
    p
}

#[test]
fn a_long_range_report_has_every_field() {
    let v = long_range(&full_long());
    assert_eq!(
        (v.header.message_type, v.header.repeat),
        (Some(27), Some(3))
    );
    assert_eq!(v.header.mmsi, Some(Mmsi(538_000_001)));
    let p = v.position.expect("position");
    assert!(is(Some(p.latitude_degrees()), -20.5) && is(Some(p.longitude_degrees()), 150.0));
    assert_eq!((v.high_accuracy, v.raim), (Some(false), Some(true)));
    assert_eq!(v.nav_status, Some(NavStatus::AtAnchor));
    assert_eq!(v.current_position, Some(true));
    assert!(is(v.speed, 6.5));
    assert!(is(v.course.map(|a| a.radians()), 0.75));
    assert_eq!(v.sequence_id, Some(7));
    let mut old = full_long();
    code(&mut old, LONG, "positionLatency", 1);
    assert_eq!(long_range(&old).current_position, Some(false));
    assert_eq!(long_range(&full_long()[..14]).current_position, None);
    let mut none = full_long();
    write(&mut none, 16, 32, u64::from(u32::MAX));
    assert_eq!(long_range(&none).header.mmsi, None);
}

proptest! {
    // Criterion 7.
    #[test]
    fn no_payload_panics(
        pgn in prop::sample::select(vec![SAR, ADDRESSED, BROADCAST, LONG]),
        data in prop::collection::vec(any::<u8>(), 0..256),
    ) {
        prop_assert!(typed(pgn, &data).is_some());
    }
}

// Criteria 2 and 3: the values of SPEC-0045 to 0047 carry them too.
#[test]
fn every_ais_value_says_its_transceiver_information_and_state() {
    for pgn in [
        129_038, 129_039, 129_040, 129_041, 129_793, 129_794, 129_809, 129_810,
    ] {
        let mut p = blank(80);
        code(&mut p, pgn, "aisTransceiverInformation", 3);
        let found = match typed(pgn, &p) {
            Some(Typed::AisClassAPosition(v)) => v.header.transceiver,
            Some(Typed::AisClassBPosition(v)) => v.header.transceiver,
            Some(Typed::AisClassBExtended(v)) => v.header.transceiver,
            Some(Typed::AisAtonReport(v)) => v.header.transceiver,
            Some(Typed::AisUtcReport(v)) => v.header.transceiver,
            Some(Typed::AisClassAStatic(v)) => v.header.transceiver,
            Some(Typed::AisClassBStaticA(v)) => v.header.transceiver,
            Some(Typed::AisClassBStaticB(v)) => v.header.transceiver,
            other => panic!("{pgn}: {other:?}"),
        };
        assert_eq!(found, Some(AisTransceiver::TransmittedB), "{pgn}");
    }
    for pgn in [129_038, 129_039, 129_793] {
        let mut p = blank(40);
        code(&mut p, pgn, "communicationState", 0x2_BEEF);
        let state = |p: &[u8]| match typed(pgn, p) {
            Some(Typed::AisClassAPosition(v)) => v.communication_state,
            Some(Typed::AisClassBPosition(v)) => v.communication_state,
            Some(Typed::AisUtcReport(v)) => v.communication_state,
            other => panic!("{pgn}: {other:?}"),
        };
        assert_eq!(state(&p), Some(0x2_BEEF), "{pgn}");
        assert_eq!(state(&p[..20]), None, "{pgn}");
    }
}

// Criterion 1: absent stays absent in a long range report too.
#[test]
fn what_a_long_range_report_does_not_know_is_absent() {
    let mut p = full_long();
    for id in ["longitude", "sog", "cog"] {
        unknown(&mut p, LONG, id);
    }
    code(&mut p, LONG, "navStatus", 15);
    let v = long_range(&p);
    assert_eq!(v.position, None);
    assert_eq!((v.speed, v.course, v.nav_status), (None, None, None));
    let mut p = full_long();
    set(&mut p, LONG, "latitude", 91.0);
    assert_eq!(long_range(&p).position, None);
}

#[test]
fn a_text_in_an_unknown_encoding_is_absent() {
    let mut p = full_broadcast(b"SECURITE");
    p[7] = 9;
    assert_eq!(broadcast(&p).text, None);
}

// Criterion 2.
#[test]
fn the_texts_and_the_long_range_report_say_how_they_came() {
    let mut p = full_long();
    code(&mut p, LONG, "aisTransceiverInformation", 1);
    assert_eq!(
        long_range(&p).header.transceiver,
        Some(AisTransceiver::ReceivedB)
    );
    let mut p = full_addressed(b"X");
    code(&mut p, ADDRESSED, "aisTransceiverInformation", 3);
    assert_eq!(
        addressed(&p).header.transceiver,
        Some(AisTransceiver::TransmittedB)
    );
    let mut p = full_broadcast(b"X");
    code(&mut p, BROADCAST, "aisTransceiverInformation", 4);
    assert_eq!(
        broadcast(&p).header.transceiver,
        Some(AisTransceiver::NotBroadcast)
    );
}
