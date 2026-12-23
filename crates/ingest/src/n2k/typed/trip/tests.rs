//! Tests for SPEC-0056. Payloads are built from the vendored layouts (`pgn::definitions`).

use super::*;
use crate::n2k::pgn::definitions;
use crate::n2k::typed::tests::{blank, code, info, near, set, unknown, write};
use crate::n2k::typed::{Typed, typed};

const VESSEL: u32 = 127496;
const VESSEL_LEN: usize = 14;

fn vessel_trip_parameters_of(p: &[u8]) -> VesselTripParameters {
    match typed(VESSEL, p) {
        Some(Typed::VesselTripParameters(v)) => v,
        other => panic!("{other:?}"),
    }
}

const ENGINE: u32 = 127497;
const ENGINE_LEN: usize = 9;

fn engine_trip_parameters_of(p: &[u8]) -> EngineTripParameters {
    match typed(ENGINE, p) {
        Some(Typed::EngineTripParameters(v)) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_field_of_vessel_trip_parameters_is_read_in_si_units() {
    let mut p = blank(VESSEL_LEN);
    set(&mut p, VESSEL, "timeToEmpty", 3600.0);
    set(&mut p, VESSEL, "distanceToEmpty", 12345.0);
    set(&mut p, VESSEL, "estimatedFuelRemaining", 250.0);
    set(&mut p, VESSEL, "tripRunTime", 14400.0);
    let v = vessel_trip_parameters_of(&p);
    assert!(
        near(v.time_to_empty.unwrap(), 3600.0),
        "{:?}",
        v.time_to_empty
    );
    assert!(
        near(v.distance_to_empty.unwrap(), 12345.0),
        "{:?}",
        v.distance_to_empty
    );
    assert!(
        near(v.fuel_remaining.unwrap(), 0.25),
        "{:?}",
        v.fuel_remaining
    );
    assert!(near(v.run_time.unwrap(), 14400.0), "{:?}", v.run_time);
}

#[test]
fn an_unknown_or_missing_field_of_vessel_trip_parameters_is_none_and_never_zero() {
    let mut p = blank(VESSEL_LEN);
    for f in definitions(VESSEL)[0].fields {
        if f.unknown.is_some() {
            unknown(&mut p, VESSEL, f.id);
        }
    }
    let v = vessel_trip_parameters_of(&p);
    let short = vessel_trip_parameters_of(&[]);
    assert_eq!(v.time_to_empty, None);
    assert_eq!(short.time_to_empty, None);
    assert_eq!(v.distance_to_empty, None);
    assert_eq!(short.distance_to_empty, None);
    assert_eq!(v.fuel_remaining, None);
    assert_eq!(short.fuel_remaining, None);
    assert_eq!(v.run_time, None);
    assert_eq!(short.run_time, None);
}

#[test]
fn an_out_of_range_or_reserved_value_of_vessel_trip_parameters_is_none() {
    for f in definitions(VESSEL)[0].fields {
        for special in [f.out_of_range, f.reserved].into_iter().flatten() {
            let mut p = blank(VESSEL_LEN);
            let at = info(VESSEL, f.id);
            write(
                &mut p,
                usize::from(at.bit_offset),
                usize::from(at.bit_length),
                special as u64,
            );
            let v = vessel_trip_parameters_of(&p);
            let all_zero = vessel_trip_parameters_of(&blank(VESSEL_LEN));
            assert_ne!(v, all_zero, "{}", f.id);
            let text = format!("{v:?}");
            assert_eq!(text.matches("None").count(), 1, "{}: {text}", f.id);
        }
    }
}

#[test]
fn every_field_of_engine_trip_parameters_is_read_in_si_units() {
    let mut p = blank(ENGINE_LEN);
    code(&mut p, ENGINE, "instance", 3);
    set(&mut p, ENGINE, "tripFuelUsed", 250.0);
    set(&mut p, ENGINE, "fuelRateAverage", -10.8);
    set(&mut p, ENGINE, "fuelRateEconomy", -14.4);
    set(&mut p, ENGINE, "instantaneousFuelEconomy", -18.0);
    let v = engine_trip_parameters_of(&p);
    assert_eq!(v.instance, Some(3));
    assert!(near(v.fuel_used.unwrap(), 0.25), "{:?}", v.fuel_used);
    assert!(
        near(v.average_fuel_rate.unwrap(), -10.8 / 3_600_000.0),
        "{:?}",
        v.average_fuel_rate
    );
    assert!(
        near(v.economy_fuel_rate.unwrap(), -14.4 / 3_600_000.0),
        "{:?}",
        v.economy_fuel_rate
    );
    assert!(
        near(v.instantaneous_fuel_economy.unwrap(), -18.0 / 3_600_000.0),
        "{:?}",
        v.instantaneous_fuel_economy
    );
}

#[test]
fn an_unknown_or_missing_field_of_engine_trip_parameters_is_none_and_never_zero() {
    let mut p = blank(ENGINE_LEN);
    for f in definitions(ENGINE)[0].fields {
        if f.unknown.is_some() {
            unknown(&mut p, ENGINE, f.id);
        }
    }
    let v = engine_trip_parameters_of(&p);
    let short = engine_trip_parameters_of(&[]);
    assert_eq!(v.instance, None);
    assert_eq!(short.instance, None);
    assert_eq!(v.fuel_used, None);
    assert_eq!(short.fuel_used, None);
    assert_eq!(v.average_fuel_rate, None);
    assert_eq!(short.average_fuel_rate, None);
    assert_eq!(v.economy_fuel_rate, None);
    assert_eq!(short.economy_fuel_rate, None);
    assert_eq!(v.instantaneous_fuel_economy, None);
    assert_eq!(short.instantaneous_fuel_economy, None);
}

#[test]
fn an_out_of_range_or_reserved_value_of_engine_trip_parameters_is_none() {
    for f in definitions(ENGINE)[0].fields {
        for special in [f.out_of_range, f.reserved].into_iter().flatten() {
            let mut p = blank(ENGINE_LEN);
            let at = info(ENGINE, f.id);
            write(
                &mut p,
                usize::from(at.bit_offset),
                usize::from(at.bit_length),
                special as u64,
            );
            let v = engine_trip_parameters_of(&p);
            let all_zero = engine_trip_parameters_of(&blank(ENGINE_LEN));
            assert_ne!(v, all_zero, "{}", f.id);
            let text = format!("{v:?}");
            assert_eq!(text.matches("None").count(), 1, "{}: {text}", f.id);
        }
    }
}

#[test]
fn no_payload_panics() {
    for pgn in [VESSEL, ENGINE] {
        for len in 0..40 {
            for fill in [0x00, 0x55, 0x7f, 0xfe, 0xff] {
                assert!(typed(pgn, &vec![fill; len]).is_some() || len == 0);
            }
        }
    }
}
