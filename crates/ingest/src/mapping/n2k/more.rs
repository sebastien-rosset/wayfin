//! The values of SPEC-0159 that carry the instance a message names: numbered places, AC lines,
//! chargers, inverters and switches. Nothing here panics on any value.

use crate::mapping::{Read, code, number};
use crate::n2k::typed::{
    AcLine, ChargerState, HumiditySource, InverterState, TemperatureSource, Typed,
};

/// Instances from these on fill nothing: they come from the bus, and the store's keys are limited
/// (SPEC-0159, Decision 3).
const PLACES: u8 = 16;
const AC_SIDES: u8 = 4;
const SWITCH_BANKS: u8 = 8;

/// The PGNs whose values are here; the temperature and humidity numbers also fill rows of the table.
pub(super) const PGNS: [u32; 8] = [
    127_501, 127_503, 127_504, 127_507, 127_509, 130_312, 130_313, 130_316,
];

/// The instance a message of these PGNs names, when it is one that is not a sensor's of the table.
pub(super) fn instance(message: &Typed) -> Option<u8> {
    match message {
        Typed::SwitchBankStatus(v) => v.instance,
        Typed::AcInputStatus(v) => v.instance,
        Typed::AcOutputStatus(v) => v.instance,
        Typed::ChargerStatus(v) => v.instance,
        Typed::InverterStatus(v) => v.instance,
        _ => None,
    }
}

/// Each path of the message and what it finds there. None without an instance within its limit.
pub(super) fn values(message: &Typed) -> Vec<(String, Read)> {
    match message {
        Typed::Temperature(v) => temperature(v.instance, v.source, v.actual),
        Typed::TemperatureExtended(v) => temperature(v.instance, v.source, v.temperature),
        Typed::Humidity(v) if v.source == Some(HumiditySource::Inside) => {
            within(v.instance, PLACES)
                .map(|n| {
                    let path = format!("environment.inside.{n}.relativeHumidity");
                    vec![(path, number(v.actual))]
                })
                .unwrap_or_default()
        }
        Typed::AcInputStatus(v) => ac_lines(
            "in",
            v.instance,
            v.lines.iter().map(|l| {
                (
                    l.line,
                    [
                        l.voltage,
                        l.current,
                        l.frequency,
                        l.real_power,
                        l.reactive_power,
                        l.power_factor,
                    ],
                )
            }),
        ),
        Typed::AcOutputStatus(v) => ac_lines(
            "out",
            v.instance,
            v.lines.iter().map(|l| {
                (
                    l.line,
                    [
                        l.voltage,
                        l.current,
                        l.frequency,
                        l.real_power,
                        l.reactive_power,
                        l.power_factor,
                    ],
                )
            }),
        ),
        Typed::ChargerStatus(v) => within(v.instance, PLACES)
            .zip(v.state)
            .map(|(n, state)| {
                let path = format!("electrical.chargers.{n}.chargingMode");
                vec![(path, code(charging(state)))]
            })
            .unwrap_or_default(),
        Typed::InverterStatus(v) => within(v.instance, PLACES)
            .zip(v.state)
            .map(|(n, state)| {
                let path = format!("electrical.inverters.{n}.inverterMode");
                vec![(path, code(inverting(state)))]
            })
            .unwrap_or_default(),
        Typed::SwitchBankStatus(v) => within(v.instance, SWITCH_BANKS)
            .map(|bank| {
                (1..)
                    .zip(v.indicators)
                    .filter_map(|(circuit, on): (u8, Option<bool>)| {
                        let path = format!("electrical.switches.bank.{bank}.{circuit}.state");
                        Some((path, number(Some(f64::from(u8::from(on?))))))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn within(instance: Option<u8>, limit: u8) -> Option<u8> {
    instance.filter(|n| *n < limit)
}

/// The temperature of a numbered place; a named place is a row of the table.
fn temperature(
    instance: Option<u8>,
    source: Option<TemperatureSource>,
    value: Option<f64>,
) -> Vec<(String, Read)> {
    let Some(n) = within(instance, PLACES) else {
        return Vec::new();
    };
    let path = match source {
        Some(TemperatureSource::Inside) => format!("environment.inside.{n}.temperature"),
        Some(TemperatureSource::LiveWell) => format!("tanks.liveWell.{n}.temperature"),
        Some(TemperatureSource::BaitWell) => format!("tanks.baitWell.{n}.temperature"),
        Some(TemperatureSource::ExhaustGas) => format!("propulsion.engine{n}.exhaustTemperature"),
        _ => return Vec::new(),
    };
    vec![(path, number(value))]
}

const AC_NAMES: [&str; 6] = [
    "voltage",
    "current",
    "frequency",
    "realPower",
    "reactivePower",
    "powerFactor",
];

/// The values of each line of one AC input or output. A line without its number fills nothing.
fn ac_lines(
    side: &str,
    instance: Option<u8>,
    lines: impl Iterator<Item = (Option<AcLine>, [Option<f64>; 6])>,
) -> Vec<(String, Read)> {
    let Some(n) = within(instance, AC_SIDES) else {
        return Vec::new();
    };
    lines
        .filter_map(|(line, values)| {
            let phase = match line? {
                AcLine::Line1 => "A",
                AcLine::Line2 => "B",
                AcLine::Line3 => "C",
            };
            Some((phase, values))
        })
        .flat_map(|(phase, values)| {
            AC_NAMES.iter().zip(values).map(move |(name, value)| {
                let path = format!("electrical.ac.{side}{n}.phase.{phase}.{name}");
                (path, number(value))
            })
        })
        .collect()
}

fn charging(state: ChargerState) -> &'static str {
    match state {
        ChargerState::NotCharging => "not charging",
        ChargerState::Bulk => "bulk",
        ChargerState::Absorption => "absorption",
        ChargerState::Overcharge => "overcharge",
        ChargerState::Equalise => "equalise",
        ChargerState::Float => "float",
        ChargerState::NoFloat => "no float",
        ChargerState::ConstantVi => "constant VI",
        ChargerState::Disabled => "disabled",
        ChargerState::Fault => "fault",
    }
}

fn inverting(state: InverterState) -> &'static str {
    match state {
        InverterState::Invert => "invert",
        InverterState::AcPassthrough => "ac passthrough",
        InverterState::LoadSense => "load sense",
        InverterState::Fault => "fault",
        InverterState::Disabled => "disabled",
    }
}
