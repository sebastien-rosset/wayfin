//! What the user says a transducer of an XDR measures (SPEC-0075). Pure: no I/O, never panics.

use std::time::Duration;

use engine_api::{Key, Value};
use navcore::store::Report;

use super::{Entry, Origin, source};
use crate::nmea0183::parse::{Sentence, Transducer, Xdr};
use crate::nmea0183::transducer::{Quantity, measure};

/// The most assignments of one connection.
pub const MAX_ASSIGNED: usize = 64;

/// One transducer, by type and name, and the path the user gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    kind: char,
    name: String,
    path: String,
    timeout: Duration,
}

impl Assignment {
    /// The assignment, if the path is one for the quantity of the type.
    pub fn new(kind: char, name: &str, path: &str) -> Option<Self> {
        let seconds = fresh_for(quantity(kind)?, path)?;
        Some(Self {
            kind,
            name: name.to_owned(),
            path: path.to_owned(),
            timeout: Duration::from_secs(seconds),
        })
    }

    /// Whether this is the transducer that was meant.
    fn names(&self, group: &Transducer) -> bool {
        group.kind.as_deref().is_some_and(|kind| {
            let mut letters = kind.chars();
            letters.next() == Some(self.kind) && letters.next().is_none()
        }) && group.name.as_deref().unwrap_or_default() == self.name
    }

    /// The type letter.
    pub fn kind(&self) -> char {
        self.kind
    }

    /// The name, which may be empty.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The path.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// How long a value of the path stays fresh.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }
}

/// The quantity of a type letter whose groups can be assigned.
fn quantity(kind: char) -> Option<Quantity> {
    Some(match kind {
        'C' => Quantity::Temperature,
        'P' => Quantity::Pressure,
        'H' => Quantity::RelativeHumidity,
        'A' => Quantity::Angle,
        'T' => Quantity::Rotation,
        'U' => Quantity::Voltage,
        'I' => Quantity::Current,
        'V' => Quantity::Volume,
        'L' => Quantity::Salinity,
        'F' => Quantity::Frequency,
        'R' => Quantity::FlowRate,
        'D' => Quantity::Length,
        _ => return None,
    })
}

/// The seconds a value of this path stays fresh, if the path is one for this quantity.
fn fresh_for(quantity: Quantity, path: &str) -> Option<u64> {
    let parts: Vec<&str> = path.split('.').collect();
    let id = |text: &str| {
        (1..=32).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_alphanumeric())
    };
    let tank = |text: &str| TANKS.contains(&text);
    let (fits, seconds) = match quantity {
        Quantity::Temperature => (
            match parts.as_slice() {
                ["environment", "outside" | "water" | "inside", "temperature"] => true,
                ["environment", "inside", zone, "temperature"] => id(zone),
                ["propulsion", engine, name] => id(engine) && ENGINE_TEMPERATURES.contains(name),
                ["tanks", kind, number, "temperature"] => tank(kind) && id(number),
                ["electrical", "batteries", number, "temperature"]
                | ["electrical", "alternators", number, "regulatorTemperature"] => id(number),
                _ => false,
            },
            60,
        ),
        Quantity::Pressure => (
            match parts.as_slice() {
                ["environment", "outside" | "inside", "pressure"] => true,
                ["environment", "inside", zone, "pressure"] => id(zone),
                [
                    "propulsion",
                    engine,
                    "oilPressure" | "coolantPressure" | "boostPressure",
                ] => id(engine),
                ["tanks", kind, number, "pressure"] => tank(kind) && id(number),
                _ => false,
            },
            60,
        ),
        Quantity::RelativeHumidity => (
            match parts.as_slice() {
                ["environment", "outside" | "inside", "relativeHumidity"] => true,
                ["environment", "inside", zone, "relativeHumidity"] => id(zone),
                _ => false,
            },
            60,
        ),
        Quantity::Angle => (
            matches!(
                path,
                "navigation.attitude.roll"
                    | "navigation.attitude.pitch"
                    | "navigation.attitude.yaw"
                    | "steering.rudderAngle"
            ),
            2,
        ),
        Quantity::Rotation => (
            matches!(parts.as_slice(), ["propulsion", engine, "revolutions"] if id(engine)),
            5,
        ),
        Quantity::Voltage => (
            match parts.as_slice() {
                ["electrical", "batteries" | "alternators", number, "voltage"] => id(number),
                ["propulsion", engine, "alternatorVoltage"] => id(engine),
                _ => false,
            },
            10,
        ),
        Quantity::Current => (
            matches!(
                parts.as_slice(),
                ["electrical", "batteries" | "alternators", number, "current"] if id(number)
            ),
            10,
        ),
        Quantity::Volume => (
            matches!(
                parts.as_slice(),
                ["tanks", kind, number, "currentVolume"] if tank(kind) && id(number)
            ),
            60,
        ),
        Quantity::Salinity => (path == "environment.water.salinity", 60),
        Quantity::Frequency => (
            match parts.as_slice() {
                [
                    "electrical",
                    "ac",
                    bus,
                    "phase",
                    "single" | "A" | "B" | "C",
                    "frequency",
                ] => id(bus),
                ["electrical", "inverters", number, "ac", "frequency"] => id(number),
                _ => false,
            },
            10,
        ),
        Quantity::FlowRate => (
            matches!(parts.as_slice(), ["propulsion", engine, "fuel", "rate"] if id(engine)),
            5,
        ),
        Quantity::Length => (
            matches!(
                path,
                "environment.depth.belowTransducer"
                    | "environment.depth.belowKeel"
                    | "environment.depth.belowSurface"
            ),
            5,
        ),
        _ => (false, 0),
    };
    fits.then_some(seconds)
}

/// The temperatures of an engine that Signal K names.
const ENGINE_TEMPERATURES: [&str; 5] = [
    "temperature",
    "oilTemperature",
    "coolantTemperature",
    "exhaustTemperature",
    "intakeManifoldTemperature",
];

/// The kinds of tank that Signal K names.
const TANKS: [&str; 9] = [
    "freshWater",
    "wasteWater",
    "blackWater",
    "fuel",
    "lubrication",
    "liveWell",
    "baitWell",
    "gas",
    "ballast",
];

/// What the store is told for one sentence of a connection with these assignments: the rows of the
/// table for the groups that are not assigned, then the assigned ones. No other group of an XDR fills
/// an assigned path.
pub fn entries(sentence: &Sentence, origin: &Origin, assigned: &[Assignment]) -> Vec<Entry> {
    let Sentence::Xdr(xdr) = sentence else {
        return super::entries(sentence, origin);
    };
    if assigned.is_empty() {
        return super::entries(sentence, origin);
    }
    let others = Sentence::Xdr(Xdr {
        talker: xdr.talker,
        groups: xdr
            .groups
            .iter()
            .filter(|group| !assigned.iter().any(|a| a.names(group)))
            .cloned()
            .collect(),
    });
    let mut entries = super::entries(&others, origin);
    entries.retain(|entry| !assigned.iter().any(|a| a.path == entry.key.path.as_str()));
    let source = source(origin, sentence.talker(), sentence.sentence_type());
    for assignment in assigned {
        let wanted = quantity(assignment.kind);
        let value = xdr
            .groups
            .iter()
            .filter(|group| assignment.names(group))
            .filter_map(measure)
            .find(|m| Some(m.quantity) == wanted);
        // The path was checked when the assignment was made.
        if let (Some(value), Ok(key)) = (value, Key::own(&assignment.path)) {
            entries.push(Entry {
                key,
                source: source.clone(),
                report: Report::good(Value::Number(value.value)),
            });
        }
    }
    entries
}

#[cfg(test)]
mod tests;
