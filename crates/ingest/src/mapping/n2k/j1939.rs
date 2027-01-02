//! The values and fault codes of J1939 messages (SPEC-0196). Nothing here panics on any value.

use std::f64::consts::TAU;

use engine_api::{EnginePart, Fault, FaultReport, Priority};

use crate::mapping::{Read, code, number};
use crate::n2k::typed::messages::Named;
use crate::n2k::typed::messages::{ActiveTroubleCodes, ActiveTroubleCodesItem, Message as J1939};

/// The message that lists the active fault codes.
pub(super) const FAULTS: u32 = 65_226;

/// The PGNs that fill paths or raise alerts.
pub(crate) const PGNS: [u32; 11] = [
    61_443, 61_444, 61_445, 65_253, 65_257, 65_262, 65_263, 65_266, 65_270, 65_271, 65_272,
];

/// The most codes of one message that are taken.
const MAX_FAULTS: usize = 32;

/// The source addresses of the second engine and transmission, and of the two transmissions.
const SECOND: [u8; 2] = [1, 4];
const TRANSMISSIONS: [u8; 2] = [3, 4];

/// The engine of a device that has named none: by its address.
pub(super) fn instance_of_address(address: u8) -> u8 {
    u8::from(SECOND.contains(&address))
}

/// The greatest gear number that is a gear; above it are states such as park.
const MAX_GEAR: f64 = 125.0;

/// Each path under `propulsion.engine{n}` of the message and what it finds there.
pub(super) fn values(message: &J1939) -> Vec<(&'static str, Read)> {
    match message {
        J1939::Ecu2(m) => vec![("engineLoad", number(m.engine_load_at_current_speed))],
        J1939::Ecu1(m) => vec![
            (
                "revolutions",
                number(m.engine_rpm.map(|radians| radians / TAU)),
            ),
            ("engineTorque", number(m.actual_engine_percent_torque)),
        ],
        J1939::ElectronicTransmissionController2(m) => vec![(
            "transmission.gear",
            match m.transmission_current_gear {
                Some(gear) if gear < 0.0 => code("Reverse"),
                Some(0.0) => code("Neutral"),
                Some(gear) if gear <= MAX_GEAR => code("Forward"),
                _ => Read::Absent,
            },
        )],
        J1939::EngineHours(m) => vec![("runTime", number(m.engine_total_hours_of_operation))],
        J1939::FuelConsumptionLiquid1(m) => vec![("fuel.used", number(m.engine_trip_fuel))],
        J1939::EngineTemp1(m) => vec![
            ("temperature", number(m.engine_coolant_temp)),
            ("oilTemperature", number(m.engine_oil_temp)),
        ],
        J1939::EngineFluidLevelPressure1(m) => vec![
            ("oilPressure", number(m.engine_oil_pressure)),
            ("fuel.pressure", number(m.engine_fuel_delivery_pressure)),
            ("coolantPressure", number(m.engine_coolant_pressure)),
        ],
        J1939::FuelEconomy(m) => vec![("fuel.rate", number(m.fuel_rate))],
        J1939::InletExhaustConditions(m) => vec![
            ("boostPressure", number(m.boost_pressure)),
            ("intakeManifoldTemperature", number(m.intake_manifold_temp)),
            ("exhaustTemperature", number(m.exhaust_gas_temperature)),
        ],
        J1939::VehicleElectricalPower(m) => {
            vec![("alternatorVoltage", number(m.charging_system_potential))]
        }
        J1939::TransmissionFluids1(m) => vec![
            (
                "transmission.oilPressure",
                number(m.transmission1_oil_pressure),
            ),
            (
                "transmission.oilTemperature",
                number(m.transmission1_oil_temperature1),
            ),
        ],
        _ => Vec::new(),
    }
}

/// What a 65226 lists, of the engine `instance`, from the device at `address`; `None` for a message
/// with no code that can be read, which says nothing of what is wrong.
pub(super) fn faults(
    message: &ActiveTroubleCodes,
    address: u8,
    instance: u8,
) -> Option<FaultReport> {
    let said = message
        .items
        .iter()
        .any(|item| fault(item).is_some() || no_fault(item));
    if !said {
        return None;
    }
    let part = if TRANSMISSIONS.contains(&address) {
        EnginePart::Transmission
    } else {
        EnginePart::Engine
    };
    let red_stop = message
        .red_stop_lamp_status
        .is_some_and(|lamp| lamp.code == 1);
    Some(FaultReport {
        part,
        instance,
        priority: if red_stop {
            Priority::Alarm
        } else {
            Priority::Warning
        },
        faults: message
            .items
            .iter()
            .filter_map(fault)
            .take(MAX_FAULTS)
            .collect(),
    })
}

/// SPN 0 with FMI 0: the device says that nothing is wrong.
fn no_fault(item: &ActiveTroubleCodesItem) -> bool {
    matches!((item.spn, item.fmi), (Some(Named { code: 0, .. }), Some(0)))
}

/// One code; `None` for "no fault" and for padding.
fn fault(item: &ActiveTroubleCodesItem) -> Option<Fault> {
    let failure = u32::try_from(item.fmi?).ok()?;
    let Some(spn) = item.spn else {
        // The older layout has no readable number; 31 with none is how padding reads.
        return (failure < 31).then(|| Fault {
            code: (1 << 24) + failure,
            text: format!("Unknown code, FMI {failure}"),
        });
    };
    let number = u32::try_from(spn.code).ok()?;
    if number == 0 && failure == 0 {
        return None;
    }
    let text = match spn.name {
        Some(name) => format!("{name} (SPN {number}, FMI {failure})"),
        None => format!("SPN {number}, FMI {failure}"),
    };
    Some(Fault {
        code: number * 32 + failure,
        text,
    })
}
