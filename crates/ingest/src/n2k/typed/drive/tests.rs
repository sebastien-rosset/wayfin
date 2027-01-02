//! Tests for SPEC-0056. Payloads are built from the vendored layouts (`pgn::definitions`).

use super::*;
use crate::n2k::pgn::definitions;
use crate::n2k::typed::tests::{blank, code, info, near, set, unknown, write};
use crate::n2k::typed::{Typed, typed};

const DRIVE_STATUS: u32 = 127490;
const DRIVE_STATUS_LEN: usize = 12;

fn electric_drive_status_of(p: &[u8]) -> ElectricDriveStatus {
    match typed(DRIVE_STATUS, p) {
        Some(Typed::ElectricDriveStatus(v)) => v,
        other => panic!("{other:?}"),
    }
}

const STORAGE_STATUS: u32 = 127491;
const STORAGE_STATUS_LEN: usize = 15;

fn energy_storage_status_of(p: &[u8]) -> EnergyStorageStatus {
    match typed(STORAGE_STATUS, p) {
        Some(Typed::EnergyStorageStatus(v)) => v,
        other => panic!("{other:?}"),
    }
}

const DRIVE_INFO: u32 = 127494;
const DRIVE_INFO_LEN: usize = 28;

fn electric_drive_information_of(p: &[u8]) -> ElectricDriveInformation {
    match typed(DRIVE_INFO, p) {
        Some(Typed::ElectricDriveInformation(v)) => v,
        other => panic!("{other:?}"),
    }
}

const STORAGE_INFO: u32 = 127495;
const STORAGE_INFO_LEN: usize = 19;

fn energy_storage_information_of(p: &[u8]) -> EnergyStorageInformation {
    match typed(STORAGE_INFO, p) {
        Some(Typed::EnergyStorageInformation(v)) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_field_of_electric_drive_status_is_read_in_si_units() {
    let mut p = blank(DRIVE_STATUS_LEN);
    code(&mut p, DRIVE_STATUS, "inverterMotorIdentifier", 3);
    code(&mut p, DRIVE_STATUS, "operatingMode", 3);
    set(&mut p, DRIVE_STATUS, "motorTemperature", 302.0);
    set(&mut p, DRIVE_STATUS, "inverterTemperature", 303.0);
    set(&mut p, DRIVE_STATUS, "coolantTemperature", 304.0);
    set(&mut p, DRIVE_STATUS, "gearTemperature", 305.0);
    code(&mut p, DRIVE_STATUS, "shaftTorque", 306);
    let v = electric_drive_status_of(&p);
    assert_eq!(v.identifier, Some(3));
    assert_eq!(v.operating_mode, Some(3));
    assert!(
        near(v.motor_temperature.unwrap(), 302.0),
        "{:?}",
        v.motor_temperature
    );
    assert!(
        near(v.inverter_temperature.unwrap(), 303.0),
        "{:?}",
        v.inverter_temperature
    );
    assert!(
        near(v.coolant_temperature.unwrap(), 304.0),
        "{:?}",
        v.coolant_temperature
    );
    assert!(
        near(v.gear_temperature.unwrap(), 305.0),
        "{:?}",
        v.gear_temperature
    );
    assert_eq!(v.shaft_torque, Some(306));
}

#[test]
fn an_unknown_or_missing_field_of_electric_drive_status_is_none_and_never_zero() {
    let mut p = blank(DRIVE_STATUS_LEN);
    for f in definitions(DRIVE_STATUS)[0].fields {
        if f.unknown.is_some() {
            unknown(&mut p, DRIVE_STATUS, f.id);
        }
    }
    let v = electric_drive_status_of(&p);
    let short = electric_drive_status_of(&[]);
    assert_eq!(v.identifier, None);
    assert_eq!(short.identifier, None);
    assert_eq!(v.operating_mode, None);
    assert_eq!(short.operating_mode, None);
    assert_eq!(v.motor_temperature, None);
    assert_eq!(short.motor_temperature, None);
    assert_eq!(v.inverter_temperature, None);
    assert_eq!(short.inverter_temperature, None);
    assert_eq!(v.coolant_temperature, None);
    assert_eq!(short.coolant_temperature, None);
    assert_eq!(v.gear_temperature, None);
    assert_eq!(short.gear_temperature, None);
    assert_eq!(v.shaft_torque, None);
    assert_eq!(short.shaft_torque, None);
}

#[test]
fn an_out_of_range_or_reserved_value_of_electric_drive_status_is_none() {
    for f in definitions(DRIVE_STATUS)[0].fields {
        for special in [f.out_of_range, f.reserved].into_iter().flatten() {
            let mut p = blank(DRIVE_STATUS_LEN);
            let at = info(DRIVE_STATUS, f.id);
            write(
                &mut p,
                usize::from(at.bit_offset),
                usize::from(at.bit_length),
                special as u64,
            );
            let v = electric_drive_status_of(&p);
            let all_zero = electric_drive_status_of(&blank(DRIVE_STATUS_LEN));
            assert_ne!(v, all_zero, "{}", f.id);
            let text = format!("{v:?}");
            assert_eq!(text.matches("None").count(), 1, "{}: {text}", f.id);
        }
    }
}

#[test]
fn every_field_of_energy_storage_status_is_read_in_si_units() {
    let mut p = blank(STORAGE_STATUS_LEN);
    code(&mut p, STORAGE_STATUS, "energyStorageIdentifier", 3);
    set(&mut p, STORAGE_STATUS, "stateOfCharge", 40.0);
    set(&mut p, STORAGE_STATUS, "timeRemaining", 10800.0);
    set(&mut p, STORAGE_STATUS, "highestCellTemperature", 303.0);
    set(&mut p, STORAGE_STATUS, "lowestCellTemperature", 304.0);
    set(&mut p, STORAGE_STATUS, "averageCellTemperature", 305.0);
    set(&mut p, STORAGE_STATUS, "maxDischargeCurrent", 26.5);
    set(&mut p, STORAGE_STATUS, "maxChargeCurrent", 27.5);
    code(&mut p, STORAGE_STATUS, "coolingSystemStatus", 10);
    code(&mut p, STORAGE_STATUS, "heatingSystemStatus", 11);
    let v = energy_storage_status_of(&p);
    assert_eq!(v.identifier, Some(3));
    assert!(
        near(v.state_of_charge.unwrap(), 0.4),
        "{:?}",
        v.state_of_charge
    );
    assert!(
        near(v.time_remaining.unwrap(), 10800.0),
        "{:?}",
        v.time_remaining
    );
    assert!(
        near(v.highest_cell_temperature.unwrap(), 303.0),
        "{:?}",
        v.highest_cell_temperature
    );
    assert!(
        near(v.lowest_cell_temperature.unwrap(), 304.0),
        "{:?}",
        v.lowest_cell_temperature
    );
    assert!(
        near(v.average_cell_temperature.unwrap(), 305.0),
        "{:?}",
        v.average_cell_temperature
    );
    assert!(
        near(v.max_discharge_current.unwrap(), 26.5),
        "{:?}",
        v.max_discharge_current
    );
    assert!(
        near(v.max_charge_current.unwrap(), 27.5),
        "{:?}",
        v.max_charge_current
    );
    assert_eq!(v.cooling_system_status, Some(10));
    assert_eq!(v.heating_system_status, Some(11));
}

#[test]
fn an_unknown_or_missing_field_of_energy_storage_status_is_none_and_never_zero() {
    let mut p = blank(STORAGE_STATUS_LEN);
    for f in definitions(STORAGE_STATUS)[0].fields {
        if f.unknown.is_some() {
            unknown(&mut p, STORAGE_STATUS, f.id);
        }
    }
    let v = energy_storage_status_of(&p);
    let short = energy_storage_status_of(&[]);
    assert_eq!(v.identifier, None);
    assert_eq!(short.identifier, None);
    assert_eq!(v.state_of_charge, None);
    assert_eq!(short.state_of_charge, None);
    assert_eq!(v.time_remaining, None);
    assert_eq!(short.time_remaining, None);
    assert_eq!(v.highest_cell_temperature, None);
    assert_eq!(short.highest_cell_temperature, None);
    assert_eq!(v.lowest_cell_temperature, None);
    assert_eq!(short.lowest_cell_temperature, None);
    assert_eq!(v.average_cell_temperature, None);
    assert_eq!(short.average_cell_temperature, None);
    assert_eq!(v.max_discharge_current, None);
    assert_eq!(short.max_discharge_current, None);
    assert_eq!(v.max_charge_current, None);
    assert_eq!(short.max_charge_current, None);
    assert_eq!(v.cooling_system_status, None);
    assert_eq!(short.cooling_system_status, None);
    assert_eq!(v.heating_system_status, None);
    assert_eq!(short.heating_system_status, None);
}

#[test]
fn an_out_of_range_or_reserved_value_of_energy_storage_status_is_none() {
    for f in definitions(STORAGE_STATUS)[0].fields {
        for special in [f.out_of_range, f.reserved].into_iter().flatten() {
            let mut p = blank(STORAGE_STATUS_LEN);
            let at = info(STORAGE_STATUS, f.id);
            write(
                &mut p,
                usize::from(at.bit_offset),
                usize::from(at.bit_length),
                special as u64,
            );
            let v = energy_storage_status_of(&p);
            let all_zero = energy_storage_status_of(&blank(STORAGE_STATUS_LEN));
            assert_ne!(v, all_zero, "{}", f.id);
            let text = format!("{v:?}");
            assert_eq!(text.matches("None").count(), 1, "{}: {text}", f.id);
        }
    }
}

#[test]
fn every_field_of_electric_drive_information_is_read_in_si_units() {
    let mut p = blank(DRIVE_INFO_LEN);
    code(&mut p, DRIVE_INFO, "inverterMotorIdentifier", 3);
    code(&mut p, DRIVE_INFO, "motorType", 3);
    set(&mut p, DRIVE_INFO, "motorVoltageRating", 50.0);
    set(&mut p, DRIVE_INFO, "maximumContinuousMotorPower", 10003.0);
    set(&mut p, DRIVE_INFO, "maximumBoostMotorPower", 10004.0);
    set(&mut p, DRIVE_INFO, "maximumMotorTemperatureRating", 305.0);
    set(&mut p, DRIVE_INFO, "ratedMotorSpeed", 1500.0);
    set(
        &mut p,
        DRIVE_INFO,
        "maximumControllerTemperatureRating",
        307.0,
    );
    code(&mut p, DRIVE_INFO, "motorShaftTorqueRating", 308);
    set(&mut p, DRIVE_INFO, "motorDcVoltageDeratingThreshold", 57.0);
    set(&mut p, DRIVE_INFO, "motorDcVoltageCutOffThreshold", 58.0);
    set(&mut p, DRIVE_INFO, "driveMotorHours", 43200.0);
    let v = electric_drive_information_of(&p);
    assert_eq!(v.identifier, Some(3));
    assert_eq!(v.motor_type, Some(3));
    assert!(
        near(v.voltage_rating.unwrap(), 50.0),
        "{:?}",
        v.voltage_rating
    );
    assert!(
        near(v.maximum_continuous_power.unwrap(), 10003.0),
        "{:?}",
        v.maximum_continuous_power
    );
    assert!(
        near(v.maximum_boost_power.unwrap(), 10004.0),
        "{:?}",
        v.maximum_boost_power
    );
    assert!(
        near(v.maximum_motor_temperature.unwrap(), 305.0),
        "{:?}",
        v.maximum_motor_temperature
    );
    assert!(
        near(
            v.rated_speed.unwrap(),
            1500.0 * core::f64::consts::PI / 30.0
        ),
        "{:?}",
        v.rated_speed
    );
    assert!(
        near(v.maximum_controller_temperature.unwrap(), 307.0),
        "{:?}",
        v.maximum_controller_temperature
    );
    assert_eq!(v.shaft_torque_rating, Some(308));
    assert!(
        near(v.derating_voltage.unwrap(), 57.0),
        "{:?}",
        v.derating_voltage
    );
    assert!(
        near(v.cut_off_voltage.unwrap(), 58.0),
        "{:?}",
        v.cut_off_voltage
    );
    assert!(near(v.motor_hours.unwrap(), 43200.0), "{:?}", v.motor_hours);
}

#[test]
fn an_unknown_or_missing_field_of_electric_drive_information_is_none_and_never_zero() {
    let mut p = blank(DRIVE_INFO_LEN);
    for f in definitions(DRIVE_INFO)[0].fields {
        if f.unknown.is_some() {
            unknown(&mut p, DRIVE_INFO, f.id);
        }
    }
    let v = electric_drive_information_of(&p);
    let short = electric_drive_information_of(&[]);
    assert_eq!(v.identifier, None);
    assert_eq!(short.identifier, None);
    assert_eq!(v.motor_type, None);
    assert_eq!(short.motor_type, None);
    assert_eq!(v.voltage_rating, None);
    assert_eq!(short.voltage_rating, None);
    assert_eq!(v.maximum_continuous_power, None);
    assert_eq!(short.maximum_continuous_power, None);
    assert_eq!(v.maximum_boost_power, None);
    assert_eq!(short.maximum_boost_power, None);
    assert_eq!(v.maximum_motor_temperature, None);
    assert_eq!(short.maximum_motor_temperature, None);
    assert_eq!(v.rated_speed, None);
    assert_eq!(short.rated_speed, None);
    assert_eq!(v.maximum_controller_temperature, None);
    assert_eq!(short.maximum_controller_temperature, None);
    assert_eq!(v.shaft_torque_rating, None);
    assert_eq!(short.shaft_torque_rating, None);
    assert_eq!(v.derating_voltage, None);
    assert_eq!(short.derating_voltage, None);
    assert_eq!(v.cut_off_voltage, None);
    assert_eq!(short.cut_off_voltage, None);
    assert_eq!(v.motor_hours, None);
    assert_eq!(short.motor_hours, None);
}

#[test]
fn an_out_of_range_or_reserved_value_of_electric_drive_information_is_none() {
    for f in definitions(DRIVE_INFO)[0].fields {
        for special in [f.out_of_range, f.reserved].into_iter().flatten() {
            let mut p = blank(DRIVE_INFO_LEN);
            let at = info(DRIVE_INFO, f.id);
            write(
                &mut p,
                usize::from(at.bit_offset),
                usize::from(at.bit_length),
                special as u64,
            );
            let v = electric_drive_information_of(&p);
            let all_zero = electric_drive_information_of(&blank(DRIVE_INFO_LEN));
            assert_ne!(v, all_zero, "{}", f.id);
            let text = format!("{v:?}");
            assert_eq!(text.matches("None").count(), 1, "{}: {text}", f.id);
        }
    }
}

#[test]
fn every_field_of_energy_storage_information_is_read_in_si_units() {
    let mut p = blank(STORAGE_INFO_LEN);
    code(&mut p, STORAGE_INFO, "energyStorageIdentifier", 3);
    code(&mut p, STORAGE_INFO, "energyStorageMode", 2);
    code(&mut p, STORAGE_INFO, "storageChemistryConversion", 5);
    set(&mut p, STORAGE_INFO, "maximumTemperatureDerating", 303.0);
    set(&mut p, STORAGE_INFO, "maximumTemperatureShutOff", 304.0);
    set(&mut p, STORAGE_INFO, "minimumTemperatureDerating", 305.0);
    set(&mut p, STORAGE_INFO, "minimumTemperatureShutOff", 306.0);
    set(&mut p, STORAGE_INFO, "usableBatteryEnergy", 20.0);
    set(&mut p, STORAGE_INFO, "stateOfHealth", 95.0);
    code(&mut p, STORAGE_INFO, "batteryCycleCounter", 309);
    code(&mut p, STORAGE_INFO, "batteryFullStatus", 1);
    code(&mut p, STORAGE_INFO, "batteryEmptyStatus", 2);
    set(&mut p, STORAGE_INFO, "maximumChargeSoc", 80.0);
    set(&mut p, STORAGE_INFO, "minimumChargeSoc", 20.0);
    let v = energy_storage_information_of(&p);
    assert_eq!(v.identifier, Some(3));
    assert_eq!(v.mode, Some(2));
    assert_eq!(v.storage_chemistry, Some(5));
    assert!(
        near(v.derating_temperature_high.unwrap(), 303.0),
        "{:?}",
        v.derating_temperature_high
    );
    assert!(
        near(v.shut_off_temperature_high.unwrap(), 304.0),
        "{:?}",
        v.shut_off_temperature_high
    );
    assert!(
        near(v.derating_temperature_low.unwrap(), 305.0),
        "{:?}",
        v.derating_temperature_low
    );
    assert!(
        near(v.shut_off_temperature_low.unwrap(), 306.0),
        "{:?}",
        v.shut_off_temperature_low
    );
    assert!(
        near(v.usable_energy.unwrap(), 72_000_000.0),
        "{:?}",
        v.usable_energy
    );
    assert!(
        near(v.state_of_health.unwrap(), 0.95),
        "{:?}",
        v.state_of_health
    );
    assert_eq!(v.cycle_count, Some(309));
    assert_eq!(v.full_status, Some(1));
    assert_eq!(v.empty_status, Some(2));
    assert!(
        near(v.maximum_charge.unwrap(), 0.8),
        "{:?}",
        v.maximum_charge
    );
    assert!(
        near(v.minimum_charge.unwrap(), 0.2),
        "{:?}",
        v.minimum_charge
    );
}

#[test]
fn an_unknown_or_missing_field_of_energy_storage_information_is_none_and_never_zero() {
    let mut p = blank(STORAGE_INFO_LEN);
    for f in definitions(STORAGE_INFO)[0].fields {
        if f.unknown.is_some() {
            unknown(&mut p, STORAGE_INFO, f.id);
        }
    }
    let v = energy_storage_information_of(&p);
    let short = energy_storage_information_of(&[]);
    assert_eq!(v.identifier, None);
    assert_eq!(short.identifier, None);
    assert_eq!(short.mode, None);
    assert_eq!(v.storage_chemistry, None);
    assert_eq!(short.storage_chemistry, None);
    assert_eq!(v.derating_temperature_high, None);
    assert_eq!(short.derating_temperature_high, None);
    assert_eq!(v.shut_off_temperature_high, None);
    assert_eq!(short.shut_off_temperature_high, None);
    assert_eq!(v.derating_temperature_low, None);
    assert_eq!(short.derating_temperature_low, None);
    assert_eq!(v.shut_off_temperature_low, None);
    assert_eq!(short.shut_off_temperature_low, None);
    assert_eq!(v.usable_energy, None);
    assert_eq!(short.usable_energy, None);
    assert_eq!(v.state_of_health, None);
    assert_eq!(short.state_of_health, None);
    assert_eq!(v.cycle_count, None);
    assert_eq!(short.cycle_count, None);
    assert_eq!(v.full_status, None);
    assert_eq!(short.full_status, None);
    assert_eq!(v.empty_status, None);
    assert_eq!(short.empty_status, None);
    assert_eq!(v.maximum_charge, None);
    assert_eq!(short.maximum_charge, None);
    assert_eq!(v.minimum_charge, None);
    assert_eq!(short.minimum_charge, None);
}

#[test]
fn an_out_of_range_or_reserved_value_of_energy_storage_information_is_none() {
    for f in definitions(STORAGE_INFO)[0].fields {
        for special in [f.out_of_range, f.reserved].into_iter().flatten() {
            let mut p = blank(STORAGE_INFO_LEN);
            let at = info(STORAGE_INFO, f.id);
            write(
                &mut p,
                usize::from(at.bit_offset),
                usize::from(at.bit_length),
                special as u64,
            );
            let v = energy_storage_information_of(&p);
            let all_zero = energy_storage_information_of(&blank(STORAGE_INFO_LEN));
            assert_ne!(v, all_zero, "{}", f.id);
            let text = format!("{v:?}");
            assert_eq!(text.matches("None").count(), 1, "{}: {text}", f.id);
        }
    }
}

#[test]
fn a_state_of_charge_above_full_is_none() {
    let mut p = blank(STORAGE_STATUS_LEN);
    set(&mut p, STORAGE_STATUS, "stateOfCharge", 101.0);
    assert_eq!(energy_storage_status_of(&p).state_of_charge, None);
    set(&mut p, STORAGE_STATUS, "stateOfCharge", 100.0);
    assert_eq!(energy_storage_status_of(&p).state_of_charge, Some(1.0));
}

#[test]
fn no_payload_panics() {
    for pgn in [DRIVE_STATUS, STORAGE_STATUS, DRIVE_INFO, STORAGE_INFO] {
        for len in 0..40 {
            for fill in [0x00, 0x55, 0x7f, 0xfe, 0xff] {
                assert!(typed(pgn, &vec![fill; len]).is_some() || len == 0);
            }
        }
    }
}
