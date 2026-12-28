//! The paths of engines, tanks and batteries, which carry the instance a message names (SPEC-0092).
//! Nothing here panics on any value.

use std::f64::consts::TAU;

use crate::mapping::{Read, code, number};
use crate::n2k::typed::{DcType, FluidType, Gear, Typed};

/// Instances from this one on fill nothing: they come from the bus, and the store's keys are limited
/// (SPEC-0092, Decision 2).
pub(super) const INSTANCES: u8 = 16;

/// Whether these messages can fill a path that begins like this one.
pub(in crate::mapping) fn may_fill(path: &str) -> bool {
    ["propulsion.", "tanks.", "electrical.batteries."]
        .iter()
        .any(|start| path.starts_with(start))
}

/// The PGNs that fill these paths.
pub(in crate::mapping) const PGNS: [u32; 6] =
    [127_488, 127_489, 127_493, 127_505, 127_506, 127_508];

/// The instance a message of these PGNs names, when it is one of them.
pub(super) fn instance(message: &Typed) -> Option<u8> {
    match message {
        Typed::EngineRapid(v) => v.instance,
        Typed::EngineDynamic(v) => v.instance,
        Typed::Transmission(v) => v.instance,
        Typed::FluidLevel(v) => v.instance,
        Typed::DcStatus(v) => v.instance,
        Typed::Battery(v) => v.instance,
        _ => None,
    }
}

/// Each path of the message and what it finds there. None without an instance.
pub(super) fn values(message: &Typed) -> Vec<(String, Read)> {
    let Some(n) = instance(message).filter(|n| *n < INSTANCES) else {
        return Vec::new();
    };
    let engine = format!("propulsion.engine{n}");
    let battery = format!("electrical.batteries.{n}");
    let (prefix, fields): (String, Vec<(&str, Read)>) = match message {
        Typed::EngineRapid(v) => (
            engine,
            vec![
                ("revolutions", number(v.speed.map(|radians| radians / TAU))),
                ("boostPressure", number(v.boost_pressure)),
                ("drive.trimState", number(v.tilt_trim)),
            ],
        ),
        Typed::EngineDynamic(v) => (
            engine,
            vec![
                ("oilPressure", number(v.oil_pressure)),
                ("oilTemperature", number(v.oil_temperature)),
                ("temperature", number(v.temperature)),
                ("alternatorVoltage", number(v.alternator_potential)),
                ("fuel.rate", number(v.fuel_rate)),
                ("fuel.pressure", number(v.fuel_pressure)),
                ("runTime", number(v.total_hours)),
                ("coolantPressure", number(v.coolant_pressure)),
                ("engineLoad", number(v.load)),
                ("engineTorque", number(v.torque)),
            ],
        ),
        Typed::Transmission(v) => (
            format!("{engine}.transmission"),
            vec![
                ("gear", v.gear.map_or(Read::Absent, |gear| code(word(gear)))),
                ("oilPressure", number(v.oil_pressure)),
                ("oilTemperature", number(v.oil_temperature)),
            ],
        ),
        Typed::FluidLevel(v) => {
            let Some(fluid) = v.fluid else {
                return Vec::new();
            };
            (
                format!("tanks.{}.{n}", kind(fluid)),
                vec![
                    ("currentLevel", number(v.level)),
                    ("capacity", number(v.capacity)),
                ],
            )
        }
        Typed::DcStatus(v) if v.dc_type == Some(DcType::Battery) => (
            format!("{battery}.capacity"),
            vec![
                ("stateOfCharge", number(v.state_of_charge)),
                ("stateOfHealth", number(v.state_of_health)),
                ("timeRemaining", number(v.time_remaining)),
            ],
        ),
        Typed::Battery(v) => (
            battery,
            vec![
                ("voltage", number(v.voltage)),
                ("current", number(v.current)),
                ("temperature", number(v.temperature)),
            ],
        ),
        _ => return Vec::new(),
    };
    fields
        .into_iter()
        .map(|(field, read)| (format!("{prefix}.{field}"), read))
        .collect()
}

/// The word Signal K has for a gear.
fn word(gear: Gear) -> &'static str {
    match gear {
        Gear::Forward => "Forward",
        Gear::Neutral => "Neutral",
        Gear::Reverse => "Reverse",
    }
}

/// The kind of tank in a path.
fn kind(fluid: FluidType) -> &'static str {
    match fluid {
        FluidType::Fuel => "fuel",
        FluidType::FreshWater => "freshWater",
        FluidType::GrayWater => "wasteWater",
        FluidType::LiveWell => "liveWell",
        FluidType::Oil => "lubrication",
        FluidType::BlackWater => "blackWater",
    }
}
