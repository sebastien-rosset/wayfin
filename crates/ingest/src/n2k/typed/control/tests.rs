//! Tests for SPEC-0041. Payloads are built from the vendored layouts (`pgn::definitions`), never from a
//! second copy of them.

use super::*;
use crate::n2k::typed::tests::hand_written;
use crate::n2k::typed::tests::{blank, code, info, near, set};
use crate::n2k::typed::{Typed, typed};
use core::f64::consts::{PI, TAU};

const CONTROL: u32 = 127237;

fn control(p: &[u8]) -> HeadingTrackControl {
    match typed(CONTROL, p) {
        Some(Typed::HeadingTrackControl(v)) => v,
        other => panic!("expected 127237, got {other:?}"),
    }
}

/// Sets a field to the raw value the database gives for `what` ("unknown", "out of range" or
/// "reserved"); false when it gives none for that field.
fn special(payload: &mut [u8], id: &str, what: &str) -> bool {
    let f = info(CONTROL, id);
    let raw = match what {
        "unknown" => f.unknown,
        "out of range" => f.out_of_range,
        _ => f.reserved,
    };
    match raw {
        Some(raw) => {
            code(payload, CONTROL, id, raw as u64);
            true
        }
        None => false,
    }
}

fn filled() -> Vec<u8> {
    let mut p = blank(21);
    code(&mut p, CONTROL, "rudderLimitExceeded", 1);
    code(&mut p, CONTROL, "offHeadingLimitExceeded", 0);
    code(&mut p, CONTROL, "offTrackLimitExceeded", 1);
    code(&mut p, CONTROL, "override", 0);
    code(&mut p, CONTROL, "steeringMode", 4);
    code(&mut p, CONTROL, "turnMode", 1);
    code(&mut p, CONTROL, "headingReference", 1);
    code(&mut p, CONTROL, "commandedRudderDirection", 2);
    set(&mut p, CONTROL, "commandedRudderAngle", -0.25);
    set(&mut p, CONTROL, "headingToSteerCourse", 3.75);
    set(&mut p, CONTROL, "track", 1.5);
    set(&mut p, CONTROL, "rudderLimit", 0.5);
    set(&mut p, CONTROL, "offHeadingLimit", 0.25);
    set(&mut p, CONTROL, "radiusOfTurnOrder", -150.0);
    set(&mut p, CONTROL, "rateOfTurnOrder", 0.015625);
    set(&mut p, CONTROL, "offTrackLimit", 300.0);
    set(&mut p, CONTROL, "vesselHeading", 3.5);
    p
}

fn radians(a: Option<geodesy::Angle>) -> f64 {
    a.expect("an angle").radians()
}

#[test]
fn the_message() {
    let v = control(&filled());
    assert_eq!(v.rudder_limit_exceeded, Some(true));
    assert_eq!(v.off_heading_limit_exceeded, Some(false));
    assert_eq!(v.off_track_limit_exceeded, Some(true));
    assert_eq!(v.override_active, Some(false));
    assert_eq!(v.steering_mode, Some(SteeringMode::HeadingControl));
    assert_eq!(v.turn_mode, Some(TurnMode::TurnRateControlled));
    assert_eq!(v.heading_reference, Some(DirectionReference::Magnetic));
    assert_eq!(v.commanded_rudder_direction, Some(RudderDirection::ToPort));
    assert!(near(radians(v.commanded_rudder_angle), -0.25));
    assert!(near(radians(v.heading_to_steer), 3.75));
    assert!(near(radians(v.track), 1.5));
    assert!(near(radians(v.rudder_limit), 0.5));
    assert!(near(radians(v.off_heading_limit), 0.25));
    assert!(near(v.radius_of_turn_order.unwrap(), -150.0));
    assert!(near(v.rate_of_turn_order.unwrap(), 0.015625));
    assert!(near(v.off_track_limit.unwrap(), 300.0));
    assert!(near(radians(v.vessel_heading), 3.5));
}

#[test]
fn only_the_number_itself_is_typed() {
    assert!(matches!(
        typed(CONTROL, &[0; 21]),
        Some(Typed::HeadingTrackControl(_))
    ));
    for pgn in [127236, 127238, 130060] {
        assert_eq!(hand_written(pgn, &[0; 40]), None, "{pgn}");
    }
}

#[test]
fn a_yes_no_is_a_bool_and_the_others_are_absent() {
    for id in [
        "rudderLimitExceeded",
        "offHeadingLimitExceeded",
        "offTrackLimitExceeded",
        "override",
    ] {
        for (raw, expected) in [(0u64, Some(false)), (1, Some(true)), (2, None), (3, None)] {
            let mut p = filled();
            code(&mut p, CONTROL, id, raw);
            let v = control(&p);
            let got = match id {
                "rudderLimitExceeded" => v.rudder_limit_exceeded,
                "offHeadingLimitExceeded" => v.off_heading_limit_exceeded,
                "offTrackLimitExceeded" => v.off_track_limit_exceeded,
                _ => v.override_active,
            };
            assert_eq!(got, expected, "{id} {raw}");
        }
    }
}

#[test]
fn every_steering_mode_has_a_name_and_the_others_have_none() {
    let all = [
        SteeringMode::MainSteering,
        SteeringMode::NonFollowUpDevice,
        SteeringMode::FollowUpDevice,
        SteeringMode::HeadingControlStandalone,
        SteeringMode::HeadingControl,
        SteeringMode::TrackControl,
    ];
    for (raw, expected) in all.into_iter().enumerate() {
        let mut p = filled();
        code(&mut p, CONTROL, "steeringMode", raw as u64);
        assert_eq!(control(&p).steering_mode, Some(expected), "{raw}");
        assert_eq!(SteeringMode::from_code(raw as u64), Some(expected));
    }
    for raw in [6u64, 7] {
        let mut p = filled();
        code(&mut p, CONTROL, "steeringMode", raw);
        assert_eq!(control(&p).steering_mode, None, "{raw}");
        assert_eq!(SteeringMode::from_code(raw), None);
    }
}

#[test]
fn every_turn_mode_has_a_name_and_the_others_have_none() {
    let all = [
        TurnMode::RudderLimitControlled,
        TurnMode::TurnRateControlled,
        TurnMode::RadiusControlled,
    ];
    for (raw, expected) in all.into_iter().enumerate() {
        let mut p = filled();
        code(&mut p, CONTROL, "turnMode", raw as u64);
        assert_eq!(control(&p).turn_mode, Some(expected), "{raw}");
        assert_eq!(TurnMode::from_code(raw as u64), Some(expected));
    }
    for raw in [3u64, 7] {
        let mut p = filled();
        code(&mut p, CONTROL, "turnMode", raw);
        assert_eq!(control(&p).turn_mode, None, "{raw}");
        assert_eq!(TurnMode::from_code(raw), None);
    }
}

#[test]
fn the_rudder_direction_and_the_reference_are_lookups() {
    for (raw, expected) in [
        (0u64, RudderDirection::NoOrder),
        (1, RudderDirection::ToStarboard),
        (2, RudderDirection::ToPort),
    ] {
        let mut p = filled();
        code(&mut p, CONTROL, "commandedRudderDirection", raw);
        assert_eq!(control(&p).commanded_rudder_direction, Some(expected));
    }
    let mut p = filled();
    code(&mut p, CONTROL, "commandedRudderDirection", 3);
    assert_eq!(control(&p).commanded_rudder_direction, None);
    for (raw, expected) in [
        (0u64, DirectionReference::True),
        (1, DirectionReference::Magnetic),
    ] {
        let mut p = filled();
        code(&mut p, CONTROL, "headingReference", raw);
        assert_eq!(control(&p).heading_reference, Some(expected));
    }
}

#[test]
fn a_reference_in_error_removes_the_three_directions_only() {
    let mut p = filled();
    code(&mut p, CONTROL, "headingReference", 2);
    let v = control(&p);
    assert_eq!(v.heading_reference, None);
    assert_eq!(v.heading_to_steer, None);
    assert_eq!(v.track, None);
    assert_eq!(v.vessel_heading, None);
    // Nothing else depends on the reference.
    assert_eq!(v.rudder_limit_exceeded, Some(true));
    assert_eq!(v.steering_mode, Some(SteeringMode::HeadingControl));
    assert!(near(radians(v.commanded_rudder_angle), -0.25));
    assert!(near(radians(v.rudder_limit), 0.5));
    assert!(near(radians(v.off_heading_limit), 0.25));
    assert!(near(v.radius_of_turn_order.unwrap(), -150.0));
    assert!(near(v.rate_of_turn_order.unwrap(), 0.015625));
    assert!(near(v.off_track_limit.unwrap(), 300.0));
    // An unknown reference keeps the directions: they are as sent, only the reference is missing.
    let mut p = filled();
    code(&mut p, CONTROL, "headingReference", 3);
    let v = control(&p);
    assert_eq!(v.heading_reference, None);
    assert!(near(radians(v.heading_to_steer), 3.75));
}

#[test]
fn angles_are_held_to_their_ranges() {
    // A heading is in [0, 2π).
    for id in ["headingToSteerCourse", "track", "vesselHeading"] {
        for (value, ok) in [
            (0.0, true),
            (TAU - 0.0001, true),
            (TAU, false),
            (6.5, false),
        ] {
            let mut p = filled();
            set(&mut p, CONTROL, id, value);
            let v = control(&p);
            let got = match id {
                "headingToSteerCourse" => v.heading_to_steer,
                "track" => v.track,
                _ => v.vessel_heading,
            };
            assert_eq!(got.is_some(), ok, "{id} {value}");
        }
    }
    // A limit is within half a turn.
    for id in ["rudderLimit", "offHeadingLimit"] {
        for (value, ok) in [
            (0.0, true),
            (PI - 0.0001, true),
            (PI + 0.0001, false),
            (6.0, false),
        ] {
            let mut p = filled();
            set(&mut p, CONTROL, id, value);
            let v = control(&p);
            let got = if id == "rudderLimit" {
                v.rudder_limit
            } else {
                v.off_heading_limit
            };
            assert_eq!(got.is_some(), ok, "{id} {value}");
        }
    }
    // The ordered rudder angle is within half a turn either way.
    for (value, ok) in [
        (-PI + 0.0001, true),
        (PI - 0.0001, true),
        (-PI - 0.0001, false),
    ] {
        let mut p = filled();
        set(&mut p, CONTROL, "commandedRudderAngle", value);
        assert_eq!(control(&p).commanded_rudder_angle.is_some(), ok, "{value}");
    }
}

#[test]
fn a_special_value_is_absent_in_every_field() {
    type Get = fn(&HeadingTrackControl) -> bool;
    let fields: [(&str, Get); 17] = [
        ("rudderLimitExceeded", |v| v.rudder_limit_exceeded.is_none()),
        ("offHeadingLimitExceeded", |v| {
            v.off_heading_limit_exceeded.is_none()
        }),
        ("offTrackLimitExceeded", |v| {
            v.off_track_limit_exceeded.is_none()
        }),
        ("override", |v| v.override_active.is_none()),
        ("steeringMode", |v| v.steering_mode.is_none()),
        ("turnMode", |v| v.turn_mode.is_none()),
        ("headingReference", |v| v.heading_reference.is_none()),
        ("commandedRudderDirection", |v| {
            v.commanded_rudder_direction.is_none()
        }),
        ("commandedRudderAngle", |v| {
            v.commanded_rudder_angle.is_none()
        }),
        ("headingToSteerCourse", |v| v.heading_to_steer.is_none()),
        ("track", |v| v.track.is_none()),
        ("rudderLimit", |v| v.rudder_limit.is_none()),
        ("offHeadingLimit", |v| v.off_heading_limit.is_none()),
        ("radiusOfTurnOrder", |v| v.radius_of_turn_order.is_none()),
        ("rateOfTurnOrder", |v| v.rate_of_turn_order.is_none()),
        ("offTrackLimit", |v| v.off_track_limit.is_none()),
        ("vesselHeading", |v| v.vessel_heading.is_none()),
    ];
    let mut tried = 0;
    for (id, absent) in fields {
        assert!(!absent(&control(&filled())), "{id}");
        for what in ["unknown", "out of range", "reserved"] {
            let mut p = filled();
            if !special(&mut p, id, what) {
                continue;
            }
            tried += 1;
            assert!(absent(&control(&p)), "{id} {what}");
        }
    }
    assert!(tried >= 20, "only {tried} special values were tried");
}

#[test]
fn a_short_payload_has_only_what_it_holds() {
    let p = filled();
    // Byte 0 holds the four yes-no fields, byte 1 the modes and the reference, byte 2 the rudder direction.
    assert_eq!(control(&p[..0]).rudder_limit_exceeded, None);
    assert!(control(&p[..1]).rudder_limit_exceeded.is_some());
    assert_eq!(control(&p[..1]).steering_mode, None);
    assert!(control(&p[..2]).steering_mode.is_some());
    assert_eq!(control(&p[..2]).commanded_rudder_direction, None);
    assert!(control(&p[..3]).commanded_rudder_direction.is_some());
    // Each 16-bit value is complete only with both bytes.
    let ends = [
        (5usize, 0usize),
        (7, 1),
        (9, 2),
        (11, 3),
        (13, 4),
        (15, 5),
        (17, 6),
        (19, 7),
        (21, 8),
    ];
    for (end, which) in ends {
        let cut = control(&p[..end - 1]);
        let whole = control(&p[..end]);
        let (a, b) = match which {
            0 => (
                cut.commanded_rudder_angle.is_none(),
                whole.commanded_rudder_angle.is_some(),
            ),
            1 => (
                cut.heading_to_steer.is_none(),
                whole.heading_to_steer.is_some(),
            ),
            2 => (cut.track.is_none(), whole.track.is_some()),
            3 => (cut.rudder_limit.is_none(), whole.rudder_limit.is_some()),
            4 => (
                cut.off_heading_limit.is_none(),
                whole.off_heading_limit.is_some(),
            ),
            5 => (
                cut.radius_of_turn_order.is_none(),
                whole.radius_of_turn_order.is_some(),
            ),
            6 => (
                cut.rate_of_turn_order.is_none(),
                whole.rate_of_turn_order.is_some(),
            ),
            7 => (
                cut.off_track_limit.is_none(),
                whole.off_track_limit.is_some(),
            ),
            _ => (cut.vessel_heading.is_none(), whole.vessel_heading.is_some()),
        };
        assert!(a && b, "{end}");
    }
}

#[test]
fn nothing_panics_on_any_length() {
    for len in 0..60 {
        for fill in [0x00u8, 0x55, 0xFF] {
            let _ = typed(CONTROL, &vec![fill; len]);
        }
    }
}
