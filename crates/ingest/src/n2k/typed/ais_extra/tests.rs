//! Tests for SPEC-0046. Payloads are built from the vendored layouts (`pgn::definitions`) and the string
//! framing of SPEC-0042, never from a second copy of them.

use super::*;
use crate::n2k::pgn::definitions;
use crate::n2k::typed::tests::hand_written;
use crate::n2k::typed::tests::{blank, code, info, set, write};
use crate::n2k::typed::{Typed, typed};
use crate::nmea0183::ais::Mmsi;

const B: u32 = 129040;
const T: u32 = 129041;

fn class_b(p: &[u8]) -> AisClassBExtended {
    match typed(B, p) {
        Some(Typed::AisClassBExtended(v)) => v,
        other => panic!("expected 129040, got {other:?}"),
    }
}

fn aton(p: &[u8]) -> AisAtonReport {
    match typed(T, p) {
        Some(Typed::AisAtonReport(v)) => v,
        other => panic!("expected 129041, got {other:?}"),
    }
}

fn some(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn is(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() < 1e-9)
}

fn radians(a: Option<Angle>) -> Option<f64> {
    a.map(|a| a.radians())
}

fn degrees(p: Option<Position>) -> Option<(f64, f64)> {
    p.map(|p| (p.latitude_degrees(), p.longitude_degrees()))
}

fn close(a: Option<(f64, f64)>, b: (f64, f64)) -> bool {
    a.is_some_and(|a| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9)
}

/// Writes the name of a class B message into its fixed field.
fn put_name(p: &mut [u8], name: &[u8]) {
    let start = usize::from(info(B, "name").bit_offset) / 8;
    assert_eq!(usize::from(info(B, "name").bit_length), 160);
    for (n, byte) in name.iter().enumerate() {
        p[start + n] = *byte;
    }
}

/// A class B extended message with every field set to a distinct, valid value.
fn full_b() -> Vec<u8> {
    let mut p = blank(54);
    code(&mut p, B, "messageId", 19);
    code(&mut p, B, "repeatIndicator", 1);
    code(&mut p, B, "userId", 338_123_456);
    set(&mut p, B, "longitude", -70.5);
    set(&mut p, B, "latitude", 41.25);
    code(&mut p, B, "positionAccuracy", 1);
    code(&mut p, B, "raim", 0);
    code(&mut p, B, "timeStamp", 33);
    set(&mut p, B, "cog", 2.5);
    set(&mut p, B, "sog", 3.25);
    code(&mut p, B, "typeOfShip", 37);
    set(&mut p, B, "trueHeading", 1.25);
    code(&mut p, B, "gnssType", 8);
    set(&mut p, B, "length", 12.5);
    set(&mut p, B, "beam", 4.5);
    set(&mut p, B, "positionReferenceFromStarboard", 2.0);
    set(&mut p, B, "positionReferenceFromBow", 9.5);
    put_name(&mut p, b"SEA GLASS");
    code(&mut p, B, "dte", 1);
    code(&mut p, B, "aisMode", 1);
    p
}

/// A `STRING_LAU` of one-byte characters (SPEC-0042).
fn lau(text: &[u8]) -> Vec<u8> {
    let mut v = vec![(text.len() + 2) as u8, 1];
    v.extend_from_slice(text);
    v
}

/// An AtoN message with every field set to a distinct, valid value and the given name framing.
fn full_t(name: &[u8]) -> Vec<u8> {
    let mut p = blank(26);
    code(&mut p, T, "messageId", 21);
    code(&mut p, T, "repeatIndicator", 3);
    code(&mut p, T, "userId", 993_672_001);
    set(&mut p, T, "longitude", 12.5);
    set(&mut p, T, "latitude", -45.75);
    code(&mut p, T, "positionAccuracy", 0);
    code(&mut p, T, "raim", 1);
    code(&mut p, T, "timeStamp", 8);
    set(&mut p, T, "lengthDiameter", 3.0);
    set(&mut p, T, "beamDiameter", 2.5);
    set(&mut p, T, "positionReferenceFromStarboardEdge", 1.0);
    set(&mut p, T, "positionReferenceFromTrueNorthFacingEdge", 1.5);
    code(&mut p, T, "atonType", 25);
    code(&mut p, T, "offPositionIndicator", 1);
    code(&mut p, T, "virtualAtonFlag", 0);
    code(&mut p, T, "assignedModeFlag", 1);
    code(&mut p, T, "positionFixingDeviceType", 1);
    code(&mut p, T, "atonStatus", 0x2A);
    assert_eq!(usize::from(info(T, "atonName").bit_offset), 208);
    p.extend(lau(name));
    p
}

/// Which special value of a field to write.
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

// ---- the dispatch

#[test]
fn the_two_numbers_give_their_own_variants() {
    assert!(matches!(
        typed(B, &full_b()),
        Some(Typed::AisClassBExtended(_))
    ));
    assert!(matches!(
        typed(T, &full_t(b"BUOY")),
        Some(Typed::AisAtonReport(_))
    ));
}

#[test]
fn the_remaining_ais_numbers_are_not_typed_here() {
    for pgn in [129796, 129800] {
        assert!(hand_written(pgn, &[0; 40]).is_none(), "{pgn}");
    }
}

// ---- the position fixing device

#[test]
fn the_position_fixing_devices_are_those_of_0183_up_to_13() {
    let expected = [
        Some(Epfd::Undefined),
        Some(Epfd::Gps),
        Some(Epfd::Glonass),
        Some(Epfd::CombinedGpsGlonass),
        Some(Epfd::LoranC),
        Some(Epfd::Chayka),
        Some(Epfd::IntegratedNavigation),
        Some(Epfd::Surveyed),
        Some(Epfd::Galileo),
        // SPEC-0080 criterion 4.
        Some(Epfd::BeiDou),
        Some(Epfd::Reserved(10)),
        Some(Epfd::Reserved(11)),
        Some(Epfd::IntegratedPnt),
        Some(Epfd::Inertial),
    ];
    for raw in 0..=15u64 {
        let want = expected.get(raw as usize).copied().flatten();
        let mut p = full_b();
        code(&mut p, B, "gnssType", raw);
        assert_eq!(class_b(&p).epfd, want, "class B {raw}");
        let mut p = full_t(b"X");
        code(&mut p, T, "positionFixingDeviceType", raw);
        assert_eq!(aton(&p).epfd, want, "aton {raw}");
    }
}

// ---- class B extended

#[test]
fn a_class_b_extended_report_has_every_field() {
    let v = class_b(&full_b());
    assert_eq!(v.header.message_type, Some(19));
    assert_eq!(v.header.repeat, Some(1));
    assert_eq!(v.header.mmsi, Some(Mmsi(338_123_456)));
    assert!(close(degrees(v.position), (41.25, -70.5)));
    assert_eq!(v.high_accuracy, Some(true));
    assert_eq!(v.raim, Some(false));
    assert_eq!(v.time_stamp, Some(TimeStamp::Second(33)));
    assert!(is(radians(v.course), 2.5));
    assert!(is(v.speed, 3.25));
    assert!(is(radians(v.heading), 1.25));
    assert_eq!(v.ship_type, Some(37));
    assert!(is(v.dimensions.length, 12.5));
    assert!(is(v.dimensions.beam, 4.5));
    assert!(is(v.dimensions.from_starboard, 2.0));
    assert!(is(v.dimensions.from_bow, 9.5));
    assert_eq!(v.epfd, Some(Epfd::Galileo));
    assert_eq!(v.name, some("SEA GLASS"));
    assert_eq!(v.dte_available, Some(false));
    assert_eq!(v.assigned, Some(true));
}

#[test]
fn the_data_terminal_and_the_mode_follow_their_tables() {
    for (raw, dte) in [(0, Some(true)), (1, Some(false))] {
        let mut p = full_b();
        code(&mut p, B, "dte", raw);
        assert_eq!(class_b(&p).dte_available, dte, "dte {raw}");
    }
    for (raw, assigned) in [(0, Some(false)), (1, Some(true))] {
        let mut p = full_b();
        code(&mut p, B, "aisMode", raw);
        assert_eq!(class_b(&p).assigned, assigned, "mode {raw}");
    }
}

#[test]
fn a_zero_is_a_number_not_an_absence_in_class_b() {
    let mut p = full_b();
    for id in [
        "length",
        "beam",
        "positionReferenceFromStarboard",
        "positionReferenceFromBow",
    ] {
        set(&mut p, B, id, 0.0);
    }
    code(&mut p, B, "typeOfShip", 0);
    let v = class_b(&p);
    assert!(is(v.dimensions.length, 0.0));
    assert!(is(v.dimensions.beam, 0.0));
    assert!(is(v.dimensions.from_starboard, 0.0));
    assert!(is(v.dimensions.from_bow, 0.0));
    assert_eq!(v.ship_type, Some(0));
}

#[test]
fn what_the_message_does_not_know_is_absent_in_class_b() {
    let mut written = 0;
    for id in [
        "messageId",
        "repeatIndicator",
        "userId",
        "positionAccuracy",
        "raim",
        "timeStamp",
        "cog",
        "sog",
        "trueHeading",
        "typeOfShip",
        "gnssType",
        "length",
        "beam",
        "positionReferenceFromStarboard",
        "positionReferenceFromBow",
        "dte",
        "aisMode",
    ] {
        for which in SPECIALS {
            let mut p = full_b();
            if !special(&mut p, B, id, which) {
                continue;
            }
            written += 1;
            let mut expected = class_b(&full_b());
            match id {
                "messageId" => expected.header.message_type = None,
                "repeatIndicator" => expected.header.repeat = None,
                "userId" => expected.header.mmsi = None,
                "positionAccuracy" => expected.high_accuracy = None,
                "raim" => expected.raim = None,
                "timeStamp" => expected.time_stamp = None,
                "cog" => expected.course = None,
                "sog" => expected.speed = None,
                "trueHeading" => expected.heading = None,
                "typeOfShip" => expected.ship_type = None,
                "gnssType" => expected.epfd = None,
                "length" => expected.dimensions.length = None,
                "beam" => expected.dimensions.beam = None,
                "positionReferenceFromStarboard" => expected.dimensions.from_starboard = None,
                "positionReferenceFromBow" => expected.dimensions.from_bow = None,
                "dte" => expected.dte_available = None,
                _ => expected.assigned = None,
            }
            assert_eq!(class_b(&p), expected, "{id} {which:?}");
        }
    }
    // Most of the fields have at least one special value; a loop that wrote none would test nothing.
    assert!(written >= 20, "{written}");
}

#[test]
fn a_position_with_one_coordinate_unknown_or_out_of_range_is_absent_in_class_b() {
    for (id, value) in [("latitude", 90.5), ("longitude", 181.0)] {
        let mut p = full_b();
        set(&mut p, B, id, value);
        assert_eq!(class_b(&p).position, None, "{id}");
    }
    let mut p = full_b();
    special(&mut p, B, "latitude", Special::Unknown);
    assert_eq!(class_b(&p).position, None);
    let mut p = full_b();
    set(&mut p, B, "cog", 6.4);
    set(&mut p, B, "trueHeading", 6.4);
    let v = class_b(&p);
    assert_eq!(v.course, None);
    assert_eq!(v.heading, None);
}

#[test]
fn the_name_loses_its_padding_and_is_absent_when_nothing_is_left() {
    for (name, expected) in [
        (&b"SEA GLASS"[..], some("SEA GLASS")),
        (b"SEA GLASS@@@@@@@@@@@", some("SEA GLASS")),
        (b"ABCDEFGHIJKLMNOPQRST", some("ABCDEFGHIJKLMNOPQRST")),
        (b"A", some("A")),
        (b"", None),
        (b"@@@@", None),
    ] {
        let mut p = full_b();
        put_name(&mut p, &[0; 20]);
        put_name(&mut p, name);
        assert_eq!(class_b(&p).name, expected, "{name:?}");
    }
    let mut p = full_b();
    put_name(&mut p, &[0xFF; 20]);
    assert_eq!(class_b(&p).name, None);
    let mut p = full_b();
    put_name(&mut p, &[0; 20]);
    put_name(&mut p, b"CAF\xC9");
    assert_eq!(class_b(&p).name, some("CAF\u{C9}"));
}

#[test]
fn both_names_end_at_the_first_at_and_lose_their_spaces_as_from_nmea_0183() {
    for (sent, expected) in [
        (&b"AB   "[..], some("AB")),
        (b"AB @CD", some("AB")),
        (b" AB", some(" AB")),
        (b"     ", None),
        (b"@CD", None),
    ] {
        let mut p = full_b();
        put_name(&mut p, &[0; 20]);
        put_name(&mut p, sent);
        assert_eq!(class_b(&p).name, expected, "{sent:?}");
        assert_eq!(aton(&full_t(sent)).name, expected, "{sent:?}");
    }
}

#[test]
fn a_short_class_b_payload_has_what_it_holds_and_nothing_more() {
    let full = full_b();
    let v = class_b(&[]);
    assert_eq!(v.header.mmsi, None);
    assert_eq!(v.name, None);
    assert_eq!(v.dimensions.length, None);
    // Up to the dimensions: no name, no flags.
    let v = class_b(&full[..32]);
    assert!(is(v.dimensions.from_bow, 9.5));
    assert_eq!(v.name, None);
    assert_eq!(v.dte_available, None);
    // A name cut short is absent, not a shorter name.
    assert_eq!(class_b(&full[..51]).name, None);
    let v = class_b(&full[..52]);
    assert_eq!(v.name, some("SEA GLASS"));
    assert_eq!(v.dte_available, None);
    assert_eq!(v.assigned, None);
    let v = class_b(&full[..53]);
    assert_eq!(v.dte_available, Some(false));
    assert_eq!(v.assigned, Some(true));
}

// ---- AtoN

#[test]
fn an_aton_report_has_every_field() {
    let v = aton(&full_t(b"Fl G 4s Buoy 7"));
    assert_eq!(v.header.message_type, Some(21));
    assert_eq!(v.header.repeat, Some(3));
    assert_eq!(v.header.mmsi, Some(Mmsi(993_672_001)));
    assert!(close(degrees(v.position), (-45.75, 12.5)));
    assert_eq!(v.high_accuracy, Some(false));
    assert_eq!(v.raim, Some(true));
    assert_eq!(v.time_stamp, Some(TimeStamp::Second(8)));
    assert!(is(v.length, 3.0));
    assert!(is(v.beam, 2.5));
    assert!(is(v.from_starboard_edge, 1.0));
    assert!(is(v.from_north_edge, 1.5));
    assert_eq!(v.aton_type, Some(25));
    assert_eq!(v.off_position, Some(true));
    assert_eq!(v.virtual_aton, Some(false));
    assert_eq!(v.assigned, Some(true));
    assert_eq!(v.epfd, Some(Epfd::Gps));
    assert_eq!(v.status, Some(0x2A));
    assert_eq!(v.name, some("Fl G 4s Buoy 7"));
}

#[test]
fn every_aid_type_of_the_database_is_a_number_as_sent() {
    for raw in 0..=31u64 {
        let mut p = full_t(b"X");
        code(&mut p, T, "atonType", raw);
        assert_eq!(aton(&p).aton_type, Some(raw as u8), "type {raw}");
    }
}

#[test]
fn the_off_position_flag_is_only_valid_with_a_time_stamp_that_is_a_second() {
    for stamp in 0..=63u64 {
        for (raw, flag) in [(0, false), (1, true)] {
            let mut p = full_t(b"X");
            code(&mut p, T, "timeStamp", stamp);
            code(&mut p, T, "offPositionIndicator", raw);
            let expected = (stamp <= 59).then_some(flag);
            assert_eq!(aton(&p).off_position, expected, "stamp {stamp} flag {raw}");
        }
    }
}

#[test]
fn the_virtual_and_assigned_flags_follow_their_tables() {
    for (raw, flag) in [(0, Some(false)), (1, Some(true))] {
        let mut p = full_t(b"X");
        code(&mut p, T, "virtualAtonFlag", raw);
        assert_eq!(aton(&p).virtual_aton, flag, "virtual {raw}");
        assert_eq!(aton(&p).assigned, Some(true));
        let mut p = full_t(b"X");
        code(&mut p, T, "assignedModeFlag", raw);
        assert_eq!(aton(&p).assigned, flag, "assigned {raw}");
        assert_eq!(aton(&p).virtual_aton, Some(false));
    }
}

#[test]
fn what_the_message_does_not_know_is_absent_in_an_aton_report() {
    let mut written = 0;
    for id in [
        "messageId",
        "repeatIndicator",
        "userId",
        "positionAccuracy",
        "raim",
        "timeStamp",
        "lengthDiameter",
        "beamDiameter",
        "positionReferenceFromStarboardEdge",
        "positionReferenceFromTrueNorthFacingEdge",
        "atonType",
        "offPositionIndicator",
        "virtualAtonFlag",
        "assignedModeFlag",
        "positionFixingDeviceType",
    ] {
        for which in SPECIALS {
            let mut p = full_t(b"Buoy");
            if !special(&mut p, T, id, which) {
                continue;
            }
            written += 1;
            let mut expected = aton(&full_t(b"Buoy"));
            match id {
                "messageId" => expected.header.message_type = None,
                "repeatIndicator" => expected.header.repeat = None,
                "userId" => expected.header.mmsi = None,
                "positionAccuracy" => expected.high_accuracy = None,
                "raim" => expected.raim = None,
                "timeStamp" => {
                    expected.time_stamp = None;
                    // Without a time stamp the off-position flag is not valid either.
                    expected.off_position = None;
                }
                "lengthDiameter" => expected.length = None,
                "beamDiameter" => expected.beam = None,
                "positionReferenceFromStarboardEdge" => expected.from_starboard_edge = None,
                "positionReferenceFromTrueNorthFacingEdge" => expected.from_north_edge = None,
                "atonType" => expected.aton_type = None,
                "offPositionIndicator" => expected.off_position = None,
                "virtualAtonFlag" => expected.virtual_aton = None,
                "assignedModeFlag" => expected.assigned = None,
                _ => expected.epfd = None,
            }
            assert_eq!(aton(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 10, "{written}");
}

#[test]
fn the_status_byte_is_the_number_as_sent_whatever_it_is() {
    for raw in [0u64, 1, 0x80, 0xFF] {
        let mut p = full_t(b"X");
        code(&mut p, T, "atonStatus", raw);
        assert_eq!(aton(&p).status, Some(raw as u8), "{raw}");
    }
}

#[test]
fn an_aton_position_follows_the_same_rules_as_a_ship() {
    let mut p = full_t(b"X");
    set(&mut p, T, "latitude", -91.0);
    assert_eq!(aton(&p).position, None);
    let mut p = full_t(b"X");
    special(&mut p, T, "longitude", Special::Unknown);
    assert_eq!(aton(&p).position, None);
}

#[test]
fn the_aid_name_follows_the_string_framing() {
    assert_eq!(aton(&full_t(b"")).name, None);
    assert_eq!(aton(&full_t(b"A")).name, some("A"));
    // Padding is removed as for any string.
    assert_eq!(aton(&full_t(b"Buoy @@")).name, some("Buoy"));
    // UTF-16: a control byte of 0, two bytes a character.
    let mut p = full_t(b"");
    p.truncate(26);
    p.extend([8, 0, b'B', 0, b'a', 0, b'y', 0]);
    assert_eq!(aton(&p).name, some("Bay"));
    // No name field at all, and a name cut short.
    let full = full_t(b"Buoy");
    assert_eq!(aton(&full[..26]).name, None);
    assert_eq!(aton(&full[..28]).name, None);
}

#[test]
fn a_short_aton_payload_has_what_it_holds_and_nothing_more() {
    let full = full_t(b"Buoy");
    let v = aton(&[]);
    assert_eq!(v.header.mmsi, None);
    assert_eq!(v.status, None);
    let v = aton(&full[..12]);
    assert_eq!(v.header.mmsi, Some(Mmsi(993_672_001)));
    assert_eq!(v.position, None);
    let v = aton(&full[..24]);
    assert_eq!(v.status, None);
    assert_eq!(v.virtual_aton, Some(false));
    let v = aton(&full[..25]);
    assert_eq!(v.status, Some(0x2A));
    let v = aton(&full[..23]);
    assert_eq!(v.status, None);
}

// ---- no panics

#[test]
fn every_prefix_and_every_fill_decodes_without_a_panic() {
    for len in 0..=70 {
        for fill in [0x00, 0x01, 0x55, 0xAA, 0xFF] {
            let p = vec![fill; len];
            let _ = typed(B, &p);
            let _ = typed(T, &p);
        }
    }
}

#[test]
fn a_payload_of_unknown_values_has_no_values_at_all() {
    let mut p = vec![0u8; 54];
    for f in definitions(B)[0].fields {
        if let Some(raw) = f.unknown {
            write(
                &mut p,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw as u64,
            );
        }
    }
    put_name(&mut p, &[0xFF; 20]);
    let v = class_b(&p);
    assert_eq!(v.header.mmsi, None);
    assert_eq!(v.position, None);
    assert_eq!(v.course, None);
    assert_eq!(v.speed, None);
    assert_eq!(v.heading, None);
    assert_eq!(v.ship_type, None);
    assert_eq!(v.dimensions.length, None);
    assert_eq!(v.dimensions.beam, None);
    assert_eq!(v.dimensions.from_starboard, None);
    assert_eq!(v.dimensions.from_bow, None);
    assert_eq!(v.name, None);
    let mut p = vec![0u8; 26];
    for f in definitions(T)[0].fields {
        if let Some(raw) = f.unknown {
            write(
                &mut p,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw as u64,
            );
        }
    }
    let v = aton(&p);
    assert_eq!(v.header.mmsi, None);
    assert_eq!(v.position, None);
    assert_eq!(v.length, None);
    assert_eq!(v.beam, None);
    assert_eq!(v.name, None);
}
