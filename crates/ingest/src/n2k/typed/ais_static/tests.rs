//! Tests for SPEC-0047. Payloads are built from the vendored layouts (`pgn::definitions`), never from a
//! second copy of them.

use super::*;
use crate::n2k::pgn::definitions;
use crate::n2k::typed::tests::hand_written;
use crate::n2k::typed::tests::{blank, code, info, set, write};
use crate::n2k::typed::{Typed, typed};

const UTC: u32 = 129793;
const STATIC_A: u32 = 129794;
const PART_A: u32 = 129809;
const PART_B: u32 = 129810;

fn utc_report(p: &[u8]) -> AisUtcReport {
    match typed(UTC, p) {
        Some(Typed::AisUtcReport(v)) => v,
        other => panic!("expected 129793, got {other:?}"),
    }
}

fn class_a(p: &[u8]) -> AisClassAStatic {
    match typed(STATIC_A, p) {
        Some(Typed::AisClassAStatic(v)) => v,
        other => panic!("expected 129794, got {other:?}"),
    }
}

fn part_a(p: &[u8]) -> AisClassBStaticA {
    match typed(PART_A, p) {
        Some(Typed::AisClassBStaticA(v)) => v,
        other => panic!("expected 129809, got {other:?}"),
    }
}

fn part_b(p: &[u8]) -> AisClassBStaticB {
    match typed(PART_B, p) {
        Some(Typed::AisClassBStaticB(v)) => v,
        other => panic!("expected 129810, got {other:?}"),
    }
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn is(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() < 1e-9)
}

fn degrees(p: Option<Position>) -> Option<(f64, f64)> {
    p.map(|p| (p.latitude_degrees(), p.longitude_degrees()))
}

/// Writes a text into a fixed string field of a payload, padded with zero bytes.
fn put_text(p: &mut [u8], pgn: u32, id: &str, text: &[u8]) {
    let f = info(pgn, id);
    let start = usize::from(f.bit_offset) / 8;
    let len = usize::from(f.bit_length) / 8;
    assert!(text.len() <= len);
    for n in 0..len {
        p[start + n] = text.get(n).copied().unwrap_or(0);
    }
}

fn header(message_type: u8, repeat: u8, mmsi: u32) -> AisHeader {
    AisHeader {
        message_type: Some(message_type),
        repeat: Some(repeat),
        mmsi: Some(Mmsi(mmsi)),
        // The payloads of these tests leave the field at 0.
        transceiver: Some(crate::n2k::typed::AisTransceiver::ReceivedA),
    }
}

fn full_utc() -> Vec<u8> {
    let mut p = blank(27);
    code(&mut p, UTC, "messageId", 4);
    code(&mut p, UTC, "repeatIndicator", 1);
    code(&mut p, UTC, "userId", 3_669_702);
    set(&mut p, UTC, "longitude", -122.5);
    set(&mut p, UTC, "latitude", 37.75);
    code(&mut p, UTC, "positionAccuracy", 1);
    code(&mut p, UTC, "raim", 0);
    set(&mut p, UTC, "positionTime", 43_200.5);
    code(&mut p, UTC, "positionDate", 20_000);
    code(&mut p, UTC, "gnssType", 3);
    code(&mut p, UTC, "sequenceId", 77);
    p
}

fn full_static_a() -> Vec<u8> {
    let mut p = blank(76);
    code(&mut p, STATIC_A, "messageId", 5);
    code(&mut p, STATIC_A, "repeatIndicator", 2);
    code(&mut p, STATIC_A, "userId", 235_000_001);
    code(&mut p, STATIC_A, "imoNumber", 9_074_729);
    put_text(&mut p, STATIC_A, "callsign", b"MABC7");
    put_text(&mut p, STATIC_A, "name", b"NORTHERN STAR");
    code(&mut p, STATIC_A, "typeOfShip", 70);
    set(&mut p, STATIC_A, "length", 180.5);
    set(&mut p, STATIC_A, "beam", 28.0);
    set(&mut p, STATIC_A, "positionReferenceFromStarboard", 14.0);
    set(&mut p, STATIC_A, "positionReferenceFromBow", 150.5);
    code(&mut p, STATIC_A, "etaDate", 20_100);
    set(&mut p, STATIC_A, "etaTime", 36_000.0);
    set(&mut p, STATIC_A, "draft", 8.25);
    put_text(&mut p, STATIC_A, "destination", b"ROTTERDAM");
    code(&mut p, STATIC_A, "aisVersionIndicator", 2);
    code(&mut p, STATIC_A, "gnssType", 1);
    code(&mut p, STATIC_A, "dte", 0);
    code(&mut p, STATIC_A, "sequenceId", 12);
    p
}

fn full_part_a() -> Vec<u8> {
    let mut p = blank(27);
    code(&mut p, PART_A, "messageId", 24);
    code(&mut p, PART_A, "repeatIndicator", 0);
    code(&mut p, PART_A, "userId", 338_555_001);
    put_text(&mut p, PART_A, "name", b"SEA GLASS");
    code(&mut p, PART_A, "sequenceId", 3);
    p
}

fn full_part_b() -> Vec<u8> {
    let mut p = blank(35);
    code(&mut p, PART_B, "messageId", 24);
    code(&mut p, PART_B, "repeatIndicator", 3);
    code(&mut p, PART_B, "userId", 338_555_001);
    code(&mut p, PART_B, "typeOfShip", 37);
    put_text(&mut p, PART_B, "vendorId", b"GARMIN");
    put_text(&mut p, PART_B, "callsign", b"WDK1234");
    set(&mut p, PART_B, "length", 11.5);
    set(&mut p, PART_B, "beam", 3.5);
    set(&mut p, PART_B, "positionReferenceFromStarboard", 1.5);
    set(&mut p, PART_B, "positionReferenceFromBow", 8.0);
    code(&mut p, PART_B, "mothershipUserId", 235_000_001);
    code(&mut p, PART_B, "gnssType", 8);
    code(&mut p, PART_B, "sequenceId", 4);
    p
}

#[derive(Clone, Copy, Debug)]
enum Special {
    Unknown,
    OutOfRange,
    Reserved,
}

const SPECIALS: [Special; 3] = [Special::Unknown, Special::OutOfRange, Special::Reserved];

fn special(p: &mut [u8], pgn: u32, id: &str, which: Special) -> bool {
    let f = info(pgn, id);
    let raw = match which {
        Special::Unknown => f.unknown,
        Special::OutOfRange => f.out_of_range,
        Special::Reserved => f.reserved,
    };
    match raw {
        Some(raw) => {
            write(
                p,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw as u64,
            );
            true
        }
        None => false,
    }
}

/// The values of the fields of the header, as the special value of each field leaves them.
fn header_without(h: AisHeader, id: &str) -> AisHeader {
    match id {
        "messageId" => AisHeader {
            message_type: None,
            ..h
        },
        "repeatIndicator" => AisHeader { repeat: None, ..h },
        _ => AisHeader { mmsi: None, ..h },
    }
}

// ---- the dispatch

#[test]
fn the_four_numbers_give_their_own_variants() {
    assert!(matches!(
        typed(UTC, &full_utc()),
        Some(Typed::AisUtcReport(_))
    ));
    assert!(matches!(
        typed(STATIC_A, &full_static_a()),
        Some(Typed::AisClassAStatic(_))
    ));
    assert!(matches!(
        typed(PART_A, &full_part_a()),
        Some(Typed::AisClassBStaticA(_))
    ));
    assert!(matches!(
        typed(PART_B, &full_part_b()),
        Some(Typed::AisClassBStaticB(_))
    ));
}

#[test]
fn the_other_ais_numbers_are_not_typed_here() {
    for pgn in [129796, 129800, 129803] {
        assert!(hand_written(pgn, &[0; 40]).is_none(), "{pgn}");
    }
}

// ---- 129793

#[test]
fn a_utc_report_has_every_field() {
    let v = utc_report(&full_utc());
    assert_eq!(v.header, header(4, 1, 3_669_702));
    let (lat, lon) = degrees(v.position).expect("position");
    assert!((lat - 37.75).abs() < 1e-9 && (lon + 122.5).abs() < 1e-9);
    assert_eq!(v.high_accuracy, Some(true));
    assert_eq!(v.raim, Some(false));
    assert_eq!(v.time.days, Some(20_000));
    assert!(is(v.time.seconds, 43_200.5));
    assert_eq!(v.epfd, Some(Epfd::CombinedGpsGlonass));
    assert_eq!(v.sequence_id, Some(77));
}

#[test]
fn the_time_is_absent_when_unknown_and_refused_beyond_a_day() {
    let mut p = full_utc();
    set(&mut p, UTC, "positionTime", 0.0);
    code(&mut p, UTC, "positionDate", 0);
    let v = utc_report(&p);
    assert_eq!(v.time.days, Some(0));
    assert!(is(v.time.seconds, 0.0));
    let mut p = full_utc();
    set(&mut p, UTC, "positionTime", 86_400.0);
    assert!(is(utc_report(&p).time.seconds, 86_400.0));
    set(&mut p, UTC, "positionTime", 86_401.0);
    assert_eq!(utc_report(&p).time.seconds, None);
    for which in SPECIALS {
        let mut p = full_utc();
        if special(&mut p, UTC, "positionTime", which) {
            assert_eq!(utc_report(&p).time.seconds, None, "{which:?}");
            assert_eq!(utc_report(&p).time.days, Some(20_000));
        }
        let mut p = full_utc();
        if special(&mut p, UTC, "positionDate", which) {
            assert_eq!(utc_report(&p).time.days, None, "{which:?}");
            assert!(is(utc_report(&p).time.seconds, 43_200.5));
        }
    }
}

#[test]
fn what_the_message_does_not_know_is_absent_in_a_utc_report() {
    let mut written = 0;
    for id in [
        "messageId",
        "repeatIndicator",
        "userId",
        "positionAccuracy",
        "raim",
        "gnssType",
        "sequenceId",
    ] {
        for which in SPECIALS {
            let mut p = full_utc();
            if !special(&mut p, UTC, id, which) {
                continue;
            }
            written += 1;
            let mut expected = utc_report(&full_utc());
            match id {
                "messageId" | "repeatIndicator" | "userId" => {
                    expected.header = header_without(expected.header, id)
                }
                "positionAccuracy" => expected.high_accuracy = None,
                "raim" => expected.raim = None,
                "gnssType" => expected.epfd = None,
                _ => expected.sequence_id = None,
            }
            assert_eq!(utc_report(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 8, "{written}");
}

#[test]
fn a_utc_report_position_and_device_follow_the_rules_of_the_other_reports() {
    for (id, value) in [("latitude", 91.0), ("longitude", -181.0)] {
        let mut p = full_utc();
        set(&mut p, UTC, id, value);
        assert_eq!(utc_report(&p).position, None, "{id}");
    }
    let mut p = full_utc();
    special(&mut p, UTC, "latitude", Special::Unknown);
    assert_eq!(utc_report(&p).position, None);
    for raw in 0..=15u64 {
        let mut p = full_utc();
        code(&mut p, UTC, "gnssType", raw);
        // SPEC-0080 criterion 4: 14 and 15 are the values the bus keeps for "no value".
        assert_eq!(utc_report(&p).epfd.is_some(), raw <= 13, "{raw}");
    }
}

// ---- 129794

#[test]
fn a_class_a_static_report_has_every_field() {
    let v = class_a(&full_static_a());
    assert_eq!(v.header, header(5, 2, 235_000_001));
    assert_eq!(v.imo_number, Some(9_074_729));
    assert_eq!(v.call_sign, some("MABC7"));
    assert_eq!(v.name, some("NORTHERN STAR"));
    assert_eq!(v.ship_type, Some(70));
    assert!(is(v.dimensions.length, 180.5));
    assert!(is(v.dimensions.beam, 28.0));
    assert!(is(v.dimensions.from_starboard, 14.0));
    assert!(is(v.dimensions.from_bow, 150.5));
    assert_eq!(v.epfd, Some(Epfd::Gps));
    assert_eq!(v.eta.days, Some(20_100));
    assert!(is(v.eta.seconds, 36_000.0));
    assert!(is(v.draft, 8.25));
    assert_eq!(v.destination, some("ROTTERDAM"));
    assert_eq!(v.ais_version, Some(2));
    assert_eq!(v.dte_available, Some(true));
    assert_eq!(v.sequence_id, Some(12));
}

#[test]
fn the_ais_version_is_zero_to_three_and_a_zero_is_a_value() {
    for raw in 0..=3u64 {
        let mut p = full_static_a();
        code(&mut p, STATIC_A, "aisVersionIndicator", raw);
        assert_eq!(class_a(&p).ais_version, Some(raw as u8), "{raw}");
    }
}

#[test]
fn the_data_terminal_follows_its_table() {
    for (raw, expected) in [(0, Some(true)), (1, Some(false))] {
        let mut p = full_static_a();
        code(&mut p, STATIC_A, "dte", raw);
        assert_eq!(class_a(&p).dte_available, expected, "{raw}");
    }
}

#[test]
fn zero_is_a_number_in_a_class_a_static_report() {
    let mut p = full_static_a();
    code(&mut p, STATIC_A, "imoNumber", 0);
    code(&mut p, STATIC_A, "typeOfShip", 0);
    set(&mut p, STATIC_A, "draft", 0.0);
    set(&mut p, STATIC_A, "length", 0.0);
    let v = class_a(&p);
    assert_eq!(v.imo_number, Some(0));
    assert_eq!(v.ship_type, Some(0));
    assert!(is(v.draft, 0.0));
    assert!(is(v.dimensions.length, 0.0));
}

#[test]
fn what_the_message_does_not_know_is_absent_in_a_class_a_static_report() {
    let mut written = 0;
    for id in [
        "messageId",
        "repeatIndicator",
        "userId",
        "imoNumber",
        "typeOfShip",
        "length",
        "beam",
        "positionReferenceFromStarboard",
        "positionReferenceFromBow",
        "draft",
        "aisVersionIndicator",
        "gnssType",
        "dte",
        "sequenceId",
    ] {
        for which in SPECIALS {
            let mut p = full_static_a();
            if !special(&mut p, STATIC_A, id, which) {
                continue;
            }
            written += 1;
            let mut expected = class_a(&full_static_a());
            match id {
                "messageId" | "repeatIndicator" | "userId" => {
                    expected.header = header_without(expected.header, id)
                }
                "imoNumber" => expected.imo_number = None,
                "typeOfShip" => expected.ship_type = None,
                "length" => expected.dimensions.length = None,
                "beam" => expected.dimensions.beam = None,
                "positionReferenceFromStarboard" => expected.dimensions.from_starboard = None,
                "positionReferenceFromBow" => expected.dimensions.from_bow = None,
                "draft" => expected.draft = None,
                "aisVersionIndicator" => expected.ais_version = None,
                "gnssType" => expected.epfd = None,
                "dte" => expected.dte_available = None,
                _ => expected.sequence_id = None,
            }
            assert_eq!(class_a(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 20, "{written}");
}

#[test]
fn the_eta_follows_the_rules_of_the_other_times() {
    for which in SPECIALS {
        let mut p = full_static_a();
        if special(&mut p, STATIC_A, "etaDate", which) {
            assert_eq!(class_a(&p).eta.days, None, "{which:?}");
            assert!(is(class_a(&p).eta.seconds, 36_000.0));
        }
        let mut p = full_static_a();
        if special(&mut p, STATIC_A, "etaTime", which) {
            assert_eq!(class_a(&p).eta.seconds, None, "{which:?}");
            assert_eq!(class_a(&p).eta.days, Some(20_100));
        }
    }
    let mut p = full_static_a();
    set(&mut p, STATIC_A, "etaTime", 90_000.0);
    assert_eq!(class_a(&p).eta.seconds, None);
}

#[test]
fn the_texts_lose_their_padding_and_are_absent_when_nothing_is_left() {
    for (id, len) in [("callsign", 7), ("name", 20), ("destination", 20)] {
        for (text, expected) in [
            (&b"A"[..], some("A")),
            (b"AB@@", some("AB")),
            (b"", None),
            (b"@@@", None),
        ] {
            let mut p = full_static_a();
            put_text(&mut p, STATIC_A, id, text);
            let v = class_a(&p);
            let got = match id {
                "callsign" => v.call_sign,
                "name" => v.name,
                _ => v.destination,
            };
            assert_eq!(got, expected, "{id} {text:?}");
        }
        // A full-length text, with no padding at all.
        let mut p = full_static_a();
        put_text(&mut p, STATIC_A, id, &vec![b'Z'; len]);
        let v = class_a(&p);
        let got = match id {
            "callsign" => v.call_sign,
            "name" => v.name,
            _ => v.destination,
        };
        assert_eq!(got, Some("Z".repeat(len)), "{id} full");
        // All ones is padding too.
        let mut p = full_static_a();
        put_text(&mut p, STATIC_A, id, &[]);
        let f = info(STATIC_A, id);
        let start = usize::from(f.bit_offset) / 8;
        for byte in &mut p[start..start + len] {
            *byte = 0xFF;
        }
        let v = class_a(&p);
        let got = match id {
            "callsign" => v.call_sign,
            "name" => v.name,
            _ => v.destination,
        };
        assert_eq!(got, None, "{id} ones");
    }
}

#[test]
fn a_short_class_a_static_payload_has_what_it_holds_and_nothing_more() {
    let full = full_static_a();
    let v = class_a(&[]);
    assert_eq!(v.header.mmsi, None);
    assert_eq!(v.name, None);
    assert_eq!(v.imo_number, None);
    // The IMO number ends at byte 9, the call sign at 16: a cut text is absent.
    let v = class_a(&full[..9]);
    assert_eq!(v.imo_number, Some(9_074_729));
    assert_eq!(v.call_sign, None);
    assert_eq!(class_a(&full[..15]).call_sign, None);
    assert_eq!(class_a(&full[..16]).call_sign, some("MABC7"));
    assert_eq!(class_a(&full[..35]).name, None);
    assert_eq!(class_a(&full[..36]).name, some("NORTHERN STAR"));
    // Without the last byte the sequence number is missing and nothing else is.
    let v = class_a(&full[..75]);
    assert_eq!(v.sequence_id, None);
    assert_eq!(v.dte_available, Some(true));
    assert_eq!(v.destination, some("ROTTERDAM"));
}

// ---- 129809 and 129810

#[test]
fn a_class_b_part_a_has_the_name() {
    let v = part_a(&full_part_a());
    assert_eq!(v.header, header(24, 0, 338_555_001));
    assert_eq!(v.name, some("SEA GLASS"));
    assert_eq!(v.sequence_id, Some(3));
    let mut p = full_part_a();
    put_text(&mut p, PART_A, "name", b"");
    assert_eq!(part_a(&p).name, None);
    // A name cut by the end of the payload is absent.
    assert_eq!(part_a(&full_part_a()[..24]).name, None);
    assert_eq!(part_a(&full_part_a()[..25]).name, some("SEA GLASS"));
    assert_eq!(part_a(&full_part_a()[..26]).sequence_id, None);
}

#[test]
fn what_the_message_does_not_know_is_absent_in_a_class_b_part_a() {
    let mut written = 0;
    for id in ["messageId", "repeatIndicator", "userId", "sequenceId"] {
        for which in SPECIALS {
            let mut p = full_part_a();
            if !special(&mut p, PART_A, id, which) {
                continue;
            }
            written += 1;
            let mut expected = part_a(&full_part_a());
            match id {
                "sequenceId" => expected.sequence_id = None,
                _ => expected.header = header_without(expected.header, id),
            }
            assert_eq!(part_a(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 6, "{written}");
}

#[test]
fn a_class_b_part_b_has_every_field() {
    let v = part_b(&full_part_b());
    assert_eq!(v.header, header(24, 3, 338_555_001));
    assert_eq!(v.ship_type, Some(37));
    assert_eq!(v.vendor_id, some("GARMIN"));
    assert_eq!(v.call_sign, some("WDK1234"));
    assert!(is(v.dimensions.length, 11.5));
    assert!(is(v.dimensions.beam, 3.5));
    assert!(is(v.dimensions.from_starboard, 1.5));
    assert!(is(v.dimensions.from_bow, 8.0));
    assert_eq!(v.mothership, Some(Mmsi(235_000_001)));
    assert_eq!(v.epfd, Some(Epfd::Galileo));
    assert_eq!(v.sequence_id, Some(4));
}

#[test]
fn what_the_message_does_not_know_is_absent_in_a_class_b_part_b() {
    let mut written = 0;
    for id in [
        "messageId",
        "repeatIndicator",
        "userId",
        "typeOfShip",
        "length",
        "beam",
        "positionReferenceFromStarboard",
        "positionReferenceFromBow",
        "mothershipUserId",
        "gnssType",
        "sequenceId",
    ] {
        for which in SPECIALS {
            let mut p = full_part_b();
            if !special(&mut p, PART_B, id, which) {
                continue;
            }
            written += 1;
            let mut expected = part_b(&full_part_b());
            match id {
                "messageId" | "repeatIndicator" | "userId" => {
                    expected.header = header_without(expected.header, id)
                }
                "typeOfShip" => expected.ship_type = None,
                "length" => expected.dimensions.length = None,
                "beam" => expected.dimensions.beam = None,
                "positionReferenceFromStarboard" => expected.dimensions.from_starboard = None,
                "positionReferenceFromBow" => expected.dimensions.from_bow = None,
                "mothershipUserId" => expected.mothership = None,
                "gnssType" => expected.epfd = None,
                _ => expected.sequence_id = None,
            }
            assert_eq!(part_b(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 17, "{written}");
}

#[test]
fn the_class_b_part_b_texts_and_cuts_follow_the_rules() {
    for (text, expected) in [(&b"X"[..], some("X")), (b"", None), (b"@@", None)] {
        let mut p = full_part_b();
        put_text(&mut p, PART_B, "vendorId", text);
        put_text(&mut p, PART_B, "callsign", text);
        let v = part_b(&p);
        assert_eq!(v.vendor_id, expected, "{text:?}");
        assert_eq!(v.call_sign, expected, "{text:?}");
    }
    let full = full_part_b();
    assert_eq!(part_b(&full[..12]).vendor_id, None);
    assert_eq!(part_b(&full[..13]).vendor_id, some("GARMIN"));
    assert_eq!(part_b(&full[..19]).call_sign, None);
    assert_eq!(part_b(&full[..20]).call_sign, some("WDK1234"));
    // The mother ship is the last number before the flags.
    assert_eq!(part_b(&full[..31]).mothership, None);
    assert_eq!(part_b(&full[..32]).mothership, Some(Mmsi(235_000_001)));
    assert_eq!(part_b(&full[..34]).sequence_id, None);
}

#[test]
fn every_text_ends_at_the_first_at_and_loses_its_spaces_as_from_nmea_0183() {
    for (sent, expected) in [
        (&b"AB   "[..], some("AB")),
        (b"AB@CD", some("AB")),
        (b"AB @CD", some("AB")),
        (b" AB", some(" AB")),
        (b"     ", None),
        (b"@CD", None),
    ] {
        let mut a = full_static_a();
        for id in ["callsign", "name", "destination"] {
            put_text(&mut a, STATIC_A, id, sent);
        }
        let v = class_a(&a);
        assert_eq!(v.call_sign, expected, "{sent:?}");
        assert_eq!(v.name, expected, "{sent:?}");
        assert_eq!(v.destination, expected, "{sent:?}");

        let mut p = full_part_a();
        put_text(&mut p, PART_A, "name", sent);
        assert_eq!(part_a(&p).name, expected, "{sent:?}");

        let mut p = full_part_b();
        put_text(&mut p, PART_B, "vendorId", sent);
        put_text(&mut p, PART_B, "callsign", sent);
        let v = part_b(&p);
        assert_eq!(v.vendor_id, expected, "{sent:?}");
        assert_eq!(v.call_sign, expected, "{sent:?}");
    }
}

// ---- no panics

#[test]
fn every_prefix_and_every_fill_decodes_without_a_panic() {
    for len in 0..=90 {
        for fill in [0x00, 0x01, 0x40, 0x55, 0xAA, 0xFF] {
            let p = vec![fill; len];
            for pgn in [UTC, STATIC_A, PART_A, PART_B] {
                let _ = typed(pgn, &p);
            }
        }
    }
}

#[test]
fn a_payload_of_unknown_values_has_no_values_at_all() {
    let mut p = vec![0u8; 76];
    for f in definitions(STATIC_A)[0].fields {
        if let Some(raw) = f.unknown {
            write(
                &mut p,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw as u64,
            );
        }
    }
    for id in ["callsign", "name", "destination"] {
        let f = info(STATIC_A, id);
        let start = usize::from(f.bit_offset) / 8;
        for byte in &mut p[start..start + usize::from(f.bit_length) / 8] {
            *byte = 0xFF;
        }
    }
    let v = class_a(&p);
    assert_eq!(v.header.mmsi, None);
    assert_eq!(v.imo_number, None);
    assert_eq!(v.call_sign, None);
    assert_eq!(v.name, None);
    assert_eq!(v.ship_type, None);
    assert_eq!(v.dimensions.length, None);
    assert_eq!(v.dimensions.beam, None);
    assert_eq!(v.dimensions.from_starboard, None);
    assert_eq!(v.dimensions.from_bow, None);
    assert_eq!(v.eta.days, None);
    assert_eq!(v.eta.seconds, None);
    assert_eq!(v.draft, None);
    assert_eq!(v.destination, None);
    assert_eq!(v.epfd, None);
    assert_eq!(v.sequence_id, None);
}
