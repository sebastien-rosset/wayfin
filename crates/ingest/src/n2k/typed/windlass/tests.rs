//! Tests for SPEC-0059. Payloads are built from the vendored layouts (`pgn::definitions`).

use super::*;
use crate::n2k::typed::tests::{blank, code, near, set, unknown};
use crate::n2k::typed::{Typed, typed};

const CONTROL: u32 = 128776;
const OPERATING: u32 = 128777;
const MONITORING: u32 = 128778;

fn windlass_control_of(p: &[u8]) -> WindlassControl {
    match typed(CONTROL, p) {
        Some(Typed::WindlassControl(v)) => v,
        other => panic!("{other:?}"),
    }
}

fn windlass_operating_of(p: &[u8]) -> WindlassOperatingStatus {
    match typed(OPERATING, p) {
        Some(Typed::WindlassOperatingStatus(v)) => v,
        other => panic!("{other:?}"),
    }
}

fn windlass_monitoring_of(p: &[u8]) -> WindlassMonitoringStatus {
    match typed(MONITORING, p) {
        Some(Typed::WindlassMonitoringStatus(v)) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_field_of_the_control_message_is_read() {
    let mut p = blank(8);
    code(&mut p, CONTROL, "sid", 7);
    code(&mut p, CONTROL, "windlassId", 2);
    code(&mut p, CONTROL, "windlassDirectionControl", 2);
    code(&mut p, CONTROL, "anchorDockingControl", 1);
    code(&mut p, CONTROL, "speedControlType", 2);
    code(&mut p, CONTROL, "speedControl", 60);
    code(&mut p, CONTROL, "powerEnable", 1);
    code(&mut p, CONTROL, "mechanicalLock", 0);
    code(&mut p, CONTROL, "deckAndAnchorWash", 1);
    code(&mut p, CONTROL, "anchorLight", 0);
    set(&mut p, CONTROL, "commandTimeout", 0.5);
    code(&mut p, CONTROL, "windlassControlEvents", 1);
    let v = windlass_control_of(&p);
    assert_eq!(v.sequence_id, Some(7));
    assert_eq!(v.windlass_id, Some(2));
    assert_eq!(v.direction, Some(WindlassDirection::Up));
    assert_eq!(v.anchor_docking_control, Some(true));
    assert_eq!(v.speed_type, Some(SpeedType::Proportional));
    assert_eq!(v.speed_control, Some(60));
    assert_eq!(v.power_enabled, Some(true));
    assert_eq!(v.mechanical_lock, Some(false));
    assert_eq!(v.deck_wash, Some(true));
    assert_eq!(v.anchor_light, Some(false));
    assert!(near(v.command_timeout.unwrap(), 0.5));
    let events = v.events.unwrap();
    assert_eq!(events.bits(), 1);
    assert_eq!(
        events.flags(),
        [WindlassControlEvent::AnotherDeviceControlling]
    );
}

#[test]
fn every_field_of_the_operating_message_is_read_in_si_units() {
    let mut p = blank(8);
    code(&mut p, OPERATING, "sid", 8);
    code(&mut p, OPERATING, "windlassId", 1);
    code(&mut p, OPERATING, "windlassDirectionControl", 1);
    code(&mut p, OPERATING, "windlassMotionStatus", 2);
    code(&mut p, OPERATING, "rodeTypeStatus", 1);
    set(&mut p, OPERATING, "rodeCounterValue", 42.5);
    set(&mut p, OPERATING, "windlassLineSpeed", 0.25);
    code(&mut p, OPERATING, "anchorDockingStatus", 1);
    code(&mut p, OPERATING, "windlassOperatingEvents", 0b10100);
    let v = windlass_operating_of(&p);
    assert_eq!(v.sequence_id, Some(8));
    assert_eq!(v.windlass_id, Some(1));
    assert_eq!(v.direction, Some(WindlassDirection::Down));
    assert_eq!(v.motion, Some(WindlassMotion::Retrieving));
    assert_eq!(v.rode_type, Some(RodeType::Rope));
    assert!(near(v.rode_length.unwrap(), 42.5));
    assert!(near(v.line_speed.unwrap(), 0.25));
    assert_eq!(v.docking, Some(DockingStatus::FullyDocked));
    let events = v.events.unwrap();
    assert_eq!(events.bits(), 0b10100);
    assert_eq!(
        events.flags(),
        [
            WindlassOperatingEvent::NoMotionDetected,
            WindlassOperatingEvent::EndOfRode
        ]
    );
    assert!(!events.contains(WindlassOperatingEvent::SystemError));
}

#[test]
fn every_field_of_the_monitoring_message_is_read_in_si_units() {
    let mut p = blank(8);
    code(&mut p, MONITORING, "sid", 9);
    code(&mut p, MONITORING, "windlassId", 3);
    code(&mut p, MONITORING, "windlassMonitoringEvents", 0b1010);
    set(&mut p, MONITORING, "controllerVoltage", 12.4);
    set(&mut p, MONITORING, "motorCurrent", 85.0);
    set(&mut p, MONITORING, "totalMotorTime", 3600.0);
    let v = windlass_monitoring_of(&p);
    assert_eq!(v.sequence_id, Some(9));
    assert_eq!(v.windlass_id, Some(3));
    assert!(near(v.controller_voltage.unwrap(), 12.4));
    assert!(near(v.motor_current.unwrap(), 85.0));
    assert!(near(v.motor_time.unwrap(), 3600.0));
    let events = v.events.unwrap();
    assert_eq!(events.bits(), 0b1010);
    assert_eq!(
        events.flags(),
        [
            WindlassMonitoringEvent::OverCurrent,
            WindlassMonitoringEvent::ManufacturerDefined
        ]
    );
}

#[test]
fn every_code_of_the_database_has_a_value_and_no_other() {
    use WindlassDirection as D;
    assert_eq!(
        [0, 1, 2, 3].map(D::from_code),
        [Some(D::Off), Some(D::Down), Some(D::Up), None]
    );
    use WindlassMotion as M;
    assert_eq!(
        [0, 1, 2, 3].map(M::from_code),
        [
            Some(M::Stopped),
            Some(M::Deploying),
            Some(M::Retrieving),
            None
        ]
    );
    assert_eq!(
        [0, 1, 2].map(RodeType::from_code),
        [Some(RodeType::Chain), Some(RodeType::Rope), None]
    );
    use DockingStatus as S;
    assert_eq!(
        [0, 1, 2].map(S::from_code),
        [Some(S::NotDocked), Some(S::FullyDocked), None]
    );
    use SpeedType as T;
    assert_eq!(
        [0, 1, 2, 3].map(T::from_code),
        [Some(T::Single), Some(T::Dual), Some(T::Proportional), None]
    );
}

#[test]
fn unknown_and_missing_values_are_none_never_off_or_zero() {
    let mut p = blank(8);
    for id in [
        "sid",
        "windlassId",
        "windlassDirectionControl",
        "anchorDockingControl",
        "speedControlType",
        "powerEnable",
        "mechanicalLock",
        "deckAndAnchorWash",
        "anchorLight",
        "commandTimeout",
    ] {
        unknown(&mut p, CONTROL, id);
    }
    code(&mut p, CONTROL, "speedControl", 255);
    for v in [windlass_control_of(&p), windlass_control_of(&[])] {
        assert_eq!(v.sequence_id, None);
        assert_eq!(v.windlass_id, None);
        assert_eq!(v.direction, None);
        assert_eq!(v.anchor_docking_control, None);
        assert_eq!(v.speed_type, None);
        assert_eq!(v.speed_control, None);
        assert_eq!(v.power_enabled, None);
        assert_eq!(v.mechanical_lock, None);
        assert_eq!(v.deck_wash, None);
        assert_eq!(v.anchor_light, None);
        assert_eq!(v.command_timeout, None);
    }
    assert_eq!(windlass_control_of(&[]).events, None);

    let mut p = blank(8);
    for id in [
        "rodeCounterValue",
        "windlassLineSpeed",
        "anchorDockingStatus",
    ] {
        unknown(&mut p, OPERATING, id);
    }
    for v in [windlass_operating_of(&p), windlass_operating_of(&[])] {
        assert_eq!(v.rode_length, None);
        assert_eq!(v.line_speed, None);
        assert_eq!(v.docking, None);
    }
    assert_eq!(windlass_operating_of(&[]).events, None);

    let mut p = blank(8);
    for id in ["controllerVoltage", "motorCurrent", "totalMotorTime"] {
        unknown(&mut p, MONITORING, id);
    }
    for v in [windlass_monitoring_of(&p), windlass_monitoring_of(&[])] {
        assert_eq!(v.controller_voltage, None);
        assert_eq!(v.motor_current, None);
        assert_eq!(v.motor_time, None);
    }
    assert_eq!(windlass_monitoring_of(&[]).events, None);
}

#[test]
fn no_payload_panics() {
    for pgn in [CONTROL, OPERATING, MONITORING] {
        for len in 0..16 {
            for fill in [0x00, 0x55, 0x7f, 0xfe, 0xff] {
                assert!(typed(pgn, &vec![fill; len]).is_some() || len == 0);
            }
        }
    }
}

#[test]
fn a_clear_control_event_bit_is_not_reported() {
    for raw in [0, 2, 0b1110] {
        let mut p = blank(8);
        code(&mut p, CONTROL, "windlassControlEvents", raw);
        let events = windlass_control_of(&p).events.unwrap();
        assert_eq!(u64::from(events.bits()), raw);
        assert!(!events.contains(WindlassControlEvent::AnotherDeviceControlling));
        assert!(events.flags().is_empty());
    }
}
