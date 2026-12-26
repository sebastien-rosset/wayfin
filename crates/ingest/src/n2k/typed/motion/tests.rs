//! Tests for SPEC-0048. Payloads are built from the vendored layouts (`pgn::definitions`), never from a
//! second copy of them.

use super::*;
use crate::n2k::typed::tests::hand_written;
use crate::n2k::typed::tests::{blank, code, info, set, write};
use crate::n2k::typed::{Typed, typed};
use core::f64::consts::PI;

const LEEWAY: u32 = 128000;
const HEAVE: u32 = 127252;
const SET_DRIFT: u32 = 129291;
const SPEEDS: u32 = 130578;

fn leeway(p: &[u8]) -> Leeway {
    match typed(LEEWAY, p) {
        Some(Typed::Leeway(v)) => v,
        other => panic!("expected 128000, got {other:?}"),
    }
}

fn heave(p: &[u8]) -> Heave {
    match typed(HEAVE, p) {
        Some(Typed::Heave(v)) => v,
        other => panic!("expected 127252, got {other:?}"),
    }
}

fn set_drift(p: &[u8]) -> SetAndDrift {
    match typed(SET_DRIFT, p) {
        Some(Typed::SetAndDrift(v)) => v,
        other => panic!("expected 129291, got {other:?}"),
    }
}

fn speeds(p: &[u8]) -> VesselSpeedComponents {
    match typed(SPEEDS, p) {
        Some(Typed::VesselSpeedComponents(v)) => v,
        other => panic!("expected 130578, got {other:?}"),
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

fn full_leeway() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, LEEWAY, "sid", 7);
    set(&mut p, LEEWAY, "leewayAngle", -0.0875);
    p
}

fn full_heave() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, HEAVE, "sid", 9);
    set(&mut p, HEAVE, "heave", -1.25);
    set(&mut p, HEAVE, "delay", 0.5);
    code(&mut p, HEAVE, "delaySource", 2);
    p
}

fn full_set_drift() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, SET_DRIFT, "sid", 3);
    code(&mut p, SET_DRIFT, "setReference", 1);
    set(&mut p, SET_DRIFT, "set", 2.5);
    set(&mut p, SET_DRIFT, "drift", 1.75);
    p
}

const SPEED_FIELDS: [(&str, f64); 6] = [
    ("longitudinalSpeedWaterReferenced", 2.5),
    ("transverseSpeedWaterReferenced", -0.125),
    ("longitudinalSpeedGroundReferenced", 3.0),
    ("transverseSpeedGroundReferenced", 0.25),
    ("sternSpeedWaterReferenced", -0.5),
    ("sternSpeedGroundReferenced", 0.75),
];

fn full_speeds() -> Vec<u8> {
    let mut p = blank(12);
    for (id, v) in SPEED_FIELDS {
        set(&mut p, SPEEDS, id, v);
    }
    p
}

fn speed_array(v: &VesselSpeedComponents) -> [Option<f64>; 6] {
    [
        v.water_longitudinal,
        v.water_transverse,
        v.ground_longitudinal,
        v.ground_transverse,
        v.stern_water,
        v.stern_ground,
    ]
}

// ---- the dispatch

#[test]
fn the_four_numbers_give_their_own_variants() {
    assert!(matches!(
        typed(LEEWAY, &full_leeway()),
        Some(Typed::Leeway(_))
    ));
    assert!(matches!(typed(HEAVE, &full_heave()), Some(Typed::Heave(_))));
    assert!(matches!(
        typed(SET_DRIFT, &full_set_drift()),
        Some(Typed::SetAndDrift(_))
    ));
    assert!(matches!(
        typed(SPEEDS, &full_speeds()),
        Some(Typed::VesselSpeedComponents(_))
    ));
}

#[test]
fn the_neighbours_are_not_typed() {
    for pgn in [127251, 128002, 129290, 129292, 130577, 130579] {
        // 127251 (rate of turn) and 130577 (direction data) are typed by earlier specs.
        let typed_before = matches!(pgn, 127251 | 130577);
        assert_eq!(hand_written(pgn, &[0; 20]).is_some(), typed_before, "{pgn}");
    }
}

// ---- the lookup

#[test]
fn the_four_delay_sources_have_names_and_no_other_code_has() {
    use DelaySource::*;
    for (raw, expected) in [
        (0, UserDefined),
        (1, MinimumDefined),
        (2, FactoryDefault),
        (3, MaximumSupported),
    ] {
        assert_eq!(DelaySource::from_code(raw), Some(expected), "{raw}");
    }
    for raw in 4..=300 {
        assert_eq!(DelaySource::from_code(raw), None, "{raw}");
    }
}

// ---- 128000

#[test]
fn the_leeway_has_its_sign() {
    let v = leeway(&full_leeway());
    assert_eq!(v.sid, Some(7));
    assert!(is(radians(v.leeway), -0.0875));
    let mut p = full_leeway();
    set(&mut p, LEEWAY, "leewayAngle", 0.0875);
    assert!(is(radians(leeway(&p).leeway), 0.0875));
    set(&mut p, LEEWAY, "leewayAngle", 0.0);
    assert!(is(radians(leeway(&p).leeway), 0.0));
}

#[test]
fn a_leeway_beyond_half_a_turn_is_refused_and_one_at_the_limit_is_kept() {
    for (value, kept) in [
        (PI - 0.0001, true),
        (-(PI - 0.0001), true),
        (PI + 0.0001, false),
        (-(PI + 0.0001), false),
        (PI + 0.13, false),
    ] {
        let mut p = full_leeway();
        set(&mut p, LEEWAY, "leewayAngle", value);
        assert_eq!(leeway(&p).leeway.is_some(), kept, "{value}");
    }
}

#[test]
fn what_the_leeway_message_does_not_know_is_absent() {
    let mut written = 0;
    for which in SPECIALS {
        let mut p = full_leeway();
        if special(&mut p, LEEWAY, "leewayAngle", which) {
            written += 1;
            assert_eq!(leeway(&p).leeway, None, "{which:?}");
            assert_eq!(leeway(&p).sid, Some(7));
        }
        let mut p = full_leeway();
        if special(&mut p, LEEWAY, "sid", which) {
            written += 1;
            assert_eq!(leeway(&p).sid, None, "{which:?}");
            assert!(is(radians(leeway(&p).leeway), -0.0875));
        }
    }
    assert!(written >= 4, "{written}");
    assert_eq!(
        leeway(&[]),
        Leeway {
            sid: None,
            leeway: None
        }
    );
    assert_eq!(leeway(&full_leeway()[..2]).leeway, None);
    assert!(is(radians(leeway(&full_leeway()[..3]).leeway), -0.0875));
}

// ---- 127252

#[test]
fn a_heave_message_has_every_field() {
    let v = heave(&full_heave());
    assert_eq!(v.sid, Some(9));
    assert!(is(v.heave, -1.25));
    assert!(is(v.delay, 0.5));
    assert_eq!(v.delay_source, Some(DelaySource::FactoryDefault));
    let mut p = full_heave();
    set(&mut p, HEAVE, "heave", 1.25);
    assert!(is(heave(&p).heave, 1.25));
    set(&mut p, HEAVE, "heave", 0.0);
    set(&mut p, HEAVE, "delay", 0.0);
    code(&mut p, HEAVE, "delaySource", 0);
    let v = heave(&p);
    assert!(is(v.heave, 0.0));
    assert!(is(v.delay, 0.0));
    assert_eq!(v.delay_source, Some(DelaySource::UserDefined));
}

#[test]
fn a_delay_source_beyond_the_table_is_absent() {
    for raw in 0..=15u64 {
        let mut p = full_heave();
        code(&mut p, HEAVE, "delaySource", raw);
        assert_eq!(heave(&p).delay_source, DelaySource::from_code(raw), "{raw}");
    }
}

#[test]
fn what_the_heave_message_does_not_know_is_absent() {
    let mut written = 0;
    for id in ["sid", "heave", "delay"] {
        for which in SPECIALS {
            let mut p = full_heave();
            if !special(&mut p, HEAVE, id, which) {
                continue;
            }
            written += 1;
            let mut expected = heave(&full_heave());
            match id {
                "sid" => expected.sid = None,
                "heave" => expected.heave = None,
                _ => expected.delay = None,
            }
            assert_eq!(heave(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 6, "{written}");
    let v = heave(&[]);
    assert_eq!(
        (v.sid, v.heave, v.delay, v.delay_source),
        (None, None, None, None)
    );
    // The delay source is in byte 5.
    assert_eq!(heave(&full_heave()[..5]).delay_source, None);
    assert_eq!(
        heave(&full_heave()[..6]).delay_source,
        Some(DelaySource::FactoryDefault)
    );
}

// ---- 129291

#[test]
fn a_set_and_drift_message_has_every_field() {
    let v = set_drift(&full_set_drift());
    assert_eq!(v.sid, Some(3));
    assert_eq!(v.reference, Some(DirectionReference::Magnetic));
    assert!(is(radians(v.set), 2.5));
    assert!(is(v.drift, 1.75));
    let mut p = full_set_drift();
    code(&mut p, SET_DRIFT, "setReference", 0);
    assert_eq!(set_drift(&p).reference, Some(DirectionReference::True));
}

#[test]
fn an_error_reference_hides_the_set_but_not_the_drift() {
    let mut p = full_set_drift();
    code(&mut p, SET_DRIFT, "setReference", 2);
    let v = set_drift(&p);
    assert_eq!(v.reference, None);
    assert_eq!(v.set, None);
    assert!(is(v.drift, 1.75));
    // A code the table does not have gives no reference, as for 129026; the set stays.
    let mut p = full_set_drift();
    code(&mut p, SET_DRIFT, "setReference", 3);
    let v = set_drift(&p);
    assert_eq!(v.reference, None);
    assert!(is(radians(v.set), 2.5));
}

#[test]
fn a_set_of_a_full_turn_or_more_is_refused_and_a_drift_is_never_negative() {
    let mut p = full_set_drift();
    set(&mut p, SET_DRIFT, "set", 6.2827);
    assert!(is(radians(set_drift(&p).set), 6.2827));
    for bad in [6.3, 6.5] {
        set(&mut p, SET_DRIFT, "set", bad);
        assert_eq!(set_drift(&p).set, None, "{bad}");
    }
    set(&mut p, SET_DRIFT, "set", 0.0);
    set(&mut p, SET_DRIFT, "drift", 0.0);
    let v = set_drift(&p);
    assert!(is(radians(v.set), 0.0));
    assert!(is(v.drift, 0.0));
}

#[test]
fn what_the_set_and_drift_message_does_not_know_is_absent() {
    let mut written = 0;
    for id in ["sid", "setReference", "set", "drift"] {
        for which in SPECIALS {
            let mut p = full_set_drift();
            if !special(&mut p, SET_DRIFT, id, which) {
                continue;
            }
            written += 1;
            let mut expected = set_drift(&full_set_drift());
            match id {
                "sid" => expected.sid = None,
                // An unknown or out-of-range reference leaves the set (only code 2 hides it).
                "setReference" => expected.reference = None,
                "set" => expected.set = None,
                _ => expected.drift = None,
            }
            assert_eq!(set_drift(&p), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 6, "{written}");
    assert_eq!(set_drift(&[]).drift, None);
    assert_eq!(set_drift(&full_set_drift()[..5]).drift, None);
    assert!(is(set_drift(&full_set_drift()[..6]).drift, 1.75));
}

// ---- 130578

#[test]
fn the_six_speeds_are_in_their_own_fields_with_their_signs() {
    let v = speed_array(&speeds(&full_speeds()));
    for (n, (_, value)) in SPEED_FIELDS.into_iter().enumerate() {
        assert!(is(v[n], value), "{n}");
    }
}

#[test]
fn a_zero_speed_is_a_number() {
    let mut p = full_speeds();
    for (id, _) in SPEED_FIELDS {
        set(&mut p, SPEEDS, id, 0.0);
    }
    assert_eq!(speed_array(&speeds(&p)), [Some(0.0); 6]);
}

#[test]
fn what_the_speed_message_does_not_know_is_absent() {
    let mut written = 0;
    for (n, (id, _)) in SPEED_FIELDS.into_iter().enumerate() {
        for which in SPECIALS {
            let mut p = full_speeds();
            if !special(&mut p, SPEEDS, id, which) {
                continue;
            }
            written += 1;
            let mut expected = speed_array(&speeds(&full_speeds()));
            expected[n] = None;
            assert_eq!(speed_array(&speeds(&p)), expected, "{id} {which:?}");
        }
    }
    assert!(written >= 18, "{written}");
    assert_eq!(speed_array(&speeds(&[])), [None; 6]);
    // A payload cut after the third speed holds three.
    let v = speed_array(&speeds(&full_speeds()[..6]));
    assert_eq!(v.iter().filter(|s| s.is_some()).count(), 3);
    assert!(v[..3].iter().all(Option::is_some));
}

// ---- 128001

const ACCELERATION: u32 = 128001;
const AXES: [(&str, f64); 3] = [
    ("longitudinalAcceleration", 1.25),
    ("transverseAcceleration", -0.5),
    ("verticalAcceleration", 9.81),
];

fn acceleration(p: &[u8]) -> Acceleration {
    match typed(ACCELERATION, p) {
        Some(Typed::Acceleration(v)) => v,
        other => panic!("expected 128001, got {other:?}"),
    }
}

fn axes(v: &Acceleration) -> [Option<f64>; 3] {
    [v.longitudinal, v.transverse, v.vertical]
}

fn full_acceleration() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, ACCELERATION, "sid", 5);
    for (id, v) in AXES {
        set(&mut p, ACCELERATION, id, v);
    }
    p
}

#[test]
fn one_raw_step_of_an_acceleration_is_a_hundredth_of_a_metre_per_second_squared() {
    // Written by hand, so that a change of the supplement's scale is seen: 100, -250 and 981.
    let v = acceleration(&[5, 0x64, 0x00, 0x06, 0xFF, 0xD5, 0x03, 0xFF]);
    assert_eq!(v.sid, Some(5));
    assert!(is(v.longitudinal, 1.0));
    assert!(is(v.transverse, -2.5));
    assert!(is(v.vertical, 9.81));
}

#[test]
fn the_three_axes_are_in_their_own_fields_with_their_signs() {
    let v = axes(&acceleration(&full_acceleration()));
    for (n, (_, value)) in AXES.into_iter().enumerate() {
        assert!(is(v[n], value), "{n}");
    }
    let mut p = full_acceleration();
    for (id, _) in AXES {
        set(&mut p, ACCELERATION, id, 0.0);
    }
    assert_eq!(axes(&acceleration(&p)), [Some(0.0); 3]);
}

#[test]
fn what_the_acceleration_message_does_not_know_is_absent() {
    let mut written = 0;
    for (n, (id, _)) in AXES.into_iter().enumerate() {
        for which in SPECIALS {
            let mut p = full_acceleration();
            if !special(&mut p, ACCELERATION, id, which) {
                continue;
            }
            written += 1;
            let mut expected = axes(&acceleration(&full_acceleration()));
            expected[n] = None;
            assert_eq!(axes(&acceleration(&p)), expected, "{id} {which:?}");
        }
    }
    for which in SPECIALS {
        let mut p = full_acceleration();
        if special(&mut p, ACCELERATION, "sid", which) {
            written += 1;
            assert_eq!(acceleration(&p).sid, None, "{which:?}");
        }
    }
    assert!(written >= 12, "{written}");
    assert_eq!(acceleration(&[]).sid, None);
    assert_eq!(axes(&acceleration(&[])), [None; 3]);
    // A payload cut after the first axis holds one.
    let v = axes(&acceleration(&full_acceleration()[..3]));
    assert!(v[0].is_some() && v[1].is_none() && v[2].is_none());
}

// ---- no panics

#[test]
fn every_prefix_and_every_fill_decodes_without_a_panic() {
    for len in 0..=20 {
        for fill in [0x00, 0x01, 0x7F, 0x80, 0xAA, 0xFF] {
            let p = vec![fill; len];
            for pgn in [LEEWAY, HEAVE, SET_DRIFT, SPEEDS, ACCELERATION] {
                let _ = typed(pgn, &p);
            }
        }
    }
}
