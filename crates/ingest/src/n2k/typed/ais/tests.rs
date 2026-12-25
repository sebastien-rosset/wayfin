//! Tests for SPEC-0045. Payloads are built from the vendored layouts (`pgn::definitions`), never from a
//! second copy of them.

use super::*;
use crate::n2k::pgn::definitions;
use crate::n2k::typed::tests::hand_written;
use crate::n2k::typed::tests::{blank, code, info, set, unknown, write};
use crate::n2k::typed::{Typed, typed};
use crate::nmea0183::ais::Mmsi;
use core::f64::consts::TAU;

const A: u32 = 129038;
const B: u32 = 129039;

fn class_a(p: &[u8]) -> AisClassAPosition {
    match typed(A, p) {
        Some(Typed::AisClassAPosition(v)) => v,
        other => panic!("expected 129038, got {other:?}"),
    }
}

fn class_b(p: &[u8]) -> AisClassBPosition {
    match typed(B, p) {
        Some(Typed::AisClassBPosition(v)) => v,
        other => panic!("expected 129039, got {other:?}"),
    }
}

/// A class A message with every field set to a distinct, valid value.
fn full_a() -> Vec<u8> {
    let mut p = blank(28);
    code(&mut p, A, "messageId", 3);
    code(&mut p, A, "repeatIndicator", 2);
    code(&mut p, A, "userId", 366_123_456);
    set(&mut p, A, "longitude", -122.4);
    set(&mut p, A, "latitude", 37.8);
    code(&mut p, A, "positionAccuracy", 1);
    code(&mut p, A, "raim", 1);
    code(&mut p, A, "timeStamp", 17);
    set(&mut p, A, "cog", 1.5);
    set(&mut p, A, "sog", 5.14);
    set(&mut p, A, "heading", 3.0);
    set(&mut p, A, "rateOfTurn", -0.01);
    code(&mut p, A, "navStatus", 8);
    code(&mut p, A, "specialManeuverIndicator", 2);
    code(&mut p, A, "sequenceId", 9);
    p
}

/// A class B message with every field set to a distinct, valid value; the six flags are all set.
fn full_b() -> Vec<u8> {
    let mut p = blank(27);
    code(&mut p, B, "messageId", 18);
    code(&mut p, B, "repeatIndicator", 1);
    code(&mut p, B, "userId", 338_000_001);
    set(&mut p, B, "longitude", 10.25);
    set(&mut p, B, "latitude", -33.5);
    code(&mut p, B, "positionAccuracy", 1);
    code(&mut p, B, "raim", 1);
    code(&mut p, B, "timeStamp", 59);
    set(&mut p, B, "cog", 0.5);
    set(&mut p, B, "sog", 2.0);
    set(&mut p, B, "heading", 6.0);
    code(&mut p, B, "sequenceId", 200);
    for id in FLAGS {
        code(&mut p, B, id, 1);
    }
    p
}

const FLAGS: [&str; 6] = [
    "unitType",
    "integratedDisplay",
    "dsc",
    "band",
    "canHandleMsg22",
    "aisMode",
];

fn flags_of(v: &AisClassBPosition) -> [Option<bool>; 6] {
    [
        v.carrier_sense,
        v.has_display,
        v.has_dsc,
        v.whole_band,
        v.accepts_message_22,
        v.assigned,
    ]
}

fn degrees(p: Option<Position>) -> Option<(f64, f64)> {
    p.map(|p| (p.latitude_degrees(), p.longitude_degrees()))
}

fn close(a: Option<(f64, f64)>, b: (f64, f64)) -> bool {
    a.is_some_and(|a| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9)
}

fn radians(a: Option<Angle>) -> Option<f64> {
    a.map(|a| a.radians())
}

fn is(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() < 1e-9)
}

/// Which special value of a field to write.
#[derive(Clone, Copy, Debug)]
enum Special {
    Unknown,
    OutOfRange,
    Reserved,
}

/// Writes the unknown, out-of-range or reserved raw value of a field, when the database has one.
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

const SPECIALS: [Special; 3] = [Special::Unknown, Special::OutOfRange, Special::Reserved];

// ---- the dispatch

#[test]
fn the_two_numbers_give_their_own_variants() {
    assert!(matches!(
        typed(A, &full_a()),
        Some(Typed::AisClassAPosition(_))
    ));
    assert!(matches!(
        typed(B, &full_b()),
        Some(Typed::AisClassBPosition(_))
    ));
}

#[test]
fn the_other_ais_numbers_are_not_typed_here() {
    for pgn in [129796, 129800] {
        assert!(hand_written(pgn, &[0; 28]).is_none(), "{pgn}");
    }
}

// ---- the lookups

#[test]
fn every_navigation_status_of_the_database_has_a_name_and_no_other_code_does() {
    use NavStatus::*;
    let expected = [
        Some(UnderWayEngine),
        Some(AtAnchor),
        Some(NotUnderCommand),
        Some(RestrictedManoeuvrability),
        Some(ConstrainedByDraught),
        Some(Moored),
        Some(Aground),
        Some(Fishing),
        Some(UnderWaySailing),
        Some(ReservedHsc),
        Some(ReservedWig),
        Some(TowingAstern),
        Some(PushingAhead),
        None,
        Some(AisSartActive),
        None,
    ];
    for (raw, status) in expected.into_iter().enumerate() {
        let mut p = full_a();
        code(&mut p, A, "navStatus", raw as u64);
        assert_eq!(class_a(&p).nav_status, status, "status {raw}");
    }
}

#[test]
fn the_time_stamp_is_a_second_or_one_of_four_reasons() {
    for raw in 0..=63u64 {
        let mut p = full_a();
        code(&mut p, A, "timeStamp", raw);
        let expected = match raw {
            0..=59 => TimeStamp::Second(raw as u8),
            60 => TimeStamp::NotAvailable,
            61 => TimeStamp::Manual,
            62 => TimeStamp::DeadReckoning,
            _ => TimeStamp::Inoperative,
        };
        assert_eq!(class_a(&p).time_stamp, Some(expected), "stamp {raw}");
        let mut p = full_b();
        code(&mut p, B, "timeStamp", raw);
        assert_eq!(class_b(&p).time_stamp, Some(expected), "stamp {raw}");
    }
}

#[test]
fn the_four_manoeuvre_codes_have_names() {
    for (raw, expected) in [
        (0, Maneuver::NotAvailable),
        (1, Maneuver::NoSpecial),
        (2, Maneuver::Special),
        (3, Maneuver::Reserved),
    ] {
        let mut p = full_a();
        code(&mut p, A, "specialManeuverIndicator", raw);
        assert_eq!(class_a(&p).maneuver, Some(expected), "manoeuvre {raw}");
    }
}

// ---- class A

#[test]
fn a_class_a_report_has_every_field() {
    let v = class_a(&full_a());
    assert_eq!(v.header.message_type, Some(3));
    assert_eq!(v.header.repeat, Some(2));
    assert_eq!(v.header.mmsi, Some(Mmsi(366_123_456)));
    assert!(close(degrees(v.position), (37.8, -122.4)));
    assert_eq!(v.high_accuracy, Some(true));
    assert_eq!(v.raim, Some(true));
    assert_eq!(v.time_stamp, Some(TimeStamp::Second(17)));
    assert!(is(radians(v.course), 1.5));
    assert!(is(v.speed, 5.14));
    assert!(is(radians(v.heading), 3.0));
    assert!(is(v.rate_of_turn, -0.01));
    assert_eq!(v.nav_status, Some(NavStatus::UnderWaySailing));
    assert_eq!(v.maneuver, Some(Maneuver::Special));
    assert_eq!(v.sequence_id, Some(9));
}

#[test]
fn accuracy_and_raim_are_false_for_zero_and_true_for_one() {
    let mut p = full_a();
    code(&mut p, A, "positionAccuracy", 0);
    code(&mut p, A, "raim", 0);
    let v = class_a(&p);
    assert_eq!(v.high_accuracy, Some(false));
    assert_eq!(v.raim, Some(false));
    let mut p = full_a();
    code(&mut p, A, "positionAccuracy", 0);
    assert_eq!(class_a(&p).high_accuracy, Some(false));
    assert_eq!(class_a(&p).raim, Some(true));
    let mut p = full_a();
    code(&mut p, A, "raim", 0);
    assert_eq!(class_a(&p).high_accuracy, Some(true));
    assert_eq!(class_a(&p).raim, Some(false));
}

#[test]
fn a_zero_is_a_number_not_an_absence() {
    let mut p = full_a();
    set(&mut p, A, "cog", 0.0);
    set(&mut p, A, "sog", 0.0);
    set(&mut p, A, "heading", 0.0);
    set(&mut p, A, "rateOfTurn", 0.0);
    code(&mut p, A, "sequenceId", 0);
    code(&mut p, A, "messageId", 0);
    code(&mut p, A, "repeatIndicator", 0);
    let v = class_a(&p);
    assert!(is(radians(v.course), 0.0));
    assert!(is(v.speed, 0.0));
    assert!(is(radians(v.heading), 0.0));
    assert!(is(v.rate_of_turn, 0.0));
    assert_eq!(v.sequence_id, Some(0));
    assert_eq!(v.header.message_type, Some(0));
    assert_eq!(v.header.repeat, Some(0));
}

#[test]
fn the_rate_of_turn_keeps_its_sign() {
    for rate in [-0.5, -0.0003125, 0.0003125, 0.5] {
        let mut p = full_a();
        set(&mut p, A, "rateOfTurn", rate);
        assert!(is(class_a(&p).rate_of_turn, rate), "{rate}");
    }
}

#[test]
fn what_the_message_does_not_know_is_absent_in_class_a() {
    for id in [
        "messageId",
        "repeatIndicator",
        "userId",
        "positionAccuracy",
        "raim",
        "timeStamp",
        "cog",
        "sog",
        "heading",
        "rateOfTurn",
        "navStatus",
        "specialManeuverIndicator",
        "sequenceId",
    ] {
        for which in SPECIALS {
            let mut p = full_a();
            if !special(&mut p, A, id, which) {
                continue;
            }
            let v = class_a(&p);
            let rest = class_a(&full_a());
            // The field itself is absent; every other field is what it was.
            let mut expected = rest.clone();
            match id {
                "messageId" => expected.header.message_type = None,
                "repeatIndicator" => expected.header.repeat = None,
                "userId" => expected.header.mmsi = None,
                "positionAccuracy" => expected.high_accuracy = None,
                "raim" => expected.raim = None,
                "timeStamp" => expected.time_stamp = None,
                "cog" => expected.course = None,
                "sog" => expected.speed = None,
                "heading" => expected.heading = None,
                "rateOfTurn" => expected.rate_of_turn = None,
                "navStatus" => expected.nav_status = None,
                "specialManeuverIndicator" => expected.maneuver = None,
                _ => expected.sequence_id = None,
            }
            assert_eq!(v, expected, "{id} {which:?}");
        }
    }
}

#[test]
fn each_special_value_of_the_database_is_exercised() {
    // The loop above skips a field without the value; make sure it does not skip them all.
    let mut written = 0;
    for id in ["messageId", "userId", "cog", "sog", "heading", "sequenceId"] {
        for which in SPECIALS {
            if special(&mut full_a(), A, id, which) {
                written += 1;
            }
        }
    }
    assert!(written >= 12, "{written}");
}

#[test]
fn one_unknown_coordinate_takes_the_position_away() {
    for id in ["longitude", "latitude"] {
        for which in SPECIALS {
            let mut p = full_a();
            if special(&mut p, A, id, which) {
                assert_eq!(class_a(&p).position, None, "{id} {which:?}");
            }
        }
    }
    let mut p = full_a();
    unknown(&mut p, A, "longitude");
    assert_eq!(class_a(&p).position, None);
}

#[test]
fn positions_at_the_edges_of_the_world_are_kept_and_beyond_are_refused() {
    for (lat, lon) in [
        (90.0, 0.0),
        (-90.0, 0.0),
        (0.0, 179.9999999),
        (0.0, -179.9999999),
    ] {
        let mut p = full_a();
        set(&mut p, A, "latitude", lat);
        set(&mut p, A, "longitude", lon);
        assert!(
            close(degrees(class_a(&p).position), (lat, lon)),
            "{lat} {lon}"
        );
    }
    let mut p = full_a();
    set(&mut p, A, "longitude", 180.0);
    assert!(degrees(class_a(&p).position).is_some_and(|d| d.1.abs() == 180.0));
    for (lat, lon) in [(90.5, 0.0), (-91.0, 0.0), (0.0, 180.5), (0.0, -181.0)] {
        let mut p = full_a();
        set(&mut p, A, "latitude", lat);
        set(&mut p, A, "longitude", lon);
        assert_eq!(class_a(&p).position, None, "{lat} {lon}");
    }
}

#[test]
fn a_course_or_heading_of_a_full_turn_or_more_is_refused() {
    for id in ["cog", "heading"] {
        let mut p = full_a();
        set(&mut p, A, id, 6.2827);
        let v = class_a(&p);
        let angle = if id == "cog" { v.course } else { v.heading };
        assert!(is(radians(angle), 6.2827), "{id}");
        for bad in [TAU + 0.0001, 6.5, 6.5535 - 0.0003] {
            let mut p = full_a();
            set(&mut p, A, id, bad);
            let v = class_a(&p);
            let angle = if id == "cog" { v.course } else { v.heading };
            assert_eq!(angle, None, "{id} {bad}");
        }
    }
}

#[test]
fn the_speed_is_in_metres_per_second() {
    let mut p = full_a();
    set(&mut p, A, "sog", 0.01);
    assert!(is(class_a(&p).speed, 0.01));
    set(&mut p, A, "sog", 12.34);
    assert!(is(class_a(&p).speed, 12.34));
}

#[test]
fn a_short_class_a_payload_has_what_it_holds_and_nothing_more() {
    let full = full_a();
    assert_eq!(class_a(&[]), class_a(&blank(0)));
    let v = class_a(&[]);
    assert_eq!(v.header.mmsi, None);
    assert_eq!(v.position, None);
    // Twelve bytes hold the MMSI and the longitude, but not the latitude.
    let v = class_a(&full[..12]);
    assert_eq!(v.header.mmsi, Some(Mmsi(366_123_456)));
    assert_eq!(v.header.message_type, Some(3));
    assert_eq!(v.position, None);
    assert_eq!(v.course, None);
    // Thirteen bytes hold the position and the flags; the course is cut.
    let v = class_a(&full[..14]);
    assert!(close(degrees(v.position), (37.8, -122.4)));
    assert_eq!(v.high_accuracy, Some(true));
    assert_eq!(v.raim, Some(true));
    assert_eq!(v.time_stamp, Some(TimeStamp::Second(17)));
    assert_eq!(v.course, None);
    assert_eq!(v.speed, None);
    // Without the last byte the sequence number is missing and nothing else is.
    let v = class_a(&full[..27]);
    assert_eq!(v.sequence_id, None);
    assert_eq!(v.maneuver, Some(Maneuver::Special));
    assert_eq!(v.nav_status, Some(NavStatus::UnderWaySailing));
}

// ---- class B

#[test]
fn a_class_b_report_has_every_field() {
    let v = class_b(&full_b());
    assert_eq!(v.header.message_type, Some(18));
    assert_eq!(v.header.repeat, Some(1));
    assert_eq!(v.header.mmsi, Some(Mmsi(338_000_001)));
    assert!(close(degrees(v.position), (-33.5, 10.25)));
    assert_eq!(v.high_accuracy, Some(true));
    assert_eq!(v.raim, Some(true));
    assert_eq!(v.time_stamp, Some(TimeStamp::Second(59)));
    assert!(is(radians(v.course), 0.5));
    assert!(is(v.speed, 2.0));
    assert!(is(radians(v.heading), 6.0));
    assert_eq!(v.sequence_id, Some(200));
    assert_eq!(flags_of(&v), [Some(true); 6]);
}

#[test]
fn each_class_b_flag_has_its_own_bit_and_its_own_meaning() {
    for (n, id) in FLAGS.into_iter().enumerate() {
        let mut p = full_b();
        for other in FLAGS {
            code(&mut p, B, other, 0);
        }
        code(&mut p, B, id, 1);
        let mut expected = [Some(false); 6];
        expected[n] = Some(true);
        assert_eq!(flags_of(&class_b(&p)), expected, "{id} alone");
    }
    // The flags are false, not absent, when the payload says zero.
    let mut p = full_b();
    for id in FLAGS {
        code(&mut p, B, id, 0);
    }
    assert_eq!(flags_of(&class_b(&p)), [Some(false); 6]);
}

#[test]
fn the_class_b_flags_are_absent_when_the_payload_stops_before_them() {
    let full = full_b();
    // The flags are in bits 194 to 199: byte 24.
    assert_eq!(usize::from(info(B, "unitType").bit_offset), 194);
    assert_eq!(flags_of(&class_b(&full[..24])), [None; 6]);
    assert_eq!(flags_of(&class_b(&full[..25])), [Some(true); 6]);
    // The sequence number is the last byte.
    assert_eq!(class_b(&full[..26]).sequence_id, None);
    assert_eq!(class_b(&full[..27]).sequence_id, Some(200));
}

#[test]
fn what_the_message_does_not_know_is_absent_in_class_b() {
    for id in [
        "messageId",
        "repeatIndicator",
        "userId",
        "positionAccuracy",
        "raim",
        "timeStamp",
        "cog",
        "sog",
        "heading",
        "sequenceId",
    ] {
        for which in SPECIALS {
            let mut p = full_b();
            if !special(&mut p, B, id, which) {
                continue;
            }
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
                "heading" => expected.heading = None,
                _ => expected.sequence_id = None,
            }
            assert_eq!(class_b(&p), expected, "{id} {which:?}");
        }
    }
}

#[test]
fn a_class_b_position_follows_the_same_rules_as_class_a() {
    let mut p = full_b();
    special(&mut p, B, "latitude", Special::Unknown);
    assert_eq!(class_b(&p).position, None);
    let mut p = full_b();
    set(&mut p, B, "longitude", 181.0);
    assert_eq!(class_b(&p).position, None);
    let mut p = full_b();
    set(&mut p, B, "cog", 6.4);
    set(&mut p, B, "heading", 6.4);
    let v = class_b(&p);
    assert_eq!(v.course, None);
    assert_eq!(v.heading, None);
}

// ---- no panics

#[test]
fn every_prefix_and_every_fill_decodes_without_a_panic() {
    for len in 0..=40 {
        for fill in [0x00, 0x55, 0xAA, 0xFF] {
            let p = vec![fill; len];
            let _ = typed(A, &p);
            let _ = typed(B, &p);
        }
    }
}

#[test]
fn a_payload_of_unknown_values_has_no_values_at_all() {
    // All ones is not unknown for a signed field (a latitude of -1e-7 degrees), so each field gets its own
    // unknown value from the database.
    let mut p = vec![0u8; 28];
    for f in definitions(A)[0].fields {
        if let Some(raw) = f.unknown {
            write(
                &mut p,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw as u64,
            );
        }
    }
    let a = class_a(&p);
    assert_eq!(a.header.message_type, None);
    assert_eq!(a.header.mmsi, None);
    assert_eq!(a.position, None);
    assert_eq!(a.course, None);
    assert_eq!(a.speed, None);
    assert_eq!(a.heading, None);
    assert_eq!(a.rate_of_turn, None);
    assert_eq!(a.nav_status, None);
    assert_eq!(a.sequence_id, None);
    let mut p = vec![0u8; 27];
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
    let b = class_b(&p);
    assert_eq!(b.header.message_type, None);
    assert_eq!(b.header.mmsi, None);
    assert_eq!(b.position, None);
    assert_eq!(b.course, None);
    assert_eq!(b.speed, None);
    assert_eq!(b.heading, None);
    assert_eq!(b.sequence_id, None);
}
