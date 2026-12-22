//! Tests for SPEC-0049. Payloads are built from the vendored layouts (`pgn::definitions`), never from a
//! second copy of them.

use super::*;
use crate::n2k::typed::tests::{blank, code, info, set, write};
use crate::n2k::typed::{Typed, typed};

const MOB: u32 = 127233;
const TTM: u32 = 129301;
const BAD: u32 = 129302;
const POS: u32 = 129027;
const ALT: u32 = 129028;

fn mob(p: &[u8]) -> ManOverboard {
    match typed(MOB, p) {
        Some(Typed::ManOverboard(v)) => v,
        other => panic!("expected 127233, got {other:?}"),
    }
}

fn ttm(p: &[u8]) -> TimeToMark {
    match typed(TTM, p) {
        Some(Typed::TimeToMark(v)) => v,
        other => panic!("expected 129301, got {other:?}"),
    }
}

fn bad(p: &[u8]) -> BearingAndDistance {
    match typed(BAD, p) {
        Some(Typed::BearingAndDistance(v)) => v,
        other => panic!("expected 129302, got {other:?}"),
    }
}

fn pos(p: &[u8]) -> PositionDelta {
    match typed(POS, p) {
        Some(Typed::PositionDelta(v)) => v,
        other => panic!("expected 129027, got {other:?}"),
    }
}

fn alt(p: &[u8]) -> AltitudeDelta {
    match typed(ALT, p) {
        Some(Typed::AltitudeDelta(v)) => v,
        other => panic!("expected 129028, got {other:?}"),
    }
}

fn is(a: Option<f64>, b: f64) -> bool {
    a.is_some_and(|a| (a - b).abs() < 1e-9)
}

fn radians(a: Option<Angle>) -> Option<f64> {
    a.map(|a| a.radians())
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

fn full_mob() -> Vec<u8> {
    let mut p = blank(35);
    code(&mut p, MOB, "sid", 4);
    code(&mut p, MOB, "mobEmitterId", 123_456);
    code(&mut p, MOB, "manOverboardStatus", 1);
    set(&mut p, MOB, "activationTime", 3_600.5);
    code(&mut p, MOB, "positionSource", 1);
    code(&mut p, MOB, "positionDate", 20_001);
    set(&mut p, MOB, "positionTime", 7_200.25);
    set(&mut p, MOB, "latitude", 37.5);
    set(&mut p, MOB, "longitude", -122.25);
    code(&mut p, MOB, "cogReference", 1);
    set(&mut p, MOB, "cog", 1.5);
    set(&mut p, MOB, "sog", 0.75);
    code(&mut p, MOB, "mmsiOfVesselOfOrigin", 366_000_123);
    code(&mut p, MOB, "mobEmitterBatteryLowStatus", 1);
    p
}

fn full_ttm() -> Vec<u8> {
    let mut p = blank(10);
    code(&mut p, TTM, "sid", 2);
    set(&mut p, TTM, "timeToMark", -123.5);
    code(&mut p, TTM, "markType", 3);
    code(&mut p, TTM, "markId", 987_654);
    p
}

fn full_bad() -> Vec<u8> {
    let mut p = blank(17);
    code(&mut p, BAD, "sid", 5);
    code(&mut p, BAD, "bearingReference", 0);
    code(&mut p, BAD, "calculationType", 1);
    set(&mut p, BAD, "bearingOriginToDestination", 4.5);
    set(&mut p, BAD, "distance", 1852.5);
    code(&mut p, BAD, "originMarkType", 4);
    code(&mut p, BAD, "destinationMarkType", 1);
    code(&mut p, BAD, "originMarkId", 11);
    code(&mut p, BAD, "destinationMarkId", 12);
    p
}

fn full_pos() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, POS, "sid", 6);
    set(&mut p, POS, "timeDelta", 0.25);
    set(&mut p, POS, "latitudeDelta", -0.001);
    set(&mut p, POS, "longitudeDelta", 0.002);
    p
}

fn full_alt() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, ALT, "sid", 8);
    set(&mut p, ALT, "timeDelta", 0.5);
    code(&mut p, ALT, "gnssQuality", 2);
    code(&mut p, ALT, "direction", 0);
    set(&mut p, ALT, "cog", 2.0);
    set(&mut p, ALT, "altitudeDelta", -1.5);
    p
}

// ---- the dispatch and the lookups

#[test]
fn the_five_numbers_give_their_own_variants() {
    assert!(matches!(
        typed(MOB, &full_mob()),
        Some(Typed::ManOverboard(_))
    ));
    assert!(matches!(
        typed(TTM, &full_ttm()),
        Some(Typed::TimeToMark(_))
    ));
    assert!(matches!(
        typed(BAD, &full_bad()),
        Some(Typed::BearingAndDistance(_))
    ));
    assert!(matches!(
        typed(POS, &full_pos()),
        Some(Typed::PositionDelta(_))
    ));
    assert!(matches!(
        typed(ALT, &full_alt()),
        Some(Typed::AltitudeDelta(_))
    ));
}

#[test]
fn the_lookups_have_exactly_the_codes_of_the_database() {
    use MobPositionSource::*;
    use MobStatus::*;
    for (raw, expected) in [
        (0, EmitterActivated),
        (1, ManualButton),
        (2, TestMode),
        (3, NotActive),
    ] {
        assert_eq!(MobStatus::from_code(raw), Some(expected));
    }
    assert_eq!(MobPositionSource::from_code(0), Some(EstimatedByVessel));
    assert_eq!(MobPositionSource::from_code(1), Some(ReportedByEmitter));
    for (raw, expected) in [
        (0, MarkType::Collision),
        (1, MarkType::TurningPoint),
        (2, MarkType::Reference),
        (3, MarkType::Wheelover),
        (4, MarkType::Waypoint),
    ] {
        assert_eq!(MarkType::from_code(raw), Some(expected));
    }
    for raw in 4..=300 {
        assert_eq!(MobStatus::from_code(raw), None, "{raw}");
    }
    for raw in 2..=300 {
        assert_eq!(MobPositionSource::from_code(raw), None, "{raw}");
    }
    for raw in 5..=300 {
        assert_eq!(MarkType::from_code(raw), None, "{raw}");
    }
}

// ---- 127233

#[test]
fn a_man_overboard_notification_has_every_field() {
    let v = mob(&full_mob());
    assert_eq!(v.sid, Some(4));
    assert_eq!(v.emitter_id, Some(123_456));
    assert_eq!(v.status, Some(MobStatus::ManualButton));
    assert!(is(v.activation_time, 3_600.5));
    assert_eq!(
        v.position_source,
        Some(MobPositionSource::ReportedByEmitter)
    );
    assert_eq!(v.position_time.days, Some(20_001));
    assert!(is(v.position_time.seconds, 7_200.25));
    let p = v.position.expect("position");
    assert!((p.latitude_degrees() - 37.5).abs() < 1e-9);
    assert!((p.longitude_degrees() + 122.25).abs() < 1e-9);
    assert_eq!(v.reference, Some(DirectionReference::Magnetic));
    assert!(is(radians(v.course), 1.5));
    assert!(is(v.speed, 0.75));
    assert_eq!(v.origin_mmsi, Some(Mmsi(366_000_123)));
    assert_eq!(v.battery_low, Some(true));
}

#[test]
fn a_test_notification_is_a_value_like_any_other() {
    let mut p = full_mob();
    code(&mut p, MOB, "manOverboardStatus", 2);
    assert_eq!(mob(&p).status, Some(MobStatus::TestMode));
    assert!(mob(&p).position.is_some());
}

#[test]
fn the_battery_follows_its_table() {
    for (raw, expected) in [(0, Some(false)), (1, Some(true)), (2, None), (7, None)] {
        let mut p = full_mob();
        code(&mut p, MOB, "mobEmitterBatteryLowStatus", raw);
        assert_eq!(mob(&p).battery_low, expected, "{raw}");
    }
}

#[test]
fn an_error_reference_hides_the_course_of_a_man_overboard() {
    let mut p = full_mob();
    code(&mut p, MOB, "cogReference", 2);
    let v = mob(&p);
    assert_eq!(v.reference, None);
    assert_eq!(v.course, None);
    assert!(is(v.speed, 0.75));
    code(&mut p, MOB, "cogReference", 0);
    assert_eq!(mob(&p).reference, Some(DirectionReference::True));
    code(&mut p, MOB, "cogReference", 3);
    let v = mob(&p);
    assert_eq!(v.reference, None);
    assert!(is(radians(v.course), 1.5));
}

#[test]
fn a_man_overboard_position_needs_both_coordinates_in_range() {
    for (id, value) in [("latitude", 90.5), ("longitude", 181.0)] {
        let mut p = full_mob();
        set(&mut p, MOB, id, value);
        assert_eq!(mob(&p).position, None, "{id}");
    }
    for id in ["latitude", "longitude"] {
        for which in SPECIALS {
            let mut p = full_mob();
            if special(&mut p, MOB, id, which) {
                assert_eq!(mob(&p).position, None, "{id} {which:?}");
            }
        }
    }
    let mut p = full_mob();
    set(&mut p, MOB, "latitude", 0.0);
    set(&mut p, MOB, "longitude", 0.0);
    assert!(mob(&p).position.is_some());
}

#[test]
fn a_man_overboard_course_of_a_full_turn_or_more_is_refused() {
    let mut p = full_mob();
    set(&mut p, MOB, "cog", 6.2827);
    assert!(is(radians(mob(&p).course), 6.2827));
    set(&mut p, MOB, "cog", 6.4);
    assert_eq!(mob(&p).course, None);
    set(&mut p, MOB, "cog", 0.0);
    assert!(is(radians(mob(&p).course), 0.0));
}

#[test]
fn the_activation_time_is_within_a_day() {
    let mut p = full_mob();
    set(&mut p, MOB, "activationTime", 0.0);
    assert!(is(mob(&p).activation_time, 0.0));
    set(&mut p, MOB, "activationTime", 86_400.0);
    assert!(is(mob(&p).activation_time, 86_400.0));
    set(&mut p, MOB, "activationTime", 86_401.0);
    assert_eq!(mob(&p).activation_time, None);
}

#[test]
fn what_the_man_overboard_message_does_not_know_is_absent() {
    let mut written = 0;
    for id in [
        "sid",
        "mobEmitterId",
        "manOverboardStatus",
        "activationTime",
        "positionSource",
        "positionDate",
        "positionTime",
        "sog",
        "cog",
        "mmsiOfVesselOfOrigin",
        "mobEmitterBatteryLowStatus",
    ] {
        for which in SPECIALS {
            let mut p = full_mob();
            if !special(&mut p, MOB, id, which) {
                continue;
            }
            written += 1;
            let mut expected = mob(&full_mob());
            match id {
                "sid" => expected.sid = None,
                "mobEmitterId" => expected.emitter_id = None,
                "manOverboardStatus" => expected.status = None,
                "activationTime" => expected.activation_time = None,
                "positionSource" => expected.position_source = None,
                "positionDate" => expected.position_time.days = None,
                "positionTime" => expected.position_time.seconds = None,
                "sog" => expected.speed = None,
                "cog" => expected.course = None,
                "mmsiOfVesselOfOrigin" => expected.origin_mmsi = None,
                _ => expected.battery_low = None,
            }
            assert_eq!(mob(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 20, "{written}");
    let v = mob(&[]);
    assert_eq!(
        (v.sid, v.emitter_id, v.status, v.position),
        (None, None, None, None)
    );
    // The battery is the last byte.
    assert_eq!(mob(&full_mob()[..34]).battery_low, None);
    assert_eq!(mob(&full_mob()[..35]).battery_low, Some(true));
}

// ---- 129301

#[test]
fn a_time_to_mark_has_every_field_and_its_sign() {
    let v = ttm(&full_ttm());
    assert_eq!(v.sid, Some(2));
    assert!(is(v.time_to_mark, -123.5));
    assert_eq!(v.mark_type, Some(MarkType::Wheelover));
    assert_eq!(v.mark_id, Some(987_654));
    let mut p = full_ttm();
    set(&mut p, TTM, "timeToMark", 123.5);
    assert!(is(ttm(&p).time_to_mark, 123.5));
    set(&mut p, TTM, "timeToMark", 0.0);
    assert!(is(ttm(&p).time_to_mark, 0.0));
}

#[test]
fn what_the_time_to_mark_message_does_not_know_is_absent() {
    let mut written = 0;
    for id in ["sid", "timeToMark", "markType", "markId"] {
        for which in SPECIALS {
            let mut p = full_ttm();
            if !special(&mut p, TTM, id, which) {
                continue;
            }
            written += 1;
            let mut expected = ttm(&full_ttm());
            match id {
                "sid" => expected.sid = None,
                "timeToMark" => expected.time_to_mark = None,
                "markType" => expected.mark_type = None,
                _ => expected.mark_id = None,
            }
            assert_eq!(ttm(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 6, "{written}");
    assert_eq!(ttm(&[]).mark_id, None);
    assert_eq!(ttm(&full_ttm()[..9]).mark_id, None);
    assert_eq!(ttm(&full_ttm()[..10]).mark_id, Some(987_654));
    let mut p = full_ttm();
    code(&mut p, TTM, "markType", 9);
    assert_eq!(ttm(&p).mark_type, None);
}

// ---- 129302

#[test]
fn a_bearing_and_distance_message_has_every_field() {
    let v = bad(&full_bad());
    assert_eq!(v.sid, Some(5));
    assert_eq!(v.reference, Some(DirectionReference::True));
    assert_eq!(v.mode, Some(BearingMode::Rhumbline));
    assert!(is(radians(v.bearing), 4.5));
    assert!(is(v.distance, 1852.5));
    assert_eq!(v.origin_type, Some(MarkType::Waypoint));
    assert_eq!(v.destination_type, Some(MarkType::TurningPoint));
    assert_eq!(v.origin_id, Some(11));
    assert_eq!(v.destination_id, Some(12));
}

#[test]
fn the_error_reference_hides_the_bearing_and_a_zero_is_a_number() {
    let mut p = full_bad();
    code(&mut p, BAD, "bearingReference", 2);
    let v = bad(&p);
    assert_eq!(v.reference, None);
    assert_eq!(v.bearing, None);
    assert!(is(v.distance, 1852.5));
    let mut p = full_bad();
    set(&mut p, BAD, "bearingOriginToDestination", 0.0);
    set(&mut p, BAD, "distance", 0.0);
    let v = bad(&p);
    assert!(is(radians(v.bearing), 0.0));
    assert!(is(v.distance, 0.0));
    set(&mut p, BAD, "bearingOriginToDestination", 6.4);
    assert_eq!(bad(&p).bearing, None);
    code(&mut p, BAD, "calculationType", 0);
    assert_eq!(bad(&p).mode, Some(BearingMode::GreatCircle));
}

#[test]
fn what_the_bearing_message_does_not_know_is_absent() {
    let mut written = 0;
    for id in [
        "sid",
        "bearingReference",
        "calculationType",
        "bearingOriginToDestination",
        "distance",
        "originMarkType",
        "destinationMarkType",
        "originMarkId",
        "destinationMarkId",
    ] {
        for which in SPECIALS {
            let mut p = full_bad();
            if !special(&mut p, BAD, id, which) {
                continue;
            }
            written += 1;
            let mut expected = bad(&full_bad());
            match id {
                "sid" => expected.sid = None,
                "bearingReference" => expected.reference = None,
                "calculationType" => expected.mode = None,
                "bearingOriginToDestination" => expected.bearing = None,
                "distance" => expected.distance = None,
                "originMarkType" => expected.origin_type = None,
                "destinationMarkType" => expected.destination_type = None,
                "originMarkId" => expected.origin_id = None,
                _ => expected.destination_id = None,
            }
            assert_eq!(bad(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 10, "{written}");
    assert_eq!(bad(&[]).distance, None);
    assert_eq!(bad(&full_bad()[..16]).destination_id, None);
}

// ---- 129027

#[test]
fn a_position_delta_has_its_signs() {
    let v = pos(&full_pos());
    assert_eq!(v.sid, Some(6));
    assert!(is(v.time_delta, 0.25));
    let lat = radians(v.latitude_delta).expect("latitude delta");
    let lon = radians(v.longitude_delta).expect("longitude delta");
    assert!((lat.to_degrees() + 0.001).abs() < 1e-7);
    assert!((lon.to_degrees() - 0.002).abs() < 1e-7);
    let mut p = full_pos();
    set(&mut p, POS, "latitudeDelta", 0.0);
    set(&mut p, POS, "timeDelta", 0.0);
    let v = pos(&p);
    assert!(is(radians(v.latitude_delta), 0.0));
    assert!(is(v.time_delta, 0.0));
}

#[test]
fn what_the_position_delta_message_does_not_know_is_absent() {
    let mut written = 0;
    for id in ["sid", "timeDelta", "latitudeDelta", "longitudeDelta"] {
        for which in SPECIALS {
            let mut p = full_pos();
            if !special(&mut p, POS, id, which) {
                continue;
            }
            written += 1;
            let mut expected = pos(&full_pos());
            match id {
                "sid" => expected.sid = None,
                "timeDelta" => expected.time_delta = None,
                "latitudeDelta" => expected.latitude_delta = None,
                _ => expected.longitude_delta = None,
            }
            assert_eq!(pos(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 8, "{written}");
    assert_eq!(pos(&[]).latitude_delta, None);
    assert_eq!(pos(&full_pos()[..7]).longitude_delta, None);
    assert!(pos(&full_pos()[..8]).longitude_delta.is_some());
}

// ---- 129028

#[test]
fn an_altitude_delta_has_every_field() {
    let v = alt(&full_alt());
    assert_eq!(v.sid, Some(8));
    assert!(is(v.time_delta, 0.5));
    assert_eq!(v.method, Some(GnssMethod::from_code(2).expect("method")));
    assert_eq!(v.reference, Some(DirectionReference::True));
    assert!(is(radians(v.course), 2.0));
    assert!(is(v.altitude_delta, -1.5));
    let mut p = full_alt();
    code(&mut p, ALT, "direction", 2);
    let v = alt(&p);
    assert_eq!(v.reference, None);
    assert_eq!(v.course, None);
    assert!(is(v.altitude_delta, -1.5));
    code(&mut p, ALT, "direction", 1);
    assert_eq!(alt(&p).reference, Some(DirectionReference::Magnetic));
    set(&mut p, ALT, "cog", 6.4);
    assert_eq!(alt(&p).course, None);
    set(&mut p, ALT, "altitudeDelta", 0.0);
    assert!(is(alt(&p).altitude_delta, 0.0));
}

#[test]
fn what_the_altitude_delta_message_does_not_know_is_absent() {
    let mut written = 0;
    for id in [
        "sid",
        "timeDelta",
        "gnssQuality",
        "direction",
        "cog",
        "altitudeDelta",
    ] {
        for which in SPECIALS {
            let mut p = full_alt();
            if !special(&mut p, ALT, id, which) {
                continue;
            }
            written += 1;
            let mut expected = alt(&full_alt());
            match id {
                "sid" => expected.sid = None,
                "timeDelta" => expected.time_delta = None,
                "gnssQuality" => expected.method = None,
                "direction" => expected.reference = None,
                "cog" => expected.course = None,
                _ => expected.altitude_delta = None,
            }
            assert_eq!(alt(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 8, "{written}");
    assert_eq!(alt(&[]).altitude_delta, None);
    assert_eq!(alt(&full_alt()[..7]).altitude_delta, None);
    assert!(alt(&full_alt()[..8]).altitude_delta.is_some());
}

// ---- no panics

#[test]
fn every_prefix_and_every_fill_decodes_without_a_panic() {
    for len in 0..=40 {
        for fill in [0x00, 0x01, 0x7F, 0x80, 0xAA, 0xFF] {
            let p = vec![fill; len];
            for pgn in [MOB, TTM, BAD, POS, ALT] {
                let _ = typed(pgn, &p);
            }
        }
    }
}
