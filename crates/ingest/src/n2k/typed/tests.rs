//! Tests for SPEC-0028. Payloads are built from the vendored layouts (`pgn::definitions`), never from a
//! second copy of them.

use super::*;
use crate::n2k::pgn::{FieldInfo, definitions};
use core::f64::consts::{PI, TAU};

pub(super) fn info(pgn: u32, id: &str) -> &'static FieldInfo {
    definitions(pgn)[0]
        .fields
        .iter()
        .find(|f| f.id == id)
        .unwrap_or_else(|| panic!("{pgn} has no field {id}"))
}

pub(super) fn write(payload: &mut [u8], offset: usize, bits: usize, value: u64) {
    for i in 0..bits {
        let at = offset + i;
        if (value >> i) & 1 == 1 {
            payload[at / 8] |= 1 << (at % 8);
        } else {
            payload[at / 8] &= !(1 << (at % 8));
        }
    }
}

/// Sets a field to a physical value in the database's unit (degrees for 129025).
pub(super) fn set(payload: &mut [u8], pgn: u32, id: &str, value: f64) {
    let f = info(pgn, id);
    let raw = ((value - f.offset) / f.resolution).round() as i64;
    let mask = if f.bit_length == 64 {
        u64::MAX
    } else {
        (1u64 << f.bit_length) - 1
    };
    write(
        payload,
        usize::from(f.bit_offset),
        usize::from(f.bit_length),
        (raw as u64) & mask,
    );
}

/// Sets a field to a raw code.
pub(super) fn code(payload: &mut [u8], pgn: u32, id: &str, raw: u64) {
    let f = info(pgn, id);
    write(
        payload,
        usize::from(f.bit_offset),
        usize::from(f.bit_length),
        raw,
    );
}

/// Sets a field to the database's unknown value.
pub(super) fn unknown(payload: &mut [u8], pgn: u32, id: &str) {
    let f = info(pgn, id);
    let raw = f.unknown.expect("the field has an unknown value");
    let mask = if f.bit_length == 64 {
        u64::MAX
    } else {
        (1u64 << f.bit_length) - 1
    };
    write(
        payload,
        usize::from(f.bit_offset),
        usize::from(f.bit_length),
        (raw as u64) & mask,
    );
}

pub(super) fn blank(len: usize) -> Vec<u8> {
    vec![0; len]
}

pub(super) fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn radians(a: Option<Angle>) -> Option<f64> {
    a.map(|a| a.radians())
}

/// What a hand-written decoder makes of a payload; a generated message (SPEC-0128) is none of theirs.
pub(super) fn hand_written(pgn: u32, payload: &[u8]) -> Option<Typed> {
    typed(pgn, payload).filter(|t| !matches!(t, Typed::Message(_)))
}

// ---- criterion 1

#[test]
fn a_number_outside_the_table_is_not_typed() {
    assert_eq!(hand_written(1, &[0; 8]), None);
    assert_eq!(hand_written(129045, &[0; 8]), None);
    assert_eq!(hand_written(129541, &[0; 43]), None);
    assert_eq!(typed(u32::MAX, &[]), None);
}

#[test]
fn each_pgn_gives_its_own_variant() {
    assert!(matches!(
        typed(129025, &[0; 8]),
        Some(Typed::PositionRapid(_))
    ));
    assert!(matches!(typed(129026, &[0; 8]), Some(Typed::CogSog(_))));
    assert!(matches!(typed(127250, &[0; 8]), Some(Typed::Heading(_))));
    assert!(matches!(typed(127251, &[0; 8]), Some(Typed::RateOfTurn(_))));
    assert!(matches!(typed(127257, &[0; 8]), Some(Typed::Attitude(_))));
    assert!(matches!(
        typed(127258, &[0; 8]),
        Some(Typed::MagneticVariation(_))
    ));
    assert!(matches!(typed(128259, &[0; 8]), Some(Typed::Speed(_))));
    assert!(matches!(typed(128267, &[0; 8]), Some(Typed::WaterDepth(_))));
    assert!(matches!(typed(130306, &[0; 8]), Some(Typed::Wind(_))));
}

// ---- 129025

fn position(lat: f64, lon: f64) -> Option<Position> {
    let mut p = blank(8);
    set(&mut p, 129025, "latitude", lat);
    set(&mut p, 129025, "longitude", lon);
    let Some(Typed::PositionRapid(v)) = typed(129025, &p) else {
        panic!()
    };
    v.position
}

#[test]
fn a_position_has_both_coordinates() {
    let p = position(37.6, -122.5).unwrap();
    assert!((p.latitude_degrees() - 37.6).abs() < 1e-6);
    assert!((p.longitude_degrees() + 122.5).abs() < 1e-6);
}

#[test]
fn a_position_half_known_is_not_a_position() {
    for missing in ["latitude", "longitude"] {
        let mut p = blank(8);
        set(&mut p, 129025, "latitude", 10.0);
        set(&mut p, 129025, "longitude", 20.0);
        unknown(&mut p, 129025, missing);
        let Some(Typed::PositionRapid(v)) = typed(129025, &p) else {
            panic!()
        };
        assert_eq!(v.position, None, "{missing} unknown");
    }
    assert_eq!(
        typed(129025, &[]),
        Some(Typed::PositionRapid(PositionRapid { position: None }))
    );
}

#[test]
fn a_position_out_of_range_is_absent_and_the_edges_are_accepted() {
    assert!(position(90.0, 180.0).is_some());
    assert!(position(-90.0, -180.0).is_some());
    assert_eq!(position(90.000001, 0.0), None);
    assert_eq!(position(-90.000001, 0.0), None);
    assert_eq!(position(0.0, 180.000001), None);
    assert_eq!(position(0.0, -180.000001), None);
}

// ---- 129026

fn cog_sog(reference: u64, course: f64, speed: f64) -> CogSog {
    let mut p = blank(8);
    code(&mut p, 129026, "cogReference", reference);
    set(&mut p, 129026, "cog", course);
    set(&mut p, 129026, "sog", speed);
    let Some(Typed::CogSog(v)) = typed(129026, &p) else {
        panic!()
    };
    v
}

#[test]
fn course_and_speed_over_ground() {
    let v = cog_sog(0, 1.0, 5.5);
    assert_eq!(v.reference, Some(DirectionReference::True));
    assert!(near(radians(v.course).unwrap(), 1.0));
    assert!(near(v.speed.unwrap(), 5.5));
    assert_eq!(
        cog_sog(1, 1.0, 5.5).reference,
        Some(DirectionReference::Magnetic)
    );
}

#[test]
fn an_error_reference_removes_the_course_and_an_unknown_one_only_the_reference() {
    let v = cog_sog(2, 1.0, 5.5);
    assert_eq!((v.reference, v.course), (None, None));
    assert!(near(v.speed.unwrap(), 5.5));
    let v = cog_sog(3, 1.0, 5.5);
    assert_eq!(v.reference, None);
    assert!(near(radians(v.course).unwrap(), 1.0));
}

#[test]
fn a_course_must_be_below_a_full_turn() {
    assert!(cog_sog(0, TAU - 1e-4, 0.0).course.is_some());
    assert_eq!(cog_sog(0, TAU + 5e-5, 0.0).course, None);
    assert!(cog_sog(0, 0.0, 0.0).course.is_some());
}

#[test]
fn unknown_course_and_speed_are_absent() {
    let mut p = blank(8);
    unknown(&mut p, 129026, "cog");
    unknown(&mut p, 129026, "sog");
    let Some(Typed::CogSog(v)) = typed(129026, &p) else {
        panic!()
    };
    assert_eq!((v.course, v.speed), (None, None));
}

// ---- 127250

fn heading(reference: u64) -> Heading {
    let mut p = blank(8);
    set(&mut p, 127250, "heading", 1.0);
    set(&mut p, 127250, "deviation", -0.1);
    set(&mut p, 127250, "variation", 0.05);
    code(&mut p, 127250, "reference", reference);
    let Some(Typed::Heading(v)) = typed(127250, &p) else {
        panic!()
    };
    v
}

#[test]
fn a_heading_with_its_deviation_and_variation() {
    let v = heading(1);
    assert_eq!(v.reference, Some(DirectionReference::Magnetic));
    assert!(near(radians(v.heading).unwrap(), 1.0));
    assert!(near(radians(v.deviation).unwrap(), -0.1));
    assert!(near(radians(v.variation).unwrap(), 0.05));
    assert_eq!(heading(0).reference, Some(DirectionReference::True));
}

#[test]
fn an_error_reference_removes_every_angle_of_a_heading() {
    let v = heading(2);
    assert_eq!(
        v,
        Heading {
            heading: None,
            deviation: None,
            variation: None,
            reference: None
        }
    );
    assert_eq!(heading(3).reference, None);
    assert!(heading(3).heading.is_some());
}

#[test]
fn signed_angles_must_be_within_half_a_turn() {
    let mut p = blank(8);
    set(&mut p, 127250, "deviation", PI - 1e-4);
    set(&mut p, 127250, "variation", -(PI - 1e-4));
    let Some(Typed::Heading(v)) = typed(127250, &p) else {
        panic!()
    };
    assert!(v.deviation.is_some() && v.variation.is_some());
    set(&mut p, 127250, "deviation", PI + 1e-4);
    set(&mut p, 127250, "variation", -(PI + 1e-4));
    let Some(Typed::Heading(v)) = typed(127250, &p) else {
        panic!()
    };
    assert_eq!((v.deviation, v.variation), (None, None));
}

#[test]
fn an_unknown_deviation_is_absent_and_a_short_payload_has_only_what_it_holds() {
    let mut p = blank(8);
    set(&mut p, 127250, "heading", 2.0);
    unknown(&mut p, 127250, "deviation");
    let Some(Typed::Heading(v)) = typed(127250, &p[..4]) else {
        panic!()
    };
    assert!(near(radians(v.heading).unwrap(), 2.0));
    assert_eq!((v.deviation, v.variation, v.reference), (None, None, None));
}

// ---- 127251, 127257, 127258

#[test]
fn a_rate_of_turn_is_signed_and_in_radians_per_second() {
    for rate in [0.01, -0.5] {
        let mut p = blank(8);
        set(&mut p, 127251, "rate", rate);
        let Some(Typed::RateOfTurn(v)) = typed(127251, &p) else {
            panic!()
        };
        assert!((v.rate.unwrap() - rate).abs() < 1e-7);
    }
    let mut p = blank(8);
    unknown(&mut p, 127251, "rate");
    assert_eq!(
        typed(127251, &p),
        Some(Typed::RateOfTurn(RateOfTurn { rate: None }))
    );
}

fn attitude(yaw: f64, pitch: f64, roll: f64) -> Attitude {
    let mut p = blank(8);
    set(&mut p, 127257, "yaw", yaw);
    set(&mut p, 127257, "pitch", pitch);
    set(&mut p, 127257, "roll", roll);
    let Some(Typed::Attitude(v)) = typed(127257, &p) else {
        panic!()
    };
    v
}

#[test]
fn an_attitude_has_three_signed_angles() {
    let v = attitude(0.5, -0.1, 0.25);
    assert!(near(radians(v.yaw).unwrap(), 0.5));
    assert!(near(radians(v.pitch).unwrap(), -0.1));
    assert!(near(radians(v.roll).unwrap(), 0.25));
}

#[test]
fn each_attitude_angle_is_checked_on_its_own() {
    let v = attitude(3.2, 0.0, 0.0);
    assert_eq!(v.yaw, None);
    assert!(v.pitch.is_some() && v.roll.is_some());
    let v = attitude(0.0, -3.2, 0.0);
    assert_eq!(v.pitch, None);
    assert!(v.yaw.is_some() && v.roll.is_some());
    let v = attitude(0.0, 0.0, 3.2);
    assert_eq!(v.roll, None);
    assert!(v.yaw.is_some() && v.pitch.is_some());
}

#[test]
fn a_magnetic_variation_keeps_its_source_code() {
    let mut p = blank(8);
    code(&mut p, 127258, "source", 8);
    set(&mut p, 127258, "variation", -0.2);
    let Some(Typed::MagneticVariation(v)) = typed(127258, &p) else {
        panic!()
    };
    assert_eq!(v.source, Some(8));
    assert!(near(radians(v.variation).unwrap(), -0.2));
    unknown(&mut p, 127258, "variation");
    let Some(Typed::MagneticVariation(v)) = typed(127258, &p) else {
        panic!()
    };
    assert_eq!(v.variation, None);
}

#[test]
fn a_magnetic_variation_beyond_half_a_turn_is_absent() {
    let mut p = blank(8);
    set(&mut p, 127258, "variation", 3.2);
    let Some(Typed::MagneticVariation(v)) = typed(127258, &p) else {
        panic!()
    };
    assert_eq!(v.variation, None);
}

// ---- 128259, 128267

#[test]
fn speed_through_water_and_over_ground_with_the_way_it_is_measured() {
    let kinds = [
        (0, WaterSpeedType::PaddleWheel),
        (1, WaterSpeedType::PitotTube),
        (2, WaterSpeedType::Doppler),
        (3, WaterSpeedType::Correlation),
        (4, WaterSpeedType::ElectroMagnetic),
    ];
    for (raw, kind) in kinds {
        let mut p = blank(8);
        set(&mut p, 128259, "speedWaterReferenced", 3.5);
        set(&mut p, 128259, "speedGroundReferenced", 4.0);
        code(&mut p, 128259, "speedWaterReferencedType", raw);
        let Some(Typed::Speed(v)) = typed(128259, &p) else {
            panic!()
        };
        assert!(near(v.through_water.unwrap(), 3.5));
        assert!(near(v.over_ground.unwrap(), 4.0));
        assert_eq!(v.water_speed_type, Some(kind));
    }
    for raw in [5, 100, 255] {
        let mut p = blank(8);
        code(&mut p, 128259, "speedWaterReferencedType", raw);
        let Some(Typed::Speed(v)) = typed(128259, &p) else {
            panic!()
        };
        assert_eq!(v.water_speed_type, None, "code {raw}");
    }
}

#[test]
fn an_unknown_speed_is_absent_on_its_own() {
    let mut p = blank(8);
    set(&mut p, 128259, "speedGroundReferenced", 4.0);
    unknown(&mut p, 128259, "speedWaterReferenced");
    let Some(Typed::Speed(v)) = typed(128259, &p) else {
        panic!()
    };
    assert_eq!(v.through_water, None);
    assert!(near(v.over_ground.unwrap(), 4.0));
}

#[test]
fn a_depth_has_an_offset_and_a_range() {
    let mut p = blank(8);
    set(&mut p, 128267, "depth", 12.34);
    set(&mut p, 128267, "offset", -0.5);
    set(&mut p, 128267, "range", 100.0);
    let Some(Typed::WaterDepth(v)) = typed(128267, &p) else {
        panic!()
    };
    assert!(near(v.depth.unwrap(), 12.34));
    assert!(near(v.offset.unwrap(), -0.5));
    assert!(near(v.range.unwrap(), 100.0));
}

#[test]
fn an_unknown_depth_is_absent_whatever_the_rest_says() {
    let mut p = blank(8);
    set(&mut p, 128267, "offset", 0.3);
    unknown(&mut p, 128267, "depth");
    unknown(&mut p, 128267, "range");
    let Some(Typed::WaterDepth(v)) = typed(128267, &p) else {
        panic!()
    };
    assert_eq!((v.depth, v.range), (None, None));
    assert!(near(v.offset.unwrap(), 0.3));
}

// ---- 130306

fn wind(reference: u64, angle: f64) -> Wind {
    let mut p = blank(8);
    set(&mut p, 130306, "windSpeed", 5.15);
    set(&mut p, 130306, "windAngle", angle);
    code(&mut p, 130306, "reference", reference);
    let Some(Typed::Wind(v)) = typed(130306, &p) else {
        panic!()
    };
    v
}

#[test]
fn a_wind_has_speed_angle_and_reference() {
    let kinds = [
        (0, WindReference::TrueNorth),
        (1, WindReference::MagneticNorth),
        (2, WindReference::Apparent),
        (3, WindReference::TrueBoat),
        (4, WindReference::TrueWater),
    ];
    for (raw, kind) in kinds {
        let v = wind(raw, 1.2345);
        assert_eq!(v.reference, Some(kind));
        assert!(near(v.speed.unwrap(), 5.15));
        assert!(near(radians(v.angle).unwrap(), 1.2345));
    }
}

#[test]
fn a_wind_angle_without_a_known_reference_is_absent_and_the_speed_stays() {
    for raw in [5, 6, 7] {
        let v = wind(raw, 1.0);
        assert_eq!((v.reference, v.angle), (None, None), "code {raw}");
        assert!(near(v.speed.unwrap(), 5.15));
    }
}

#[test]
fn a_wind_angle_must_be_below_a_full_turn() {
    assert!(wind(2, TAU - 1e-4).angle.is_some());
    assert_eq!(wind(2, TAU + 5e-5).angle, None);
}

#[test]
fn an_unknown_wind_speed_is_absent() {
    let mut p = blank(8);
    unknown(&mut p, 130306, "windSpeed");
    let Some(Typed::Wind(v)) = typed(130306, &p) else {
        panic!()
    };
    assert_eq!(v.speed, None);
}

#[test]
fn an_empty_payload_gives_absent_values_and_no_panic() {
    assert_eq!(
        typed(130306, &[]),
        Some(Typed::Wind(Wind {
            speed: None,
            angle: None,
            reference: None
        }))
    );
    assert_eq!(
        typed(128267, &[]),
        Some(Typed::WaterDepth(WaterDepth {
            depth: None,
            offset: None,
            range: None
        }))
    );
}

// ---- criterion 15

#[test]
fn every_float_is_finite_and_in_range_for_odd_payloads() {
    let pgns = [
        129025, 129026, 127250, 127251, 127257, 127258, 128259, 128267, 130306,
    ];
    for pgn in pgns {
        for len in 0..=12 {
            for byte in [0x00u8, 0xFF, 0xA5, 0x7F, 0x80, 0xFE, 0xFD] {
                let payload = vec![byte; len];
                let Some(t) = typed(pgn, &payload) else {
                    panic!("{pgn} is not typed")
                };
                for a in angles(&t) {
                    assert!(a.is_finite() && (-PI..=2.0 * PI).contains(&a), "{pgn} {a}");
                }
            }
        }
    }
}

fn angles(t: &Typed) -> Vec<f64> {
    let list: Vec<Option<Angle>> = match t {
        Typed::CogSog(v) => vec![v.course],
        Typed::Heading(v) => vec![v.heading, v.deviation, v.variation],
        Typed::Attitude(v) => vec![v.yaw, v.pitch, v.roll],
        Typed::MagneticVariation(v) => vec![v.variation],
        Typed::Wind(v) => vec![v.angle],
        _ => vec![],
    };
    list.into_iter().flatten().map(|a| a.radians()).collect()
}

#[test]
fn a_coordinate_a_hair_past_its_limit_is_clamped_and_one_further_is_refused() {
    let p = position_in_range(PI / 2.0 + 1e-13, PI + 1e-13).expect("within the slack");
    assert!(p.latitude_radians() <= PI / 2.0);
    assert!((p.latitude_radians() - PI / 2.0).abs() < 1e-9);
    assert!((p.longitude_radians().abs() - PI).abs() < 1e-9);
    let low = position_in_range(-PI / 2.0 - 1e-13, 0.0).unwrap();
    assert!((low.latitude_radians() + PI / 2.0).abs() < 1e-9);
    // Exactly the slack is accepted; the least step more is not.
    assert!(position_in_range(PI / 2.0 + RANGE_SLACK, PI + RANGE_SLACK).is_some());
    assert!(position_in_range(-PI / 2.0 - RANGE_SLACK, -PI - RANGE_SLACK).is_some());
    assert_eq!(
        position_in_range((PI / 2.0 + RANGE_SLACK).next_up(), 0.0),
        None
    );
    assert_eq!(position_in_range(0.0, (PI + RANGE_SLACK).next_up()), None);
    assert!(position_in_range(-PI / 2.0 - 1e-13, -PI - 1e-13).is_some());
    assert_eq!(position_in_range(PI / 2.0 + 1e-11, 0.0), None);
    assert_eq!(position_in_range(0.0, PI + 1e-11), None);
    assert_eq!(position_in_range(-PI / 2.0 - 1e-11, 0.0), None);
    assert_eq!(position_in_range(0.0, -PI - 1e-11), None);
}

#[test]
fn a_charger_setting_that_asks_for_no_change_is_neither_off_nor_on() {
    // canboat 10 names the codes of these two bits: 2 is reserved, 3 "take no action".
    for (bits, wanted) in [(0, Some(false)), (1, Some(true)), (2, None), (3, None)] {
        // Instance, battery instance, then the charger's enable in the lowest two bits.
        let payload = [0, 0, 0b1111_1100 | bits, 0xff, 0xff, 0xff, 0xff, 0xff];
        let Some(Typed::ChargerConfiguration(v)) = typed(127_510, &payload) else {
            panic!("a charger configuration")
        };
        assert_eq!(v.enabled, wanted, "{bits}");
    }
}
