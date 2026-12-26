//! Tests for SPEC-0036. Payloads are built from the vendored layouts (`pgn::definitions`), never from a
//! second copy of them.

use core::f64::consts::PI;

use super::*;
use crate::n2k::typed::tests::hand_written;
use crate::n2k::typed::tests::{blank, code, info, near, set, unknown};
use crate::n2k::typed::{Typed, typed};

const RAPID: u32 = 127488;
const DYNAMIC: u32 = 127489;
const FLUID: u32 = 127505;
const DC: u32 = 127506;
const BATTERY: u32 = 127508;

fn rapid(p: &[u8]) -> EngineRapid {
    match typed(RAPID, p) {
        Some(Typed::EngineRapid(v)) => v,
        other => panic!("expected 127488, got {other:?}"),
    }
}

fn dynamic(p: &[u8]) -> EngineDynamic {
    match typed(DYNAMIC, p) {
        Some(Typed::EngineDynamic(v)) => v,
        other => panic!("expected 127489, got {other:?}"),
    }
}

fn fluid(p: &[u8]) -> FluidLevel {
    match typed(FLUID, p) {
        Some(Typed::FluidLevel(v)) => v,
        other => panic!("expected 127505, got {other:?}"),
    }
}

fn dc(p: &[u8]) -> DcStatus {
    match typed(DC, p) {
        Some(Typed::DcStatus(v)) => v,
        other => panic!("expected 127506, got {other:?}"),
    }
}

fn battery(p: &[u8]) -> Battery {
    match typed(BATTERY, p) {
        Some(Typed::Battery(v)) => v,
        other => panic!("expected 127508, got {other:?}"),
    }
}

/// The length of the payload of each PGN.
fn length(pgn: u32) -> usize {
    match pgn {
        DYNAMIC => 26,
        DC => 11,
        _ => 8,
    }
}

/// Sets a field to the raw value the database gives for `what`; `false` when it gives none for the field.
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

// ---- criterion 1

#[test]
fn each_pgn_gives_its_own_variant() {
    assert!(matches!(typed(RAPID, &[0; 8]), Some(Typed::EngineRapid(_))));
    assert!(matches!(
        typed(DYNAMIC, &[0; 26]),
        Some(Typed::EngineDynamic(_))
    ));
    assert!(matches!(typed(FLUID, &[0; 8]), Some(Typed::FluidLevel(_))));
    assert!(matches!(typed(DC, &[0; 11]), Some(Typed::DcStatus(_))));
    assert!(matches!(typed(BATTERY, &[0; 8]), Some(Typed::Battery(_))));
    // The neighbours are not in the table.
    for pgn in [127487, 129045, 130060, 130061] {
        assert_eq!(hand_written(pgn, &[0; 11]), None, "{pgn}");
    }
}

// ---- criteria 2 to 7

#[test]
fn the_rapid_engine_message() {
    let mut p = blank(8);
    code(&mut p, RAPID, "instance", 1);
    set(&mut p, RAPID, "speed", 1500.0);
    set(&mut p, RAPID, "boostPressure", 150_000.0);
    set(&mut p, RAPID, "tiltTrim", -25.0);
    let v = rapid(&p);
    assert_eq!(v.instance, Some(1));
    assert!(near(v.speed.unwrap(), 1500.0 * PI / 30.0));
    assert!(near(v.boost_pressure.unwrap(), 150_000.0));
    assert!(near(v.tilt_trim.unwrap(), -0.25));
}

#[test]
fn the_dynamic_engine_message() {
    let mut p = blank(26);
    code(&mut p, DYNAMIC, "instance", 0);
    set(&mut p, DYNAMIC, "oilPressure", 300_000.0);
    set(&mut p, DYNAMIC, "oilTemperature", 363.1);
    set(&mut p, DYNAMIC, "temperature", 355.15);
    set(&mut p, DYNAMIC, "alternatorPotential", 13.8);
    set(&mut p, DYNAMIC, "fuelRate", 18.0);
    set(&mut p, DYNAMIC, "totalEngineHours", 7200.0);
    set(&mut p, DYNAMIC, "coolantPressure", 100_000.0);
    set(&mut p, DYNAMIC, "fuelPressure", 400_000.0);
    code(&mut p, DYNAMIC, "discreteStatus1", 0b100);
    code(&mut p, DYNAMIC, "discreteStatus2", 0b1);
    set(&mut p, DYNAMIC, "engineLoad", 60.0);
    set(&mut p, DYNAMIC, "engineTorque", -10.0);
    let v = dynamic(&p);
    assert_eq!(v.instance, Some(0));
    assert!(near(v.oil_pressure.unwrap(), 300_000.0));
    assert!(near(v.oil_temperature.unwrap(), 363.1));
    assert!(near(v.temperature.unwrap(), 355.15));
    assert!(near(v.alternator_potential.unwrap(), 13.8));
    assert!(near(v.fuel_rate.unwrap(), 18.0 / 1000.0 / 3600.0));
    assert!(near(v.total_hours.unwrap(), 7200.0));
    assert!(near(v.coolant_pressure.unwrap(), 100_000.0));
    assert!(near(v.fuel_pressure.unwrap(), 400_000.0));
    assert_eq!(
        v.status1.unwrap().flags(),
        vec![EngineWarning::LowOilPressure]
    );
    assert_eq!(
        v.status2.unwrap().flags(),
        vec![EngineCondition::WarningLevel1]
    );
    assert!(near(v.load.unwrap(), 0.6));
    assert!(near(v.torque.unwrap(), -0.1));
}

#[test]
fn a_fluid_level() {
    let mut p = blank(8);
    set(&mut p, FLUID, "instance", 2.0);
    code(&mut p, FLUID, "type", 1);
    set(&mut p, FLUID, "level", 62.5);
    set(&mut p, FLUID, "capacity", 200.0);
    let v = fluid(&p);
    assert_eq!(v.instance, Some(2));
    assert_eq!(v.fluid, Some(FluidType::FreshWater));
    assert!(near(v.level.unwrap(), 0.625));
    assert!(near(v.capacity.unwrap(), 0.2));
}

#[test]
fn a_dc_status() {
    let mut p = blank(11);
    set(&mut p, DC, "instance", 1.0);
    code(&mut p, DC, "dcType", 0);
    set(&mut p, DC, "stateOfCharge", 80.0);
    set(&mut p, DC, "stateOfHealth", 95.0);
    set(&mut p, DC, "timeRemaining", 7200.0);
    set(&mut p, DC, "rippleVoltage", 0.05);
    set(&mut p, DC, "remainingCapacity", 100.0);
    let v = dc(&p);
    assert_eq!(v.instance, Some(1));
    assert_eq!(v.dc_type, Some(DcType::Battery));
    assert!(near(v.state_of_charge.unwrap(), 0.8));
    assert!(near(v.state_of_health.unwrap(), 0.95));
    assert!(near(v.time_remaining.unwrap(), 7200.0));
    assert!(near(v.ripple_voltage.unwrap(), 0.05));
    assert!(near(v.remaining_capacity.unwrap(), 360_000.0));
}

#[test]
fn a_battery() {
    let mut p = blank(8);
    set(&mut p, BATTERY, "instance", 3.0);
    set(&mut p, BATTERY, "voltage", 12.65);
    set(&mut p, BATTERY, "current", -4.5);
    set(&mut p, BATTERY, "temperature", 291.15);
    let v = battery(&p);
    assert_eq!(v.instance, Some(3));
    assert!(near(v.voltage.unwrap(), 12.65));
    assert!(near(v.current.unwrap(), -4.5), "the sign is kept");
    assert!(near(v.temperature.unwrap(), 291.15));
    set(&mut p, BATTERY, "current", 12.0);
    assert!(near(battery(&p).current.unwrap(), 12.0));
}

// ---- criterion 4

#[test]
fn every_warning_bit_is_its_own_flag() {
    for (bit, warning) in EngineWarning::ALL.into_iter().enumerate() {
        assert_eq!(warning as usize, bit, "{warning:?} is bit {bit}");
        let status = EngineStatus1(1 << bit);
        assert_eq!(status.bits(), 1 << bit);
        assert!(status.contains(warning), "{warning:?}");
        assert_eq!(status.flags(), vec![warning], "{warning:?}");
        for other in EngineWarning::ALL.into_iter().filter(|w| *w != warning) {
            assert!(!status.contains(other), "{warning:?} is not {other:?}");
        }
        // The same bit through a message.
        let mut p = blank(26);
        code(&mut p, DYNAMIC, "discreteStatus1", 1 << bit);
        assert_eq!(dynamic(&p).status1, Some(status));
    }
    assert_eq!(EngineStatus1(0).flags(), vec![]);
    assert_eq!(
        EngineStatus1(0b101).flags(),
        vec![EngineWarning::CheckEngine, EngineWarning::LowOilPressure]
    );
}

#[test]
fn every_condition_bit_is_its_own_flag_and_higher_bits_are_only_in_the_bits() {
    for (bit, condition) in EngineCondition::ALL.into_iter().enumerate() {
        assert_eq!(condition as usize, bit, "{condition:?} is bit {bit}");
        let status = EngineStatus2(1 << bit);
        assert!(status.contains(condition), "{condition:?}");
        assert_eq!(status.flags(), vec![condition], "{condition:?}");
        for other in EngineCondition::ALL.into_iter().filter(|c| *c != condition) {
            assert!(!status.contains(other));
        }
    }
    for bit in 8..16 {
        let status = EngineStatus2(1 << bit);
        assert_eq!(status.bits(), 1 << bit);
        assert_eq!(status.flags(), vec![], "bit {bit} has no name");
    }
    assert_eq!(EngineStatus2(0).flags(), vec![]);
    assert_eq!(
        EngineStatus2(0b1000_0001).flags(),
        vec![
            EngineCondition::WarningLevel1,
            EngineCondition::EngineShuttingDown
        ]
    );
}

#[test]
fn a_status_of_all_clear_is_known_and_an_all_ones_status_is_kept_as_sent() {
    let mut p = blank(26);
    let v = dynamic(&p);
    assert_eq!(v.status1, Some(EngineStatus1(0)));
    assert_eq!(v.status2, Some(EngineStatus2(0)));
    code(&mut p, DYNAMIC, "discreteStatus1", 0xFFFF);
    code(&mut p, DYNAMIC, "discreteStatus2", 0xFFFF);
    let v = dynamic(&p);
    assert_eq!(v.status1.unwrap().flags(), EngineWarning::ALL.to_vec());
    assert_eq!(v.status2.unwrap().flags(), EngineCondition::ALL.to_vec());
    assert_eq!(v.status2.unwrap().bits(), 0xFFFF);
}

// ---- criterion 10

#[test]
fn every_code_of_the_lookups_has_its_name() {
    use FluidType::*;
    for (code, name) in [Fuel, FreshWater, GrayWater, LiveWell, Oil, BlackWater]
        .into_iter()
        .enumerate()
    {
        assert_eq!(FluidType::from_code(code as u64), Some(name), "{code}");
    }
    assert_eq!(FluidType::from_code(6), None);
    assert_eq!(FluidType::from_code(15), None);
    use DcType::*;
    for (code, name) in [Battery, Alternator, Convertor, SolarCell, WindGenerator]
        .into_iter()
        .enumerate()
    {
        assert_eq!(DcType::from_code(code as u64), Some(name), "{code}");
    }
    assert_eq!(DcType::from_code(5), None);
    assert_eq!(DcType::from_code(255), None);
}

#[test]
fn a_code_outside_the_table_keeps_the_values() {
    let mut p = blank(8);
    set(&mut p, FLUID, "level", 50.0);
    code(&mut p, FLUID, "type", 9);
    let v = fluid(&p);
    assert_eq!(v.fluid, None);
    assert!(near(v.level.unwrap(), 0.5));
    unknown(&mut p, FLUID, "type");
    assert_eq!(fluid(&p).fluid, None);

    let mut p = blank(11);
    set(&mut p, DC, "stateOfCharge", 50.0);
    code(&mut p, DC, "dcType", 77);
    let v = dc(&p);
    assert_eq!(v.dc_type, None);
    assert!(near(v.state_of_charge.unwrap(), 0.5));
}

// ---- criterion 8

type Getter = fn(&Typed) -> Option<f64>;

/// Every quantity: the PGN, the field, a value in the database's unit that is in range, and what reads it.
fn quantities() -> Vec<(u32, &'static str, f64, Getter)> {
    fn g(f: fn(&Typed) -> Option<f64>) -> Getter {
        f
    }
    vec![
        (
            RAPID,
            "instance",
            2.0,
            g(|t| match t {
                Typed::EngineRapid(v) => v.instance.map(f64::from),
                _ => None,
            }),
        ),
        (
            RAPID,
            "speed",
            1500.0,
            g(|t| match t {
                Typed::EngineRapid(v) => v.speed,
                _ => None,
            }),
        ),
        (
            RAPID,
            "boostPressure",
            1000.0,
            g(|t| match t {
                Typed::EngineRapid(v) => v.boost_pressure,
                _ => None,
            }),
        ),
        (
            RAPID,
            "tiltTrim",
            20.0,
            g(|t| match t {
                Typed::EngineRapid(v) => v.tilt_trim,
                _ => None,
            }),
        ),
        (
            DYNAMIC,
            "instance",
            1.0,
            g(|t| match t {
                Typed::EngineDynamic(v) => v.instance.map(f64::from),
                _ => None,
            }),
        ),
        (
            DYNAMIC,
            "oilPressure",
            300_000.0,
            g(|t| match t {
                Typed::EngineDynamic(v) => v.oil_pressure,
                _ => None,
            }),
        ),
        (
            DYNAMIC,
            "oilTemperature",
            350.0,
            g(|t| match t {
                Typed::EngineDynamic(v) => v.oil_temperature,
                _ => None,
            }),
        ),
        (
            DYNAMIC,
            "temperature",
            340.0,
            g(|t| match t {
                Typed::EngineDynamic(v) => v.temperature,
                _ => None,
            }),
        ),
        (
            DYNAMIC,
            "alternatorPotential",
            13.5,
            g(|t| match t {
                Typed::EngineDynamic(v) => v.alternator_potential,
                _ => None,
            }),
        ),
        (
            DYNAMIC,
            "fuelRate",
            12.0,
            g(|t| match t {
                Typed::EngineDynamic(v) => v.fuel_rate,
                _ => None,
            }),
        ),
        (
            DYNAMIC,
            "totalEngineHours",
            3600.0,
            g(|t| match t {
                Typed::EngineDynamic(v) => v.total_hours,
                _ => None,
            }),
        ),
        (
            DYNAMIC,
            "coolantPressure",
            100_000.0,
            g(|t| match t {
                Typed::EngineDynamic(v) => v.coolant_pressure,
                _ => None,
            }),
        ),
        (
            DYNAMIC,
            "fuelPressure",
            400_000.0,
            g(|t| match t {
                Typed::EngineDynamic(v) => v.fuel_pressure,
                _ => None,
            }),
        ),
        (
            DYNAMIC,
            "engineLoad",
            50.0,
            g(|t| match t {
                Typed::EngineDynamic(v) => v.load,
                _ => None,
            }),
        ),
        (
            DYNAMIC,
            "engineTorque",
            30.0,
            g(|t| match t {
                Typed::EngineDynamic(v) => v.torque,
                _ => None,
            }),
        ),
        (
            FLUID,
            "instance",
            3.0,
            g(|t| match t {
                Typed::FluidLevel(v) => v.instance.map(f64::from),
                _ => None,
            }),
        ),
        (
            FLUID,
            "level",
            40.0,
            g(|t| match t {
                Typed::FluidLevel(v) => v.level,
                _ => None,
            }),
        ),
        (
            FLUID,
            "capacity",
            100.0,
            g(|t| match t {
                Typed::FluidLevel(v) => v.capacity,
                _ => None,
            }),
        ),
        (
            DC,
            "instance",
            4.0,
            g(|t| match t {
                Typed::DcStatus(v) => v.instance.map(f64::from),
                _ => None,
            }),
        ),
        (
            DC,
            "stateOfCharge",
            70.0,
            g(|t| match t {
                Typed::DcStatus(v) => v.state_of_charge,
                _ => None,
            }),
        ),
        (
            DC,
            "stateOfHealth",
            90.0,
            g(|t| match t {
                Typed::DcStatus(v) => v.state_of_health,
                _ => None,
            }),
        ),
        (
            DC,
            "timeRemaining",
            3600.0,
            g(|t| match t {
                Typed::DcStatus(v) => v.time_remaining,
                _ => None,
            }),
        ),
        (
            DC,
            "rippleVoltage",
            0.1,
            g(|t| match t {
                Typed::DcStatus(v) => v.ripple_voltage,
                _ => None,
            }),
        ),
        (
            DC,
            "remainingCapacity",
            50.0,
            g(|t| match t {
                Typed::DcStatus(v) => v.remaining_capacity,
                _ => None,
            }),
        ),
        (
            BATTERY,
            "instance",
            5.0,
            g(|t| match t {
                Typed::Battery(v) => v.instance.map(f64::from),
                _ => None,
            }),
        ),
        (
            BATTERY,
            "voltage",
            12.5,
            g(|t| match t {
                Typed::Battery(v) => v.voltage,
                _ => None,
            }),
        ),
        (
            BATTERY,
            "current",
            -3.0,
            g(|t| match t {
                Typed::Battery(v) => v.current,
                _ => None,
            }),
        ),
        (
            BATTERY,
            "temperature",
            295.0,
            g(|t| match t {
                Typed::Battery(v) => v.temperature,
                _ => None,
            }),
        ),
    ]
}

fn filled(pgn: u32) -> Vec<u8> {
    let mut p = blank(length(pgn));
    for (number, id, value, _) in quantities().into_iter().filter(|q| q.0 == pgn) {
        set(&mut p, number, id, value);
    }
    p
}

fn read(pgn: u32, p: &[u8]) -> Vec<(&'static str, Option<f64>)> {
    let t = typed(pgn, p).expect("a typed message");
    quantities()
        .into_iter()
        .filter(|q| q.0 == pgn)
        .map(|(_, id, _, get)| (id, get(&t)))
        .collect()
}

#[test]
fn unknown_out_of_range_and_reserved_quantities_are_absent() {
    for (pgn, id, _, _) in quantities() {
        let base = read(pgn, &filled(pgn));
        assert!(
            base.iter().all(|(_, v)| v.is_some()),
            "{pgn}: the filled payload has every quantity: {base:?}"
        );
        let mut tried = 0;
        for what in ["unknown", "out of range", "reserved"] {
            let mut p = filled(pgn);
            if !special(&mut p, pgn, id, what) {
                continue;
            }
            tried += 1;
            for ((name, value), (_, was)) in read(pgn, &p).iter().zip(&base) {
                if *name == id {
                    assert_eq!(*value, None, "{pgn} {id} {what}");
                } else {
                    assert_eq!(
                        value, was,
                        "{pgn} {name} must not change when {id} is {what}"
                    );
                }
            }
        }
        assert!(tried >= 1, "{pgn} {id} has no special value to test");
    }
}

#[test]
fn a_short_payload_has_absent_fields() {
    for pgn in [RAPID, DYNAMIC, FLUID, DC, BATTERY] {
        let got = read(pgn, &[]);
        assert!(got.iter().all(|(_, v)| v.is_none()), "{pgn}: {got:?}");
    }
    // The status words are absent when their bits are not all there.
    assert_eq!(dynamic(&[]).status1, None);
    assert_eq!(dynamic(&[]).status2, None);
    let full = filled(DYNAMIC);
    assert_eq!(dynamic(&full[..21]).status1, None);
    assert_eq!(dynamic(&full[..22]).status1, Some(EngineStatus1(0)));
    assert_eq!(dynamic(&full[..22]).status2, None);
    // What is complete is kept.
    let battery_short = battery(&filled(BATTERY)[..4]);
    assert_eq!(battery_short.instance, Some(5));
    assert!(battery_short.voltage.is_some());
    assert_eq!(battery_short.current, None);
    assert_eq!(battery_short.temperature, None);
}

// ---- criterion 9

#[test]
fn a_ratio_must_be_in_its_range() {
    let rapid_trim = |percent: f64| {
        let mut p = blank(8);
        set(&mut p, RAPID, "tiltTrim", percent);
        rapid(&p).tilt_trim
    };
    assert_eq!(rapid_trim(100.0), Some(1.0));
    assert_eq!(rapid_trim(-100.0), Some(-1.0));
    assert_eq!(rapid_trim(101.0), None);
    assert_eq!(rapid_trim(-101.0), None);

    let torque = |percent: f64| {
        let mut p = blank(26);
        set(&mut p, DYNAMIC, "engineTorque", percent);
        dynamic(&p).torque
    };
    assert_eq!(torque(100.0), Some(1.0));
    assert_eq!(torque(-100.0), Some(-1.0));
    assert_eq!(torque(101.0), None);
    assert_eq!(torque(-101.0), None);

    let load = |percent: f64| {
        let mut p = blank(26);
        set(&mut p, DYNAMIC, "engineLoad", percent);
        dynamic(&p).load
    };
    assert_eq!(load(0.0), Some(0.0));
    assert_eq!(load(100.0), Some(1.0));
    assert_eq!(load(101.0), None);
    assert_eq!(load(-1.0), None);

    let level = |percent: f64| {
        let mut p = blank(8);
        set(&mut p, FLUID, "level", percent);
        fluid(&p).level
    };
    assert_eq!(level(0.0), Some(0.0));
    // 100 percent is raw 25000 at 0.004: the product is not exact and the limit is kept.
    assert_eq!(level(100.0), Some(1.0));
    assert_eq!(level(100.004), None);
    assert_eq!(level(-0.004), None);
    assert_eq!(level(131.0), None);

    let charge = |percent: f64| {
        let mut p = blank(11);
        set(&mut p, DC, "stateOfCharge", percent);
        dc(&p).state_of_charge
    };
    assert_eq!(charge(0.0), Some(0.0));
    assert_eq!(charge(100.0), Some(1.0));
    assert_eq!(charge(101.0), None);
    assert_eq!(charge(200.0), None);

    let health = |percent: f64| {
        let mut p = blank(11);
        set(&mut p, DC, "stateOfHealth", percent);
        dc(&p).state_of_health
    };
    assert_eq!(health(100.0), Some(1.0));
    assert_eq!(health(101.0), None);
}

#[test]
fn a_value_without_a_range_is_kept() {
    // Decision 3: a current, an alternator potential and a fuel rate may be negative as sent.
    let mut p = blank(26);
    set(&mut p, DYNAMIC, "alternatorPotential", -2.5);
    set(&mut p, DYNAMIC, "fuelRate", -1.0);
    let v = dynamic(&p);
    assert!(near(v.alternator_potential.unwrap(), -2.5));
    assert!(near(v.fuel_rate.unwrap(), -1.0 / 1000.0 / 3600.0));
}
