//! Tests for SPEC-0038. Payloads are built from the vendored layouts (`pgn::definitions`), never from a
//! second copy of them.

use super::*;
use crate::n2k::typed::tests::hand_written;
use crate::n2k::typed::tests::{blank, code, info, near, set};
use crate::n2k::typed::{Typed, typed};
use crate::nmea0183::parse::Steer;
use core::f64::consts::{PI, TAU};

const RUDDER: u32 = 127245;
const TRANSMISSION: u32 = 127493;
const LOG: u32 = 128275;
const XTE: u32 = 129283;
const NAV: u32 = 129284;
const DIRECTION: u32 = 130577;

fn rudder(p: &[u8]) -> Rudder {
    match typed(RUDDER, p) {
        Some(Typed::Rudder(v)) => v,
        other => panic!("expected 127245, got {other:?}"),
    }
}

fn transmission(p: &[u8]) -> Transmission {
    match typed(TRANSMISSION, p) {
        Some(Typed::Transmission(v)) => v,
        other => panic!("expected 127493, got {other:?}"),
    }
}

fn log(p: &[u8]) -> DistanceLog {
    match typed(LOG, p) {
        Some(Typed::DistanceLog(v)) => v,
        other => panic!("expected 128275, got {other:?}"),
    }
}

fn xte(p: &[u8]) -> CrossTrackError {
    match typed(XTE, p) {
        Some(Typed::CrossTrackError(v)) => v,
        other => panic!("expected 129283, got {other:?}"),
    }
}

fn nav(p: &[u8]) -> NavigationData {
    match typed(NAV, p) {
        Some(Typed::NavigationData(v)) => v,
        other => panic!("expected 129284, got {other:?}"),
    }
}

fn direction(p: &[u8]) -> DirectionData {
    match typed(DIRECTION, p) {
        Some(Typed::DirectionData(v)) => v,
        other => panic!("expected 130577, got {other:?}"),
    }
}

/// Sets a field to the raw value the database gives for `what` ("unknown", "out of range" or
/// "reserved"); false when it gives none for that field.
fn special(payload: &mut [u8], pgn: u32, id: &str, what: &str) -> bool {
    let f = info(pgn, id);
    let raw = match what {
        "unknown" => f.unknown,
        "out of range" => f.out_of_range,
        _ => f.reserved,
    };
    match raw {
        Some(raw) => {
            code(payload, pgn, id, raw as u64);
            true
        }
        None => false,
    }
}

fn radians(a: Option<Angle>) -> Option<f64> {
    a.map(|a| a.radians())
}

fn filled_rudder() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, RUDDER, "instance", 1);
    code(&mut p, RUDDER, "directionOrder", 2);
    set(&mut p, RUDDER, "angleOrder", -0.35);
    set(&mut p, RUDDER, "position", 0.5);
    p
}

fn filled_transmission() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, TRANSMISSION, "instance", 1);
    code(&mut p, TRANSMISSION, "transmissionGear", 2);
    set(&mut p, TRANSMISSION, "oilPressure", 250_000.0);
    set(&mut p, TRANSMISSION, "oilTemperature", 340.5);
    code(&mut p, TRANSMISSION, "discreteStatus1", 0b101);
    p
}

fn filled_log() -> Vec<u8> {
    let mut p = blank(14);
    set(&mut p, LOG, "date", 20_000.0);
    set(&mut p, LOG, "time", 3_600.5);
    set(&mut p, LOG, "log", 123_456_789.0);
    set(&mut p, LOG, "tripLog", 12_345.0);
    p
}

fn filled_xte() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, XTE, "sid", 3);
    code(&mut p, XTE, "xteMode", 1);
    code(&mut p, XTE, "navigationTerminated", 1);
    set(&mut p, XTE, "xte", -12.34);
    p
}

fn filled_nav() -> Vec<u8> {
    let mut p = blank(34);
    code(&mut p, NAV, "sid", 5);
    set(&mut p, NAV, "distanceToWaypoint", 1_852.5);
    code(&mut p, NAV, "courseBearingReference", 1);
    code(&mut p, NAV, "perpendicularCrossed", 0);
    code(&mut p, NAV, "arrivalCircleEntered", 1);
    code(&mut p, NAV, "calculationType", 1);
    set(&mut p, NAV, "etaDate", 20_001.0);
    set(&mut p, NAV, "etaTime", 7_200.25);
    set(&mut p, NAV, "bearingOriginToDestinationWaypoint", 1.5);
    set(&mut p, NAV, "bearingPositionToDestinationWaypoint", 4.25);
    code(&mut p, NAV, "originWaypointNumber", 7);
    code(&mut p, NAV, "destinationWaypointNumber", 8);
    set(&mut p, NAV, "destinationLatitude", 37.6);
    set(&mut p, NAV, "destinationLongitude", -122.5);
    set(&mut p, NAV, "waypointClosingVelocity", -2.5);
    p
}

fn filled_direction() -> Vec<u8> {
    let mut p = blank(14);
    code(&mut p, DIRECTION, "dataMode", 3);
    code(&mut p, DIRECTION, "cogReference", 0);
    code(&mut p, DIRECTION, "sid", 6);
    set(&mut p, DIRECTION, "cog", 1.25);
    set(&mut p, DIRECTION, "sog", 3.5);
    set(&mut p, DIRECTION, "heading", 1.75);
    set(&mut p, DIRECTION, "speedThroughWater", 3.25);
    set(&mut p, DIRECTION, "set", 2.5);
    set(&mut p, DIRECTION, "drift", 0.75);
    p
}

// ---- criterion 1

#[test]
fn each_pgn_gives_its_own_variant() {
    assert!(matches!(typed(RUDDER, &[0; 8]), Some(Typed::Rudder(_))));
    assert!(matches!(
        typed(TRANSMISSION, &[0; 8]),
        Some(Typed::Transmission(_))
    ));
    assert!(matches!(typed(LOG, &[0; 14]), Some(Typed::DistanceLog(_))));
    assert!(matches!(
        typed(XTE, &[0; 8]),
        Some(Typed::CrossTrackError(_))
    ));
    assert!(matches!(
        typed(NAV, &[0; 34]),
        Some(Typed::NavigationData(_))
    ));
    assert!(matches!(
        typed(DIRECTION, &[0; 14]),
        Some(Typed::DirectionData(_))
    ));
    // The neighbours are not in the table. (129285 is typed since SPEC-0044, 130578 since SPEC-0048.)
    for pgn in [127244, 127246, 129045, 128274, 128276, 129282, 130579] {
        assert_eq!(hand_written(pgn, &[0; 34]), None, "{pgn}");
    }
}

// ---- criterion 2

#[test]
fn the_rudder_message() {
    let v = rudder(&filled_rudder());
    assert_eq!(v.instance, Some(1));
    assert_eq!(v.direction_order, Some(RudderDirection::ToPort));
    assert!(near(radians(v.angle_order).unwrap(), -0.35));
    assert!(near(radians(v.position).unwrap(), 0.5));
}

#[test]
fn every_rudder_direction_has_a_name_and_the_others_have_none() {
    let all = [
        RudderDirection::NoOrder,
        RudderDirection::ToStarboard,
        RudderDirection::ToPort,
    ];
    for (raw, expected) in all.into_iter().enumerate() {
        let mut p = filled_rudder();
        code(&mut p, RUDDER, "directionOrder", raw as u64);
        assert_eq!(rudder(&p).direction_order, Some(expected), "{raw}");
        assert_eq!(RudderDirection::from_code(raw as u64), Some(expected));
    }
    for raw in 3..8 {
        let mut p = filled_rudder();
        code(&mut p, RUDDER, "directionOrder", raw);
        assert_eq!(rudder(&p).direction_order, None, "{raw}");
        assert_eq!(RudderDirection::from_code(raw), None);
    }
}

#[test]
fn rudder_angles_are_within_half_a_turn() {
    // π itself is not a multiple of the step and rounds above, so the limits are a step either side.
    for (angle, kept) in [
        (PI - 0.0001, true),
        (-PI + 0.0001, true),
        (0.0, true),
        (PI + 0.0001, false),
        (3.2, false),
        (-3.2, false),
    ] {
        let mut p = filled_rudder();
        set(&mut p, RUDDER, "angleOrder", angle);
        set(&mut p, RUDDER, "position", angle);
        let v = rudder(&p);
        assert_eq!(v.angle_order.is_some(), kept, "{angle}");
        assert_eq!(v.position.is_some(), kept, "{angle}");
    }
}

// ---- criterion 3

#[test]
fn the_transmission_message() {
    let v = transmission(&filled_transmission());
    assert_eq!(v.instance, Some(1));
    assert_eq!(v.gear, Some(Gear::Reverse));
    assert!(near(v.oil_pressure.unwrap(), 250_000.0));
    assert!(near(v.oil_temperature.unwrap(), 340.5));
    let status = v.status.unwrap();
    assert_eq!(status.bits(), 0b101);
    assert_eq!(
        status.flags(),
        vec![
            TransmissionFlag::CheckTransmission,
            TransmissionFlag::LowOilPressure
        ]
    );
}

#[test]
fn every_gear_has_a_name_and_the_others_have_none() {
    let all = [Gear::Forward, Gear::Neutral, Gear::Reverse];
    for (raw, expected) in all.into_iter().enumerate() {
        let mut p = filled_transmission();
        code(&mut p, TRANSMISSION, "transmissionGear", raw as u64);
        assert_eq!(transmission(&p).gear, Some(expected), "{raw}");
        assert_eq!(Gear::from_code(raw as u64), Some(expected));
    }
    for raw in 3..4 {
        let mut p = filled_transmission();
        code(&mut p, TRANSMISSION, "transmissionGear", raw);
        assert_eq!(transmission(&p).gear, None, "{raw}");
        assert_eq!(Gear::from_code(raw), None);
    }
}

#[test]
fn each_transmission_flag_is_its_own_bit() {
    for flag in TransmissionFlag::ALL {
        let bit = flag as u8;
        let mut p = filled_transmission();
        code(&mut p, TRANSMISSION, "discreteStatus1", 1 << bit);
        let status = transmission(&p).status.unwrap();
        assert_eq!(status.bits(), 1 << bit);
        assert!(status.contains(flag));
        assert_eq!(status.flags(), vec![flag]);
        for other in TransmissionFlag::ALL {
            assert_eq!(status.contains(other), other == flag, "{bit}");
        }
    }
}

#[test]
fn the_flags_are_numbered_by_the_database() {
    assert_eq!(TransmissionFlag::CheckTransmission as u8, 0);
    assert_eq!(TransmissionFlag::OverTemperature as u8, 1);
    assert_eq!(TransmissionFlag::LowOilPressure as u8, 2);
    assert_eq!(TransmissionFlag::LowOilLevel as u8, 3);
    assert_eq!(TransmissionFlag::SailDrive as u8, 4);
}

#[test]
fn an_all_ones_status_is_kept_as_sent() {
    let mut p = filled_transmission();
    code(&mut p, TRANSMISSION, "discreteStatus1", 0xFF);
    let status = transmission(&p).status.unwrap();
    assert_eq!(status.bits(), 0xFF);
    assert_eq!(status.flags(), TransmissionFlag::ALL.to_vec());
    let mut p = filled_transmission();
    code(&mut p, TRANSMISSION, "discreteStatus1", 0);
    let status = transmission(&p).status.unwrap();
    assert_eq!(status.bits(), 0);
    assert!(status.flags().is_empty());
    // The three unnamed bits are kept in the bits and in no flag.
    let mut p = filled_transmission();
    code(&mut p, TRANSMISSION, "discreteStatus1", 0b1110_0000);
    let status = transmission(&p).status.unwrap();
    assert_eq!(status.bits(), 0b1110_0000);
    assert!(status.flags().is_empty());
}

// ---- criterion 4

#[test]
fn the_distance_log() {
    let v = log(&filled_log());
    assert_eq!(v.utc.days, Some(20_000));
    assert!(near(v.utc.seconds.unwrap(), 3_600.5));
    assert!(near(v.total.unwrap(), 123_456_789.0));
    assert!(near(v.trip.unwrap(), 12_345.0));
}

// ---- criterion 5

#[test]
fn the_cross_track_error_message() {
    let v = xte(&filled_xte());
    assert_eq!(v.sid, Some(3));
    assert_eq!(v.mode, Some(DataMode::DifferentialEnhanced));
    assert_eq!(v.navigation_terminated, Some(true));
    assert!(near(v.xte.unwrap(), -12.34));
    let mut p = filled_xte();
    set(&mut p, XTE, "xte", 12.34);
    assert!(near(xte(&p).xte.unwrap(), 12.34));
}

// ---- SPEC-0084

#[test]
fn the_side_of_a_cross_track_error() {
    let side = |metres: f64| {
        let mut p = filled_xte();
        set(&mut p, XTE, "xte", metres);
        let c = xte(&p).cross_track().expect("a known error");
        (c.distance, c.steer)
    };
    // Positive: right of the track, so steer left.
    let (distance, steer) = side(12.34);
    assert!(near(distance, 12.34));
    assert_eq!(steer, Some(Steer::Left));
    let (distance, steer) = side(-12.34);
    assert!(near(distance, 12.34));
    assert_eq!(steer, Some(Steer::Right));
    assert_eq!(side(0.0), (0.0, None));
    let p = blank(8);
    let mut unknown = xte(&p);
    unknown.xte = None;
    assert_eq!(unknown.cross_track(), None);
}

#[test]
fn every_data_mode_has_a_name_and_the_others_have_none() {
    let all = [
        DataMode::Autonomous,
        DataMode::DifferentialEnhanced,
        DataMode::Estimated,
        DataMode::Simulator,
        DataMode::Manual,
    ];
    for (raw, expected) in all.into_iter().enumerate() {
        let mut p = filled_xte();
        code(&mut p, XTE, "xteMode", raw as u64);
        assert_eq!(xte(&p).mode, Some(expected), "{raw}");
        let mut p = filled_direction();
        code(&mut p, DIRECTION, "dataMode", raw as u64);
        assert_eq!(direction(&p).mode, Some(expected), "{raw}");
        assert_eq!(DataMode::from_code(raw as u64), Some(expected));
    }
    for raw in 5..16 {
        let mut p = filled_xte();
        code(&mut p, XTE, "xteMode", raw);
        // Sent and not listed is told apart from none (SPEC-0138 R2); 15 is none.
        let mode = (raw != 15).then_some(DataMode::Unrecognised);
        assert_eq!(xte(&p).mode, mode, "{raw}");
        assert_eq!(DataMode::from_code(raw), None);
    }
}

#[test]
fn a_yes_no_is_a_bool_and_anything_else_is_absent() {
    for (raw, expected) in [(0u64, Some(false)), (1, Some(true)), (2, None), (3, None)] {
        let mut p = filled_xte();
        code(&mut p, XTE, "navigationTerminated", raw);
        assert_eq!(xte(&p).navigation_terminated, expected, "{raw}");
        let mut p = filled_nav();
        code(&mut p, NAV, "perpendicularCrossed", raw);
        code(&mut p, NAV, "arrivalCircleEntered", raw);
        let v = nav(&p);
        assert_eq!(v.perpendicular_crossed, expected, "{raw}");
        assert_eq!(v.arrival_circle_entered, expected, "{raw}");
    }
}

// ---- SPEC-0038, criterion 6

#[test]
fn the_navigation_data_message() {
    let v = nav(&filled_nav());
    assert_eq!(v.sid, Some(5));
    assert!(near(v.distance_to_waypoint.unwrap(), 1_852.5));
    assert_eq!(v.bearing_reference, Some(DirectionReference::Magnetic));
    assert_eq!(v.perpendicular_crossed, Some(false));
    assert_eq!(v.arrival_circle_entered, Some(true));
    assert_eq!(v.calculation, Some(BearingMode::Rhumbline));
    assert_eq!(v.eta.days, Some(20_001));
    assert!(near(v.eta.seconds.unwrap(), 7_200.25));
    assert!(near(radians(v.bearing_origin_to_destination).unwrap(), 1.5));
    assert!(near(
        radians(v.bearing_position_to_destination).unwrap(),
        4.25
    ));
    assert_eq!(v.origin_waypoint, Some(7));
    assert_eq!(v.destination_waypoint, Some(8));
    let destination = v.destination.unwrap();
    assert!((destination.latitude_degrees() - 37.6).abs() < 1e-9);
    assert!((destination.longitude_degrees() + 122.5).abs() < 1e-9);
    assert!(near(v.closing_velocity.unwrap(), -2.5));
}

#[test]
fn the_bearing_modes_have_names_and_the_others_have_none() {
    for (raw, expected) in [
        (0u64, Some(BearingMode::GreatCircle)),
        (1, Some(BearingMode::Rhumbline)),
        (2, None),
    ] {
        let mut p = filled_nav();
        code(&mut p, NAV, "calculationType", raw);
        assert_eq!(nav(&p).calculation, expected, "{raw}");
        assert_eq!(BearingMode::from_code(raw), expected);
    }
}

#[test]
fn an_error_reference_removes_the_bearings_and_nothing_else() {
    let mut p = filled_nav();
    code(&mut p, NAV, "courseBearingReference", 2);
    let v = nav(&p);
    assert_eq!(v.bearing_reference, None);
    assert_eq!(v.bearing_origin_to_destination, None);
    assert_eq!(v.bearing_position_to_destination, None);
    assert!(near(v.distance_to_waypoint.unwrap(), 1_852.5));
    assert_eq!(v.destination_waypoint, Some(8));
    assert!(v.destination.is_some());
    assert!(v.closing_velocity.is_some());
}

#[test]
fn an_unknown_reference_keeps_the_bearings() {
    let mut p = filled_nav();
    code(&mut p, NAV, "courseBearingReference", 3);
    let v = nav(&p);
    assert_eq!(v.bearing_reference, None);
    assert!(near(radians(v.bearing_origin_to_destination).unwrap(), 1.5));
    assert!(near(
        radians(v.bearing_position_to_destination).unwrap(),
        4.25
    ));
}

#[test]
fn a_bearing_stops_below_a_full_turn() {
    for (angle, kept) in [
        (0.0, true),
        (TAU - 0.0001, true),
        (TAU + 0.0001, false),
        (6.5, false),
    ] {
        let mut p = filled_nav();
        set(&mut p, NAV, "bearingOriginToDestinationWaypoint", angle);
        set(&mut p, NAV, "bearingPositionToDestinationWaypoint", angle);
        let v = nav(&p);
        assert_eq!(v.bearing_origin_to_destination.is_some(), kept, "{angle}");
        assert_eq!(v.bearing_position_to_destination.is_some(), kept, "{angle}");
    }
}

#[test]
fn the_destination_is_refused_when_a_coordinate_is_out_of_range() {
    for (lat, lon, ok) in [
        (90.0, 180.0, true),
        (-90.0, -180.0, true),
        (90.5, 10.0, false),
        (10.0, -180.5, false),
    ] {
        let mut p = filled_nav();
        set(&mut p, NAV, "destinationLatitude", lat);
        set(&mut p, NAV, "destinationLongitude", lon);
        assert_eq!(nav(&p).destination.is_some(), ok, "{lat} {lon}");
    }
    // One coordinate unknown: no position, the other values stay.
    let mut p = filled_nav();
    assert!(special(&mut p, NAV, "destinationLatitude", "unknown"));
    let v = nav(&p);
    assert_eq!(v.destination, None);
    assert_eq!(v.destination_waypoint, Some(8));
}

#[test]
fn waypoint_numbers_are_the_numbers_as_sent() {
    let mut p = filled_nav();
    code(&mut p, NAV, "originWaypointNumber", 0);
    code(&mut p, NAV, "destinationWaypointNumber", 4_000_000_000);
    let v = nav(&p);
    assert_eq!(v.origin_waypoint, Some(0));
    assert_eq!(v.destination_waypoint, Some(4_000_000_000));
}

// ---- criterion 7

#[test]
fn the_direction_data_message() {
    let v = direction(&filled_direction());
    assert_eq!(v.mode, Some(DataMode::Simulator));
    assert_eq!(v.cog_reference, Some(DirectionReference::True));
    assert_eq!(v.sid, Some(6));
    assert!(near(radians(v.cog).unwrap(), 1.25));
    assert!(near(v.sog.unwrap(), 3.5));
    assert!(near(radians(v.heading).unwrap(), 1.75));
    assert!(near(v.speed_through_water.unwrap(), 3.25));
    assert!(near(radians(v.set).unwrap(), 2.5));
    assert!(near(v.drift.unwrap(), 0.75));
}

#[test]
fn an_error_reference_removes_the_course_and_nothing_else() {
    let mut p = filled_direction();
    code(&mut p, DIRECTION, "cogReference", 2);
    let v = direction(&p);
    assert_eq!(v.cog_reference, None);
    assert_eq!(v.cog, None);
    assert!(v.sog.is_some() && v.heading.is_some() && v.set.is_some());
    assert!(v.speed_through_water.is_some() && v.drift.is_some());
    // An unknown reference keeps the course.
    let mut p = filled_direction();
    code(&mut p, DIRECTION, "cogReference", 3);
    let v = direction(&p);
    assert_eq!(v.cog_reference, None);
    assert!(near(radians(v.cog).unwrap(), 1.25));
}

#[test]
fn the_angles_of_the_direction_data_stop_below_a_full_turn() {
    for (angle, kept) in [
        (0.0, true),
        (TAU - 0.0001, true),
        (TAU + 0.0001, false),
        (6.5, false),
    ] {
        let mut p = filled_direction();
        set(&mut p, DIRECTION, "cog", angle);
        set(&mut p, DIRECTION, "heading", angle);
        set(&mut p, DIRECTION, "set", angle);
        let v = direction(&p);
        assert_eq!(v.cog.is_some(), kept, "{angle}");
        assert_eq!(v.heading.is_some(), kept, "{angle}");
        assert_eq!(v.set.is_some(), kept, "{angle}");
    }
}

// ---- criterion 8

/// Whether the value of `id` in the decoded message is absent.
fn absent(t: &Typed, id: &str) -> bool {
    match t {
        Typed::Rudder(v) => match id {
            "instance" => v.instance.is_none(),
            "directionOrder" => v.direction_order.is_none(),
            "angleOrder" => v.angle_order.is_none(),
            _ => v.position.is_none(),
        },
        Typed::Transmission(v) => match id {
            "instance" => v.instance.is_none(),
            "transmissionGear" => v.gear.is_none(),
            "oilPressure" => v.oil_pressure.is_none(),
            _ => v.oil_temperature.is_none(),
        },
        Typed::DistanceLog(v) => match id {
            "date" => v.utc.days.is_none(),
            "time" => v.utc.seconds.is_none(),
            "log" => v.total.is_none(),
            _ => v.trip.is_none(),
        },
        Typed::CrossTrackError(v) => match id {
            "sid" => v.sid.is_none(),
            "xteMode" => v.mode.is_none(),
            "navigationTerminated" => v.navigation_terminated.is_none(),
            _ => v.xte.is_none(),
        },
        Typed::NavigationData(v) => match id {
            "sid" => v.sid.is_none(),
            "distanceToWaypoint" => v.distance_to_waypoint.is_none(),
            "courseBearingReference" => v.bearing_reference.is_none(),
            "perpendicularCrossed" => v.perpendicular_crossed.is_none(),
            "arrivalCircleEntered" => v.arrival_circle_entered.is_none(),
            "calculationType" => v.calculation.is_none(),
            "etaTime" => v.eta.seconds.is_none(),
            "etaDate" => v.eta.days.is_none(),
            "bearingOriginToDestinationWaypoint" => v.bearing_origin_to_destination.is_none(),
            "bearingPositionToDestinationWaypoint" => v.bearing_position_to_destination.is_none(),
            "originWaypointNumber" => v.origin_waypoint.is_none(),
            "destinationWaypointNumber" => v.destination_waypoint.is_none(),
            "destinationLatitude" | "destinationLongitude" => v.destination.is_none(),
            _ => v.closing_velocity.is_none(),
        },
        Typed::DirectionData(v) => match id {
            "dataMode" => v.mode.is_none(),
            "cogReference" => v.cog_reference.is_none(),
            "sid" => v.sid.is_none(),
            "cog" => v.cog.is_none(),
            "sog" => v.sog.is_none(),
            "heading" => v.heading.is_none(),
            "speedThroughWater" => v.speed_through_water.is_none(),
            "set" => v.set.is_none(),
            _ => v.drift.is_none(),
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_special_value_is_absent_in_every_field() {
    let cases: [(u32, Vec<u8>, &[&str]); 6] = [
        (
            RUDDER,
            filled_rudder(),
            &["instance", "directionOrder", "angleOrder", "position"],
        ),
        (
            TRANSMISSION,
            filled_transmission(),
            &[
                "instance",
                "transmissionGear",
                "oilPressure",
                "oilTemperature",
            ],
        ),
        (LOG, filled_log(), &["date", "time", "log", "tripLog"]),
        (
            XTE,
            filled_xte(),
            &["sid", "xteMode", "navigationTerminated", "xte"],
        ),
        (
            NAV,
            filled_nav(),
            &[
                "sid",
                "distanceToWaypoint",
                "courseBearingReference",
                "perpendicularCrossed",
                "arrivalCircleEntered",
                "calculationType",
                "etaTime",
                "etaDate",
                "bearingOriginToDestinationWaypoint",
                "bearingPositionToDestinationWaypoint",
                "originWaypointNumber",
                "destinationWaypointNumber",
                "destinationLatitude",
                "destinationLongitude",
                "waypointClosingVelocity",
            ],
        ),
        (
            DIRECTION,
            filled_direction(),
            &[
                "dataMode",
                "cogReference",
                "sid",
                "cog",
                "sog",
                "heading",
                "speedThroughWater",
                "set",
                "drift",
            ],
        ),
    ];
    let mut tried = 0;
    for (pgn, filled, ids) in cases {
        for id in ids {
            // The filled message has the field; the field is present before it is spoiled.
            assert!(!absent(&typed(pgn, &filled).unwrap(), id), "{pgn} {id}");
            for what in ["unknown", "out of range", "reserved"] {
                let mut p = filled.clone();
                if !special(&mut p, pgn, id, what) {
                    continue;
                }
                tried += 1;
                let read = typed(pgn, &p).unwrap();
                // An XTE mode that was sent is told apart from none (SPEC-0138 R2).
                if id == &"xteMode" && what != "unknown" {
                    let mode = match &read {
                        Typed::CrossTrackError(v) => v.mode,
                        other => panic!("{other:?}"),
                    };
                    assert_eq!(mode, Some(DataMode::Unrecognised), "{what}");
                    continue;
                }
                assert!(absent(&read, id), "{pgn} {id} {what}");
            }
        }
    }
    assert!(tried >= 60, "only {tried} special values were tried");
}

#[test]
fn a_short_payload_has_only_what_it_holds() {
    // 128275: the date is bytes 0 and 1, the time bytes 2 to 5, the log 6 to 9 and the trip 10 to 13.
    let p = filled_log();
    assert_eq!(log(&p[..1]).utc.days, None);
    assert_eq!(log(&p[..2]).utc.days, Some(20_000));
    assert_eq!(log(&p[..5]).utc.seconds, None);
    assert!(log(&p[..6]).utc.seconds.is_some());
    assert_eq!(log(&p[..9]).total, None);
    assert!(log(&p[..10]).total.is_some());
    assert_eq!(log(&p[..13]).trip, None);
    assert!(log(&p[..14]).trip.is_some());
    // 127493: the status is byte 6.
    let p = filled_transmission();
    assert_eq!(transmission(&p[..6]).status, None);
    assert!(transmission(&p[..7]).status.is_some());
    assert_eq!(transmission(&[]).gear, None);
    // 129283: the error is bytes 2 to 5.
    let p = filled_xte();
    assert_eq!(xte(&p[..5]).xte, None);
    assert!(xte(&p[..6]).xte.is_some());
}

#[test]
fn nothing_panics_on_any_length_of_any_number() {
    for pgn in [RUDDER, TRANSMISSION, LOG, XTE, NAV, DIRECTION] {
        for len in 0..80 {
            for fill in [0x00u8, 0x55, 0xFF] {
                let _ = typed(pgn, &vec![fill; len]);
            }
        }
    }
}

// --- SPEC-0097: trim tabs -------------------------------------------------------------------------

const SMALL_CRAFT: u32 = 130576;

fn tabs(p: &[u8]) -> SmallCraftStatus {
    match typed(SMALL_CRAFT, p) {
        Some(Typed::SmallCraftStatus(v)) => v,
        other => panic!("expected 130576, got {other:?}"),
    }
}

#[test]
fn each_trim_tab_is_a_signed_ratio() {
    // 40 % and -7 %.
    let v = tabs(&[40, 0xF9, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
    assert_eq!(
        (v.port_trim_tab, v.starboard_trim_tab),
        (Some(0.4), Some(-0.07))
    );
}

#[test]
fn a_trim_tab_that_is_not_known_is_absent() {
    for raw in [127, 126, 125] {
        let v = tabs(&[raw, raw, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
        assert_eq!(
            (v.port_trim_tab, v.starboard_trim_tab),
            (None, None),
            "{raw}"
        );
    }
    assert_eq!(tabs(&[]).port_trim_tab, None);
    assert_eq!(tabs(&[3]).starboard_trim_tab, None);
}
