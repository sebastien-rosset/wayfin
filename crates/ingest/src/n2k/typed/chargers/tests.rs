//! Tests for SPEC-0055. Payloads are built from the vendored layouts (`pgn::definitions`).

use super::*;
use crate::n2k::typed::tests::{blank, code, info, write};
use crate::n2k::typed::{Typed, typed};

#[test]
fn the_lookups_have_exactly_the_codes_of_the_database() {
    let expected = [
        ChargerState::NotCharging,
        ChargerState::Bulk,
        ChargerState::Absorption,
        ChargerState::Overcharge,
        ChargerState::Equalise,
        ChargerState::Float,
        ChargerState::NoFloat,
        ChargerState::ConstantVi,
        ChargerState::Disabled,
        ChargerState::Fault,
    ];
    for (raw, value) in expected.into_iter().enumerate() {
        assert_eq!(ChargerState::from_code(raw as u64), Some(value));
    }
    for raw in 10..=300 {
        assert_eq!(ChargerState::from_code(raw), None, "{raw}");
    }
    let expected = [
        ChargerMode::Standalone,
        ChargerMode::Primary,
        ChargerMode::Secondary,
        ChargerMode::Echo,
    ];
    for (raw, value) in expected.into_iter().enumerate() {
        assert_eq!(ChargerMode::from_code(raw as u64), Some(value));
    }
    for raw in 4..=300 {
        assert_eq!(ChargerMode::from_code(raw), None, "{raw}");
    }
    let expected = [
        ChargingAlgorithm::Trickle,
        ChargingAlgorithm::ConstantVoltageConstantCurrent,
        ChargingAlgorithm::TwoStage,
        ChargingAlgorithm::ThreeStage,
    ];
    for (raw, value) in expected.into_iter().enumerate() {
        assert_eq!(ChargingAlgorithm::from_code(raw as u64), Some(value));
    }
    for raw in 4..=300 {
        assert_eq!(ChargingAlgorithm::from_code(raw), None, "{raw}");
    }
    let expected = [
        DeviceTemperature::Cold,
        DeviceTemperature::Warm,
        DeviceTemperature::Hot,
    ];
    for (raw, value) in expected.into_iter().enumerate() {
        assert_eq!(DeviceTemperature::from_code(raw as u64), Some(value));
    }
    for raw in 3..=300 {
        assert_eq!(DeviceTemperature::from_code(raw), None, "{raw}");
    }
    let expected = [
        InverterState::Invert,
        InverterState::AcPassthrough,
        InverterState::LoadSense,
        InverterState::Fault,
        InverterState::Disabled,
    ];
    for (raw, value) in expected.into_iter().enumerate() {
        assert_eq!(InverterState::from_code(raw as u64), Some(value));
    }
    for raw in 5..=300 {
        assert_eq!(InverterState::from_code(raw), None, "{raw}");
    }
    let expected = [
        InverterMode::Standalone,
        InverterMode::SeriesMaster,
        InverterMode::SeriesSlave,
        InverterMode::ParallelMaster,
        InverterMode::ParallelSlave,
    ];
    for (raw, value) in expected.into_iter().enumerate() {
        assert_eq!(InverterMode::from_code(raw as u64), Some(value));
    }
    for raw in 5..=300 {
        assert_eq!(InverterMode::from_code(raw), None, "{raw}");
    }
    let expected = [AgsMode::Off, AgsMode::On, AgsMode::Automatic];
    for (raw, value) in expected.into_iter().enumerate() {
        assert_eq!(AgsMode::from_code(raw as u64), Some(value));
    }
    for raw in 3..=300 {
        assert_eq!(AgsMode::from_code(raw), None, "{raw}");
    }
    let expected = [BatteryType::Flooded, BatteryType::Gel, BatteryType::Agm];
    for (raw, value) in expected.into_iter().enumerate() {
        assert_eq!(BatteryType::from_code(raw as u64), Some(value));
    }
    for raw in 3..=300 {
        assert_eq!(BatteryType::from_code(raw), None, "{raw}");
    }
    let expected = [
        BatteryChemistry::LeadAcid,
        BatteryChemistry::Lithium,
        BatteryChemistry::NickelCadmium,
        BatteryChemistry::ZincOxide,
        BatteryChemistry::NickelMetalHydride,
    ];
    for (raw, value) in expected.into_iter().enumerate() {
        assert_eq!(BatteryChemistry::from_code(raw as u64), Some(value));
    }
    for raw in 5..=300 {
        assert_eq!(BatteryChemistry::from_code(raw), None, "{raw}");
    }
    let expected = [
        AgsOperatingState::QuietTime,
        AgsOperatingState::AutoOn,
        AgsOperatingState::AutoOff,
        AgsOperatingState::ManualOn,
        AgsOperatingState::ManualOff,
        AgsOperatingState::GeneratorShutdown,
        AgsOperatingState::ExternalShutdown,
        AgsOperatingState::Fault,
        AgsOperatingState::Suspend,
        AgsOperatingState::NotOperating,
    ];
    for (raw, value) in expected.into_iter().enumerate() {
        assert_eq!(AgsOperatingState::from_code(raw as u64), Some(value));
    }
    for raw in 10..=300 {
        assert_eq!(AgsOperatingState::from_code(raw), None, "{raw}");
    }
    let expected = [
        GeneratorState::Preheating,
        GeneratorState::StartDelay,
        GeneratorState::Cranking,
        GeneratorState::StarterCooling,
        GeneratorState::WarmingUp,
        GeneratorState::CoolingDown,
        GeneratorState::SpinningUp,
        GeneratorState::ShutdownBypass,
        GeneratorState::Stopping,
        GeneratorState::Running,
        GeneratorState::Stopped,
        GeneratorState::CrankDelay,
    ];
    for (raw, value) in expected.into_iter().enumerate() {
        assert_eq!(GeneratorState::from_code(raw as u64), Some(value));
    }
    for raw in 12..=300 {
        assert_eq!(GeneratorState::from_code(raw), None, "{raw}");
    }
    let expected = [
        GeneratorOnReason::NotOn,
        GeneratorOnReason::DcVoltageLow,
        GeneratorOnReason::StateOfChargeLow,
        GeneratorOnReason::AcCurrentHigh,
        GeneratorOnReason::ContactClosed,
        GeneratorOnReason::ManualOn,
        GeneratorOnReason::Exercise,
        GeneratorOnReason::NonQuietTime,
        GeneratorOnReason::ExternalOnViaAgs,
        GeneratorOnReason::ExternalOnViaGenerator,
        GeneratorOnReason::UnableToStop,
    ];
    for (raw, value) in expected.into_iter().enumerate() {
        assert_eq!(GeneratorOnReason::from_code(raw as u64), Some(value));
    }
    for raw in 11..=300 {
        assert_eq!(GeneratorOnReason::from_code(raw), None, "{raw}");
    }
    let expected = [
        GeneratorOffReason::NotOff,
        GeneratorOffReason::DcVoltageHigh,
        GeneratorOffReason::StateOfChargeHigh,
        GeneratorOffReason::AcCurrentLow,
        GeneratorOffReason::ContactOpened,
        GeneratorOffReason::ReachedAbsorption,
        GeneratorOffReason::ReachedFloat,
        GeneratorOffReason::ManualOff,
        GeneratorOffReason::MaxRunTime,
        GeneratorOffReason::MaxAutoCycle,
        GeneratorOffReason::ExerciseDone,
        GeneratorOffReason::QuietTime,
        GeneratorOffReason::ExternalOffViaAgs,
        GeneratorOffReason::SafeMode,
        GeneratorOffReason::ExternalOffViaGenerator,
        GeneratorOffReason::ExternalShutdown,
        GeneratorOffReason::AutoOff,
        GeneratorOffReason::Fault,
        GeneratorOffReason::UnableToStart,
    ];
    for (raw, value) in expected.into_iter().enumerate() {
        assert_eq!(GeneratorOffReason::from_code(raw as u64), Some(value));
    }
    for raw in 19..=300 {
        assert_eq!(GeneratorOffReason::from_code(raw), None, "{raw}");
    }
}

fn full_charger_status() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, 127507, "instance", 1);
    code(&mut p, 127507, "batteryInstance", 2);
    code(&mut p, 127507, "operatingState", 9);
    code(&mut p, 127507, "chargeMode", 3);
    code(&mut p, 127507, "enabled", 1);
    code(&mut p, 127507, "equalizationPending", 0);
    code(&mut p, 127507, "equalizationTimeRemaining", 5);
    p
}

fn read_charger_status(p: &[u8]) -> ChargerStatus {
    match typed(127507, p) {
        Some(Typed::ChargerStatus(v)) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn charger_status_has_every_field() {
    let v = read_charger_status(&full_charger_status());
    assert_eq!(v.instance, Some(1));
    assert_eq!(v.battery_instance, Some(2));
    assert_eq!(v.state, Some(ChargerState::Fault));
    assert_eq!(v.mode, Some(ChargerMode::Echo));
    assert_eq!(v.enabled, Some(true));
    assert_eq!(v.equalization_pending, Some(false));
    assert!(
        v.equalization_time_remaining
            .is_some_and(|x| (x - (300.0)).abs() < 1e-9),
        "equalization_time_remaining"
    );
}

#[test]
fn what_charger_status_does_not_know_is_absent() {
    let mut written = 0;
    for id in [
        "instance",
        "batteryInstance",
        "operatingState",
        "chargeMode",
        "enabled",
        "equalizationPending",
        "equalizationTimeRemaining",
    ] {
        let f = info(127507, id);
        for raw in [f.unknown, f.out_of_range, f.reserved]
            .into_iter()
            .flatten()
        {
            written += 1;
            let mut p = full_charger_status();
            write(
                &mut p,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw as u64,
            );
            let mut expected = read_charger_status(&full_charger_status());
            match id {
                "instance" => expected.instance = None,
                "batteryInstance" => expected.battery_instance = None,
                "operatingState" => expected.state = None,
                "chargeMode" => expected.mode = None,
                "enabled" => expected.enabled = None,
                "equalizationPending" => expected.equalization_pending = None,
                _ => expected.equalization_time_remaining = None,
            }
            assert_eq!(read_charger_status(&p), expected, "{id} {raw}");
        }
    }
    assert!(written >= 7, "{written}");
}

fn full_inverter_status() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, 127509, "instance", 1);
    code(&mut p, 127509, "acInstance", 2);
    code(&mut p, 127509, "dcInstance", 3);
    code(&mut p, 127509, "operatingState", 4);
    code(&mut p, 127509, "inverterEnable", 1);
    p
}

fn read_inverter_status(p: &[u8]) -> InverterStatus {
    match typed(127509, p) {
        Some(Typed::InverterStatus(v)) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn inverter_status_has_every_field() {
    let v = read_inverter_status(&full_inverter_status());
    assert_eq!(v.instance, Some(1));
    assert_eq!(v.ac_instance, Some(2));
    assert_eq!(v.dc_instance, Some(3));
    assert_eq!(v.state, Some(InverterState::Disabled));
    assert_eq!(v.enabled, Some(true));
}

#[test]
fn what_inverter_status_does_not_know_is_absent() {
    let mut written = 0;
    for id in [
        "instance",
        "acInstance",
        "dcInstance",
        "operatingState",
        "inverterEnable",
    ] {
        let f = info(127509, id);
        for raw in [f.unknown, f.out_of_range, f.reserved]
            .into_iter()
            .flatten()
        {
            written += 1;
            let mut p = full_inverter_status();
            write(
                &mut p,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw as u64,
            );
            let mut expected = read_inverter_status(&full_inverter_status());
            match id {
                "instance" => expected.instance = None,
                "acInstance" => expected.ac_instance = None,
                "dcInstance" => expected.dc_instance = None,
                "operatingState" => expected.state = None,
                _ => expected.enabled = None,
            }
            assert_eq!(read_inverter_status(&p), expected, "{id} {raw}");
        }
    }
    assert!(written >= 5, "{written}");
}

fn full_charger_configuration() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, 127510, "instance", 1);
    code(&mut p, 127510, "batteryInstance", 2);
    code(&mut p, 127510, "chargerEnableDisable", 1);
    code(&mut p, 127510, "chargeCurrentLimit", 50);
    code(&mut p, 127510, "chargingAlgorithm", 3);
    code(&mut p, 127510, "chargerMode", 1);
    code(&mut p, 127510, "estimatedTemperature", 2);
    code(&mut p, 127510, "equalizeOneTimeEnableDisable", 1);
    code(&mut p, 127510, "overChargeEnableDisable", 0);
    code(&mut p, 127510, "equalizeTime", 60);
    p
}

fn read_charger_configuration(p: &[u8]) -> ChargerConfiguration {
    match typed(127510, p) {
        Some(Typed::ChargerConfiguration(v)) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn charger_configuration_has_every_field() {
    let v = read_charger_configuration(&full_charger_configuration());
    assert_eq!(v.instance, Some(1));
    assert_eq!(v.battery_instance, Some(2));
    assert_eq!(v.enabled, Some(true));
    assert!(
        v.charge_current_limit
            .is_some_and(|x| (x - (0.5)).abs() < 1e-9),
        "charge_current_limit"
    );
    assert_eq!(v.algorithm, Some(ChargingAlgorithm::ThreeStage));
    assert_eq!(v.mode, Some(ChargerMode::Primary));
    assert_eq!(v.temperature, Some(DeviceTemperature::Hot));
    assert_eq!(v.equalize_once, Some(true));
    assert_eq!(v.overcharge, Some(false));
    assert!(
        v.equalize_time.is_some_and(|x| (x - (3600.0)).abs() < 1e-9),
        "equalize_time"
    );
}

#[test]
fn what_charger_configuration_does_not_know_is_absent() {
    let mut written = 0;
    for id in [
        "instance",
        "batteryInstance",
        "chargerEnableDisable",
        "chargeCurrentLimit",
        "chargingAlgorithm",
        "chargerMode",
        "estimatedTemperature",
        "equalizeOneTimeEnableDisable",
        "overChargeEnableDisable",
        "equalizeTime",
    ] {
        let f = info(127510, id);
        for raw in [f.unknown, f.out_of_range, f.reserved]
            .into_iter()
            .flatten()
        {
            written += 1;
            let mut p = full_charger_configuration();
            write(
                &mut p,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw as u64,
            );
            let mut expected = read_charger_configuration(&full_charger_configuration());
            match id {
                "instance" => expected.instance = None,
                "batteryInstance" => expected.battery_instance = None,
                "chargerEnableDisable" => expected.enabled = None,
                "chargeCurrentLimit" => expected.charge_current_limit = None,
                "chargingAlgorithm" => expected.algorithm = None,
                "chargerMode" => expected.mode = None,
                "estimatedTemperature" => expected.temperature = None,
                "equalizeOneTimeEnableDisable" => expected.equalize_once = None,
                "overChargeEnableDisable" => expected.overcharge = None,
                _ => expected.equalize_time = None,
            }
            assert_eq!(read_charger_configuration(&p), expected, "{id} {raw}");
        }
    }
    assert!(written >= 10, "{written}");
}

fn full_inverter_configuration() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, 127511, "instance", 1);
    code(&mut p, 127511, "acInstance", 2);
    code(&mut p, 127511, "dcInstance", 3);
    code(&mut p, 127511, "inverterEnableDisable", 1);
    code(&mut p, 127511, "inverterMode", 4);
    code(&mut p, 127511, "loadSenseEnableDisable", 0);
    code(&mut p, 127511, "loadSensePowerThreshold", 25);
    code(&mut p, 127511, "loadSenseInterval", 150);
    p
}

fn read_inverter_configuration(p: &[u8]) -> InverterConfiguration {
    match typed(127511, p) {
        Some(Typed::InverterConfiguration(v)) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn inverter_configuration_has_every_field() {
    let v = read_inverter_configuration(&full_inverter_configuration());
    assert_eq!(v.instance, Some(1));
    assert_eq!(v.ac_instance, Some(2));
    assert_eq!(v.dc_instance, Some(3));
    assert_eq!(v.enabled, Some(true));
    assert_eq!(v.mode, Some(InverterMode::ParallelSlave));
    assert_eq!(v.load_sense, Some(false));
    assert!(
        v.load_sense_threshold
            .is_some_and(|x| (x - (25.0)).abs() < 1e-9),
        "load_sense_threshold"
    );
    assert!(
        v.load_sense_interval
            .is_some_and(|x| (x - (1.5)).abs() < 1e-9),
        "load_sense_interval"
    );
}

#[test]
fn what_inverter_configuration_does_not_know_is_absent() {
    let mut written = 0;
    for id in [
        "instance",
        "acInstance",
        "dcInstance",
        "inverterEnableDisable",
        "inverterMode",
        "loadSenseEnableDisable",
        "loadSensePowerThreshold",
        "loadSenseInterval",
    ] {
        let f = info(127511, id);
        for raw in [f.unknown, f.out_of_range, f.reserved]
            .into_iter()
            .flatten()
        {
            written += 1;
            let mut p = full_inverter_configuration();
            write(
                &mut p,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw as u64,
            );
            let mut expected = read_inverter_configuration(&full_inverter_configuration());
            match id {
                "instance" => expected.instance = None,
                "acInstance" => expected.ac_instance = None,
                "dcInstance" => expected.dc_instance = None,
                "inverterEnableDisable" => expected.enabled = None,
                "inverterMode" => expected.mode = None,
                "loadSenseEnableDisable" => expected.load_sense = None,
                "loadSensePowerThreshold" => expected.load_sense_threshold = None,
                _ => expected.load_sense_interval = None,
            }
            assert_eq!(read_inverter_configuration(&p), expected, "{id} {raw}");
        }
    }
    assert!(written >= 8, "{written}");
}

fn full_ags_configuration() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, 127512, "instance", 1);
    code(&mut p, 127512, "generatorInstance", 2);
    code(&mut p, 127512, "agsMode", 2);
    p
}

fn read_ags_configuration(p: &[u8]) -> AgsConfiguration {
    match typed(127512, p) {
        Some(Typed::AgsConfiguration(v)) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn ags_configuration_has_every_field() {
    let v = read_ags_configuration(&full_ags_configuration());
    assert_eq!(v.instance, Some(1));
    assert_eq!(v.generator_instance, Some(2));
    assert_eq!(v.mode, Some(AgsMode::Automatic));
}

#[test]
fn what_ags_configuration_does_not_know_is_absent() {
    let mut written = 0;
    for id in ["instance", "generatorInstance", "agsMode"] {
        let f = info(127512, id);
        for raw in [f.unknown, f.out_of_range, f.reserved]
            .into_iter()
            .flatten()
        {
            written += 1;
            let mut p = full_ags_configuration();
            write(
                &mut p,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw as u64,
            );
            let mut expected = read_ags_configuration(&full_ags_configuration());
            match id {
                "instance" => expected.instance = None,
                "generatorInstance" => expected.generator_instance = None,
                _ => expected.mode = None,
            }
            assert_eq!(read_ags_configuration(&p), expected, "{id} {raw}");
        }
    }
    assert!(written >= 3, "{written}");
}

fn full_battery_configuration() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, 127513, "instance", 1);
    code(&mut p, 127513, "batteryType", 2);
    code(&mut p, 127513, "supportsEqualization", 1);
    code(&mut p, 127513, "nominalVoltage", 2);
    code(&mut p, 127513, "chemistry", 1);
    code(&mut p, 127513, "capacity", 200);
    code(&mut p, 127513, "temperatureCoefficient", 253);
    code(&mut p, 127513, "peukertExponent", 125);
    code(&mut p, 127513, "chargeEfficiencyFactor", 90);
    p
}

fn read_battery_configuration(p: &[u8]) -> BatteryConfiguration {
    match typed(127513, p) {
        Some(Typed::BatteryConfiguration(v)) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn battery_configuration_has_every_field() {
    let v = read_battery_configuration(&full_battery_configuration());
    assert_eq!(v.instance, Some(1));
    assert_eq!(v.battery_type, Some(BatteryType::Agm));
    assert_eq!(v.supports_equalization, Some(true));
    assert!(
        v.nominal_voltage.is_some_and(|x| (x - (24.0)).abs() < 1e-9),
        "nominal_voltage"
    );
    assert_eq!(v.chemistry, Some(BatteryChemistry::Lithium));
    assert!(
        v.capacity.is_some_and(|x| (x - (720_000.0)).abs() < 1e-9),
        "capacity"
    );
    assert!(
        v.temperature_coefficient
            .is_some_and(|x| (x - (-0.03)).abs() < 1e-9),
        "temperature_coefficient"
    );
    assert!(
        v.peukert_exponent
            .is_some_and(|x| (x - (1.25)).abs() < 1e-9),
        "peukert_exponent"
    );
    assert!(
        v.charge_efficiency
            .is_some_and(|x| (x - (0.9)).abs() < 1e-9),
        "charge_efficiency"
    );
}

#[test]
fn what_battery_configuration_does_not_know_is_absent() {
    let mut written = 0;
    for id in [
        "instance",
        "batteryType",
        "supportsEqualization",
        "nominalVoltage",
        "chemistry",
        "capacity",
        "temperatureCoefficient",
        "peukertExponent",
        "chargeEfficiencyFactor",
    ] {
        let f = info(127513, id);
        for raw in [f.unknown, f.out_of_range, f.reserved]
            .into_iter()
            .flatten()
        {
            written += 1;
            let mut p = full_battery_configuration();
            write(
                &mut p,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw as u64,
            );
            let mut expected = read_battery_configuration(&full_battery_configuration());
            match id {
                "instance" => expected.instance = None,
                "batteryType" => expected.battery_type = None,
                "supportsEqualization" => expected.supports_equalization = None,
                "nominalVoltage" => expected.nominal_voltage = None,
                "chemistry" => expected.chemistry = None,
                "capacity" => expected.capacity = None,
                "temperatureCoefficient" => expected.temperature_coefficient = None,
                "peukertExponent" => expected.peukert_exponent = None,
                _ => expected.charge_efficiency = None,
            }
            assert_eq!(read_battery_configuration(&p), expected, "{id} {raw}");
        }
    }
    assert!(written >= 9, "{written}");
}

fn full_ags_status() -> Vec<u8> {
    let mut p = blank(8);
    code(&mut p, 127514, "instance", 1);
    code(&mut p, 127514, "generatorInstance", 2);
    code(&mut p, 127514, "agsOperatingState", 9);
    code(&mut p, 127514, "generatorState", 11);
    code(&mut p, 127514, "generatorOnReason", 10);
    code(&mut p, 127514, "generatorOffReason", 18);
    p
}

fn read_ags_status(p: &[u8]) -> AgsStatus {
    match typed(127514, p) {
        Some(Typed::AgsStatus(v)) => v,
        other => panic!("{other:?}"),
    }
}

#[test]
fn ags_status_has_every_field() {
    let v = read_ags_status(&full_ags_status());
    assert_eq!(v.instance, Some(1));
    assert_eq!(v.generator_instance, Some(2));
    assert_eq!(v.state, Some(AgsOperatingState::NotOperating));
    assert_eq!(v.generator, Some(GeneratorState::CrankDelay));
    assert_eq!(v.on_reason, Some(GeneratorOnReason::UnableToStop));
    assert_eq!(v.off_reason, Some(GeneratorOffReason::UnableToStart));
}

#[test]
fn what_ags_status_does_not_know_is_absent() {
    let mut written = 0;
    for id in [
        "instance",
        "generatorInstance",
        "agsOperatingState",
        "generatorState",
        "generatorOnReason",
        "generatorOffReason",
    ] {
        let f = info(127514, id);
        for raw in [f.unknown, f.out_of_range, f.reserved]
            .into_iter()
            .flatten()
        {
            written += 1;
            let mut p = full_ags_status();
            write(
                &mut p,
                usize::from(f.bit_offset),
                usize::from(f.bit_length),
                raw as u64,
            );
            let mut expected = read_ags_status(&full_ags_status());
            match id {
                "instance" => expected.instance = None,
                "generatorInstance" => expected.generator_instance = None,
                "agsOperatingState" => expected.state = None,
                "generatorState" => expected.generator = None,
                "generatorOnReason" => expected.on_reason = None,
                _ => expected.off_reason = None,
            }
            assert_eq!(read_ags_status(&p), expected, "{id} {raw}");
        }
    }
    assert!(written >= 6, "{written}");
}

#[test]
fn a_short_payload_has_only_what_it_holds() {
    assert_eq!(
        read_charger_status(&full_charger_status()[..5]).equalization_time_remaining,
        None
    );
    assert_eq!(
        read_charger_status(&full_charger_status()[..1]).battery_instance,
        None
    );
    assert_eq!(
        read_inverter_status(&full_inverter_status()[..3]).state,
        None
    );
    assert_eq!(
        read_charger_configuration(&full_charger_configuration()[..7]).equalize_time,
        None
    );
    assert_eq!(
        read_inverter_configuration(&full_inverter_configuration()[..7]).load_sense_interval,
        None
    );
    assert_eq!(
        read_ags_configuration(&full_ags_configuration()[..2]).mode,
        None
    );
    assert_eq!(
        read_battery_configuration(&full_battery_configuration()[..7]).charge_efficiency,
        None
    );
    assert_eq!(read_ags_status(&full_ags_status()[..4]).off_reason, None);
}

#[test]
fn the_ratios_are_within_zero_and_one() {
    for (raw, expected) in [(0, Some(0.0)), (100, Some(1.0)), (101, None)] {
        let mut p = full_charger_configuration();
        code(&mut p, 127510, "chargeCurrentLimit", raw);
        assert_eq!(
            read_charger_configuration(&p).charge_current_limit,
            expected
        );
    }
    for (raw, expected) in [(0, Some(0.0)), (100, Some(1.0)), (101, None), (255, None)] {
        let mut p = full_battery_configuration();
        code(&mut p, 127513, "chargeEfficiencyFactor", raw);
        assert_eq!(read_battery_configuration(&p).charge_efficiency, expected);
    }
}

#[test]
fn every_nominal_voltage_of_the_table() {
    for (raw, expected) in [6.0, 12.0, 24.0, 32.0, 36.0, 42.0, 48.0]
        .into_iter()
        .enumerate()
    {
        let mut p = full_battery_configuration();
        code(&mut p, 127513, "nominalVoltage", raw as u64);
        assert_eq!(
            read_battery_configuration(&p).nominal_voltage,
            Some(expected)
        );
    }
    for raw in 7..=15 {
        let mut p = full_battery_configuration();
        code(&mut p, 127513, "nominalVoltage", raw);
        assert_eq!(read_battery_configuration(&p).nominal_voltage, None);
    }
}

#[test]
fn every_length_and_fill_decodes_without_a_panic() {
    for len in 0..=16 {
        for fill in [0x00, 0x01, 0x7F, 0x80, 0xAA, 0xFF] {
            for pgn in [127507, 127509, 127510, 127511, 127512, 127513, 127514] {
                let _ = typed(pgn, &vec![fill; len]);
            }
        }
    }
}
