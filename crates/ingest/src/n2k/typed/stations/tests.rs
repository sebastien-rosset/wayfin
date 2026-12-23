//! Tests for SPEC-0061. Payloads are built from the vendored layouts (`pgn::definitions`): the fixed fields,
//! then the strings, each with its length and encoding.

use super::*;
use crate::n2k::typed::tests::{blank, code, near, set, unknown};
use crate::n2k::typed::{Typed, typed};

const TIDE: u32 = 130320;
/// The bytes before the first string.
const TIDE_FIXED: usize = 19;
const SALINITY: u32 = 130321;
/// The bytes before the first string.
const SALINITY_FIXED: usize = 21;
const CURRENT: u32 = 130322;
/// The bytes before the first string.
const CURRENT_FIXED: usize = 25;
const WEATHER: u32 = 130323;
/// The bytes before the first string.
const WEATHER_FIXED: usize = 26;
const BUOY: u32 = 130324;
/// The bytes before the first string.
const BUOY_FIXED: usize = 34;

/// The fixed part followed by the strings.
fn with_strings(fixed: &[u8], strings: &[&str]) -> Vec<u8> {
    let mut p = fixed.to_vec();
    for text in strings {
        p.push(u8::try_from(text.len() + 2).unwrap());
        p.push(1);
        p.extend_from_slice(text.as_bytes());
    }
    p
}

/// The fields every report starts with.
fn head(p: &mut [u8], pgn: u32) {
    code(p, pgn, "mode", 2);
    code(p, pgn, "measurementDate", 20_000);
    set(p, pgn, "measurementTime", 3600.0);
    set(p, pgn, "stationLatitude", 45.0);
    set(p, pgn, "stationLongitude", -90.0);
}

fn tide_of(p: &[u8]) -> TideStation {
    match typed(TIDE, p) {
        Some(Typed::TideStation(v)) => v,
        other => panic!("{other:?}"),
    }
}

fn salinity_of(p: &[u8]) -> SalinityStation {
    match typed(SALINITY, p) {
        Some(Typed::SalinityStation(v)) => v,
        other => panic!("{other:?}"),
    }
}

fn current_of(p: &[u8]) -> CurrentStation {
    match typed(CURRENT, p) {
        Some(Typed::CurrentStation(v)) => v,
        other => panic!("{other:?}"),
    }
}

fn meteorological_of(p: &[u8]) -> MeteorologicalStation {
    match typed(WEATHER, p) {
        Some(Typed::MeteorologicalStation(v)) => v,
        other => panic!("{other:?}"),
    }
}

fn moored_buoy_of(p: &[u8]) -> MooredBuoyStation {
    match typed(BUOY, p) {
        Some(Typed::MooredBuoyStation(v)) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_tide_report_is_read_in_si_units() {
    let mut p = blank(TIDE_FIXED);
    head(&mut p, TIDE);
    code(&mut p, TIDE, "tideTendency", 1);
    set(&mut p, TIDE, "tideLevel", -1.25);
    set(&mut p, TIDE, "tideLevelStandardDeviation", 0.05);
    let v = tide_of(&with_strings(&p, &["ID7", "Point Reyes"]));
    assert_eq!(v.mode, Some(DataMode::Estimated));
    assert_eq!(v.measured.days, Some(20_000));
    assert_eq!(v.measured.seconds, Some(3600.0));
    let at = v.position.unwrap();
    assert!((at.latitude_degrees() - 45.0).abs() < 1e-4);
    assert!((at.longitude_degrees() + 90.0).abs() < 1e-4);
    assert_eq!(v.station_id.as_deref(), Some("ID7"));
    assert_eq!(v.station_name.as_deref(), Some("Point Reyes"));
    assert_eq!(v.tendency, Some(TideTendency::Rising));
    assert!(near(v.level.unwrap(), -1.25));
    assert!(near(v.level_deviation.unwrap(), 0.05));
}

#[test]
fn the_salinity_report_is_read_in_si_units() {
    let mut p = blank(SALINITY_FIXED);
    head(&mut p, SALINITY);
    code(&mut p, SALINITY, "salinity", u64::from(35.0f32.to_bits()));
    set(&mut p, SALINITY, "waterTemperature", 288.15);
    let v = salinity_of(&with_strings(&p, &["ID7", "Point Reyes"]));
    assert_eq!(v.mode, Some(DataMode::Estimated));
    assert_eq!(v.measured.days, Some(20_000));
    assert_eq!(v.measured.seconds, Some(3600.0));
    let at = v.position.unwrap();
    assert!((at.latitude_degrees() - 45.0).abs() < 1e-4);
    assert!((at.longitude_degrees() + 90.0).abs() < 1e-4);
    assert_eq!(v.station_id.as_deref(), Some("ID7"));
    assert_eq!(v.station_name.as_deref(), Some("Point Reyes"));
    assert!(near(v.salinity.unwrap(), 0.035));
    assert!(near(v.water_temperature.unwrap(), 288.15));
}

#[test]
fn the_current_report_is_read_in_si_units() {
    let mut p = blank(CURRENT_FIXED);
    head(&mut p, CURRENT);
    code(&mut p, CURRENT, "state", 2);
    set(&mut p, CURRENT, "measurementDepth", 5.0);
    set(&mut p, CURRENT, "currentSpeed", 1.5);
    set(&mut p, CURRENT, "currentFlowDirection", 2.0);
    set(&mut p, CURRENT, "waterTemperature", 285.0);
    let v = current_of(&with_strings(&p, &["ID7", "Point Reyes"]));
    assert_eq!(v.mode, Some(DataMode::Estimated));
    assert_eq!(v.measured.days, Some(20_000));
    assert_eq!(v.measured.seconds, Some(3600.0));
    let at = v.position.unwrap();
    assert!((at.latitude_degrees() - 45.0).abs() < 1e-4);
    assert!((at.longitude_degrees() + 90.0).abs() < 1e-4);
    assert_eq!(v.station_id.as_deref(), Some("ID7"));
    assert_eq!(v.station_name.as_deref(), Some("Point Reyes"));
    assert_eq!(v.flow, Some(FloodState::Ebb));
    assert!(near(v.depth.unwrap(), 5.0));
    assert!(near(v.speed.unwrap(), 1.5));
    assert!((v.direction.unwrap().radians() - 2.0).abs() < 1e-4);
    assert!(near(v.water_temperature.unwrap(), 285.0));
}

#[test]
fn the_meteorological_report_is_read_in_si_units() {
    let mut p = blank(WEATHER_FIXED);
    head(&mut p, WEATHER);
    set(&mut p, WEATHER, "windSpeed", 7.5);
    set(&mut p, WEATHER, "windDirection", 1.5);
    code(&mut p, WEATHER, "windReference", 1);
    set(&mut p, WEATHER, "windGusts", 11.0);
    set(&mut p, WEATHER, "atmosphericPressure", 101_300.0);
    set(&mut p, WEATHER, "ambientTemperature", 290.0);
    let v = meteorological_of(&with_strings(&p, &["ID7", "Point Reyes"]));
    assert_eq!(v.mode, Some(DataMode::Estimated));
    assert_eq!(v.measured.days, Some(20_000));
    assert_eq!(v.measured.seconds, Some(3600.0));
    let at = v.position.unwrap();
    assert!((at.latitude_degrees() - 45.0).abs() < 1e-4);
    assert!((at.longitude_degrees() + 90.0).abs() < 1e-4);
    assert_eq!(v.station_id.as_deref(), Some("ID7"));
    assert_eq!(v.station_name.as_deref(), Some("Point Reyes"));
    assert!(near(v.wind_speed.unwrap(), 7.5));
    assert_eq!(v.wind_reference, Some(WindReference::MagneticNorth));
    assert!((v.wind_direction.unwrap().radians() - 1.5).abs() < 1e-4);
    assert!(near(v.wind_gusts.unwrap(), 11.0));
    assert!(near(v.pressure.unwrap(), 101_300.0));
    assert!(near(v.air_temperature.unwrap(), 290.0));
}

#[test]
fn the_moored_buoy_report_is_read_in_si_units() {
    let mut p = blank(BUOY_FIXED);
    head(&mut p, BUOY);
    set(&mut p, BUOY, "windSpeed", 7.5);
    set(&mut p, BUOY, "windDirection", 1.5);
    code(&mut p, BUOY, "windReference", 1);
    set(&mut p, BUOY, "windGusts", 11.0);
    set(&mut p, BUOY, "waveHeight", 2.5);
    set(&mut p, BUOY, "dominantWavePeriod", 9.0);
    set(&mut p, BUOY, "atmosphericPressure", 100_900.0);
    set(&mut p, BUOY, "pressureTendencyRate", -360.0);
    set(&mut p, BUOY, "airTemperature", 289.0);
    set(&mut p, BUOY, "waterTemperature", 286.0);
    let v = moored_buoy_of(&with_strings(&p, &["ID7"]));
    assert_eq!(v.mode, Some(DataMode::Estimated));
    assert_eq!(v.measured.days, Some(20_000));
    assert_eq!(v.measured.seconds, Some(3600.0));
    let at = v.position.unwrap();
    assert!((at.latitude_degrees() - 45.0).abs() < 1e-4);
    assert!((at.longitude_degrees() + 90.0).abs() < 1e-4);
    assert_eq!(v.station_id.as_deref(), Some("ID7"));
    assert!(near(v.wind_speed.unwrap(), 7.5));
    assert_eq!(v.wind_reference, Some(WindReference::MagneticNorth));
    assert!((v.wind_direction.unwrap().radians() - 1.5).abs() < 1e-4);
    assert!(near(v.wind_gusts.unwrap(), 11.0));
    assert!(near(v.wave_height.unwrap(), 2.5));
    assert!(near(v.wave_period.unwrap(), 9.0));
    assert!(near(v.pressure.unwrap(), 100_900.0));
    assert!((v.pressure_tendency.unwrap() + 0.1).abs() < 1e-9);
    assert!(near(v.air_temperature.unwrap(), 289.0));
    assert!(near(v.water_temperature.unwrap(), 286.0));
}

#[test]
fn every_code_of_the_database_has_a_value_and_no_other() {
    assert_eq!(
        [0, 1, 2].map(TideTendency::from_code),
        [
            Some(TideTendency::Falling),
            Some(TideTendency::Rising),
            None
        ]
    );
    use FloodState as F;
    assert_eq!(
        [0, 1, 2, 3].map(F::from_code),
        [Some(F::Flood), Some(F::Slack), Some(F::Ebb), None]
    );
}

#[test]
fn each_wind_reference_is_named_and_a_direction_needs_one() {
    use WindReference as R;
    let expected = [
        (0, Some(R::TrueNorth)),
        (1, Some(R::MagneticNorth)),
        (2, Some(R::Apparent)),
        (3, Some(R::TrueBoat)),
        (4, Some(R::TrueWater)),
        (5, None),
        (7, None),
    ];
    for (raw, reference) in expected {
        let mut p = blank(WEATHER_FIXED);
        code(&mut p, WEATHER, "windReference", raw);
        set(&mut p, WEATHER, "windDirection", 1.0);
        let v = meteorological_of(&p);
        assert_eq!(v.wind_reference, reference, "{raw}");
        assert_eq!(v.wind_direction.is_some(), reference.is_some(), "{raw}");
    }
}

#[test]
fn a_position_needs_both_angles() {
    for id in ["stationLatitude", "stationLongitude"] {
        let mut p = blank(TIDE_FIXED);
        head(&mut p, TIDE);
        unknown(&mut p, TIDE, id);
        assert_eq!(tide_of(&p).position, None);
    }
}

#[test]
fn unknown_missing_and_empty_values_are_none_never_zero() {
    let mut p = blank(BUOY_FIXED);
    for id in [
        "windSpeed",
        "windDirection",
        "windGusts",
        "waveHeight",
        "dominantWavePeriod",
        "atmosphericPressure",
        "pressureTendencyRate",
        "airTemperature",
        "waterTemperature",
    ] {
        unknown(&mut p, BUOY, id);
    }
    for v in [
        moored_buoy_of(&with_strings(&p, &[""])),
        moored_buoy_of(&[]),
    ] {
        assert_eq!(v.wind_speed, None);
        assert_eq!(v.wind_direction, None);
        assert_eq!(v.wind_gusts, None);
        assert_eq!(v.wave_height, None);
        assert_eq!(v.wave_period, None);
        assert_eq!(v.pressure, None);
        assert_eq!(v.pressure_tendency, None);
        assert_eq!(v.air_temperature, None);
        assert_eq!(v.water_temperature, None);
        assert_eq!(v.station_id, None);
    }
    let empty = tide_of(&[]);
    assert_eq!(empty.mode, None);
    assert_eq!(empty.measured.days, None);
    assert_eq!(empty.position, None);
    assert_eq!(empty.level, None);
    assert_eq!(empty.station_name, None);
}

#[test]
fn no_payload_panics() {
    for pgn in [TIDE, SALINITY, CURRENT, WEATHER, BUOY] {
        for len in 0..48 {
            for fill in [0x00, 0x03, 0x55, 0x7f, 0xfe, 0xff] {
                let _ = typed(pgn, &vec![fill; len]);
            }
        }
    }
}
