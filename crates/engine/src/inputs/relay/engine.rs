//! An engine's values from its own bus (SPEC-0252): one message is made of what the same device says
//! of the same engine now.

use std::time::Duration;

use engine_api::{Freshness, Key, Monotonic, Path, SourceHealth, Value};
use ingest::output::{EngineValues, Protocol, RelayKind, RelayValue};
use navcore::store::Snapshot;

use super::{Heard, Relay, measured};

/// The speed, which starts the fast message; boost goes with it.
const REVOLUTIONS: &str = "revolutions";
const BOOST: &str = "boostPressure";
/// What the slower message is made of.
const SLOWER: [&str; 10] = [
    "oilPressure",
    "oilTemperature",
    "temperature",
    "alternatorVoltage",
    "fuel.rate",
    "runTime",
    "coolantPressure",
    "fuel.pressure",
    "engineLoad",
    "engineTorque",
];
/// The J1939 messages that the values come in (SPEC-0196).
const J1939: [&str; 8] = [
    "61443", "61444", "65253", "65262", "65263", "65266", "65270", "65271",
];
/// The NMEA 2000 messages that say the same of an engine.
const OWN_MESSAGES: [&str; 2] = [":127488", ":127489"];

/// The engine, 0 or 1, and the field of a path that is one of these values.
pub(super) fn field(path: &str) -> Option<(u8, &str)> {
    let (engine, field) = path.strip_prefix("propulsion.engine")?.split_once('.')?;
    let engine = match engine {
        "0" => 0,
        "1" => 1,
        _ => return None,
    };
    (field == REVOLUTIONS || SLOWER.contains(&field)).then_some((engine, field))
}

/// Whether the source of a value is a J1939 message.
pub(super) fn is_j1939(source: &str) -> bool {
    source
        .rsplit_once(':')
        .is_some_and(|(_, pgn)| J1939.contains(&pgn))
}

impl Relay {
    /// Writes the message that the new value belongs to.
    pub(super) fn pass_engine(&mut self, new: &Heard, data: &Snapshot, now: Monotonic) {
        let Some((instance, changed)) = field(new.key.path.as_str()) else {
            return;
        };
        let key = |field: &str| {
            let path = Path::new(&format!("propulsion.engine{instance}.{field}")).ok()?;
            Some(Key::new(new.key.context.clone(), path))
        };
        // An engine that the boat's network already hears of is not said twice.
        let already = [REVOLUTIONS, BOOST].iter().chain(&SLOWER).any(|&field| {
            key(field).is_some_and(|key| {
                data.sources(&key, now).iter().any(|source| {
                    let live = source.health == SourceHealth::Good
                        && source
                            .reading
                            .as_ref()
                            .is_some_and(|reading| reading.freshness == Freshness::Fresh);
                    live && OWN_MESSAGES
                        .iter()
                        .any(|message| source.source.as_str().ends_with(message))
                })
            })
        });
        if already {
            return;
        }
        let Some((device, _)) = new.source.as_str().rsplit_once(':') else {
            return;
        };
        // The value of a field from the same device, while it may be passed on, and its age.
        let read = |field: &str| -> Option<(f64, Duration)> {
            let reading = measured(data, &key(field)?, now)?;
            let same = reading.source.as_str().rsplit_once(':')?.0 == device;
            match reading.value {
                Value::Number(number) if same => Some((number, reading.age)),
                _ => None,
            }
        };
        let Some((_, age)) = read(changed) else {
            return;
        };
        let number = |field: &str| read(field).map(|(number, _)| number);
        let value = if changed == REVOLUTIONS {
            RelayValue::EngineRapid {
                instance,
                revolutions: number(REVOLUTIONS),
                boost: number(BOOST),
            }
        } else {
            RelayValue::EngineDynamic(EngineValues {
                instance,
                oil_pressure: number("oilPressure"),
                oil_temperature: number("oilTemperature"),
                temperature: number("temperature"),
                voltage: number("alternatorVoltage"),
                fuel_rate: number("fuel.rate"),
                run_time: number("runTime"),
                coolant_pressure: number("coolantPressure"),
                fuel_pressure: number("fuel.pressure"),
                load: number("engineLoad"),
                torque: number("engineTorque"),
            })
        };
        self.write(RelayKind::Engine, value, age, now, |target| {
            target.protocol == Protocol::Nmea2000 && !target.hearers.contains(&new.from)
        });
    }
}
