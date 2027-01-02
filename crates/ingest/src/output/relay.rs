//! Writing a measured value of one input to another network (SPEC-0160). The guard builds every byte
//! from typed values, so nothing of a caller's reaches the wire.

use std::time::Duration;

use engine_api::EnginePart;
use geodesy::{Angle, Position};

use super::{
    Decision, Held, Outcome, OutputGuard, OutputKind, OutputMessage, SLOW, Sentence, StopReason,
};
use crate::n2k::pgn::{self, FieldValue, Value, definitions, encode};
use crate::nmea0183::checksum;
use crate::nmea0183::encode::MAX_OUTPUT_LEN;
use crate::nmea0183::parse::{KNOT, Talker};

/// What can be relayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RelayKind {
    /// Latitude and longitude.
    Position,
    /// Course and speed over ground.
    CogSog,
    /// Heading.
    Heading,
    /// Depth below the transducer.
    Depth,
    /// Speed through the water.
    Speed,
    /// Apparent wind.
    Wind,
    /// Water temperature.
    WaterTemperature,
    /// Rudder angle.
    Rudder,
    /// AIS reports of other stations (SPEC-0164).
    Ais,
    /// DSC calls that a radio received (SPEC-0164).
    Dsc,
    /// An engine's values from its own bus (SPEC-0252).
    Engine,
}

impl RelayKind {
    /// Every kind.
    pub const ALL: [RelayKind; 11] = [
        RelayKind::Position,
        RelayKind::CogSog,
        RelayKind::Heading,
        RelayKind::Depth,
        RelayKind::Speed,
        RelayKind::Wind,
        RelayKind::WaterTemperature,
        RelayKind::Rudder,
        RelayKind::Ais,
        RelayKind::Dsc,
        RelayKind::Engine,
    ];

    /// The name a connection document uses.
    pub fn name(self) -> &'static str {
        match self {
            RelayKind::Position => "position",
            RelayKind::CogSog => "cog-sog",
            RelayKind::Heading => "heading",
            RelayKind::Depth => "depth",
            RelayKind::Speed => "speed",
            RelayKind::Wind => "wind",
            RelayKind::WaterTemperature => "water-temperature",
            RelayKind::Rudder => "rudder",
            RelayKind::Ais => "ais",
            RelayKind::Dsc => "dsc",
            RelayKind::Engine => "engine",
        }
    }

    /// The kind that a connection document names so.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Autopilot data (ADR-0013 rule 2).
    pub fn autopilot(self) -> bool {
        matches!(self, RelayKind::Heading | RelayKind::Wind)
    }
}

/// How the connection that is written to speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    /// NMEA 0183 sentences.
    Nmea0183,
    /// NMEA 2000 messages, for a gateway.
    Nmea2000,
}

/// A measured value to pass on, SI units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RelayValue {
    /// Where the boat is.
    Position(Position),
    /// Course over ground, true, and speed over ground, m/s.
    CogSog {
        /// True.
        course: Angle,
        /// m/s.
        speed: f64,
    },
    /// A heading, true or magnetic.
    Heading {
        /// The heading.
        angle: Angle,
        /// Magnetic, else true.
        magnetic: bool,
    },
    /// Depth below the transducer and, when known, the offset (positive to the waterline, negative
    /// to the keel), metres.
    Depth {
        /// Metres below the transducer.
        below: f64,
        /// Metres.
        offset: Option<f64>,
    },
    /// Speed through the water, m/s.
    Speed(f64),
    /// Apparent wind, angle from the bow (positive to starboard), speed m/s.
    Wind {
        /// From the bow.
        angle: Angle,
        /// m/s.
        speed: f64,
    },
    /// Water temperature, kelvin.
    WaterTemperature(f64),
    /// Rudder angle, positive to starboard.
    Rudder(Angle),
    /// Speed, Hz, and boost pressure, Pa, of one engine.
    EngineRapid {
        /// Which engine, 0 or 1.
        instance: u8,
        /// Hz.
        revolutions: Option<f64>,
        /// Pa.
        boost: Option<f64>,
    },
    /// What else is known of one engine.
    EngineDynamic(EngineValues),
    /// The transmission of one engine.
    Transmission(TransmissionValues),
}

/// The values of one engine's transmission, SI units; `None` is written as not available.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct TransmissionValues {
    /// Which engine, 0 or 1.
    pub instance: u8,
    /// 0 forward, 1 neutral, 2 reverse.
    pub gear: Option<u8>,
    /// Pa.
    pub oil_pressure: Option<f64>,
    /// K.
    pub oil_temperature: Option<f64>,
    /// The status bits of 127493, see [`engine_warnings`].
    pub warnings: u8,
}

/// The status bits that an engine's or a transmission's fault codes raise (SPEC-0252): the first
/// bit for any code, and the bit that names the fault for a code that says which it is. A code is
/// `SPN * 32 + FMI`, as a fault alert keeps it. The bits are those of the first status word of
/// 127489, or of the status of 127493.
pub fn engine_warnings(part: EnginePart, codes: impl IntoIterator<Item = u32>) -> u16 {
    // The failure modes that say "too high" and "too low".
    const HIGH: [u32; 3] = [0, 15, 16];
    const LOW: [u32; 3] = [1, 17, 18];
    codes.into_iter().fold(0, |bits, code| {
        let (spn, fmi) = (code / 32, code % 32);
        let (high, low) = (HIGH.contains(&fmi), LOW.contains(&fmi));
        let named = match (part, spn) {
            (EnginePart::Engine, 110) if high => Some(1),
            (EnginePart::Engine, 100) if low => Some(2),
            (EnginePart::Engine, 98) if low => Some(3),
            (EnginePart::Engine, 94) if low => Some(4),
            (EnginePart::Engine, 158 | 168) if low => Some(5),
            (EnginePart::Engine, 111) if low => Some(6),
            (EnginePart::Engine, 97) if high => Some(8),
            (EnginePart::Engine, 167) if low => Some(9),
            (EnginePart::Engine, 102) if high => Some(11),
            (EnginePart::Engine, 190) if high => Some(12),
            (EnginePart::Transmission, 177) if high => Some(1),
            (EnginePart::Transmission, 127) if low => Some(2),
            (EnginePart::Transmission, 124) if low => Some(3),
            _ => None,
        };
        bits | 1 | named.map_or(0, |bit| 1 << bit)
    })
}

/// The slower values of one engine, SI units; `None` is written as not available.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct EngineValues {
    /// Which engine, 0 or 1.
    pub instance: u8,
    /// Pa.
    pub oil_pressure: Option<f64>,
    /// K.
    pub oil_temperature: Option<f64>,
    /// Coolant, K.
    pub temperature: Option<f64>,
    /// Alternator, V.
    pub voltage: Option<f64>,
    /// m^3/s.
    pub fuel_rate: Option<f64>,
    /// Total hours run, s.
    pub run_time: Option<f64>,
    /// Pa.
    pub coolant_pressure: Option<f64>,
    /// Pa.
    pub fuel_pressure: Option<f64>,
    /// Ratio.
    pub load: Option<f64>,
    /// Ratio.
    pub torque: Option<f64>,
    /// The first status word of 127489, see [`engine_warnings`].
    pub warnings: u16,
}

impl RelayValue {
    /// Which kind it is.
    pub fn kind(&self) -> RelayKind {
        match self {
            RelayValue::Position(_) => RelayKind::Position,
            RelayValue::CogSog { .. } => RelayKind::CogSog,
            RelayValue::Heading { .. } => RelayKind::Heading,
            RelayValue::Depth { .. } => RelayKind::Depth,
            RelayValue::Speed(_) => RelayKind::Speed,
            RelayValue::Wind { .. } => RelayKind::Wind,
            RelayValue::WaterTemperature(_) => RelayKind::WaterTemperature,
            RelayValue::Rudder(_) => RelayKind::Rudder,
            RelayValue::EngineRapid { .. }
            | RelayValue::EngineDynamic(_)
            | RelayValue::Transmission(_) => RelayKind::Engine,
        }
    }
}

impl OutputGuard {
    /// Decides what to do with a relayed value that arrived `age` ago. It is written only if its kind
    /// is switched on, and as `protocol` says.
    pub fn submit_relay(
        &mut self,
        now: Duration,
        protocol: Protocol,
        age: Duration,
        value: RelayValue,
    ) -> Outcome {
        let talker = self.policy.talker;
        let kind = OutputKind::Relay(value.kind());
        // Values of one kind that are limited apart.
        let slot = match value {
            RelayValue::Heading { magnetic: true, .. } => 1,
            RelayValue::EngineRapid { instance, .. } => usize::from(instance.min(1)),
            RelayValue::EngineDynamic(engine) => SLOW + usize::from(engine.instance.min(1)),
            RelayValue::Transmission(of) => SLOW + 2 + usize::from(of.instance.min(1)),
            _ => 0,
        };
        self.judge(now, kind, super::Origin::Engine, age, slot, |channel| {
            let written = match protocol {
                Protocol::Nmea0183 => sentence(talker, value).map(|s| Decision::Send(Sentence(s))),
                Protocol::Nmea2000 => message(value).map(Decision::Message),
            };
            match written {
                Some(decision) => Ok(channel.sent(now, kind, decision)),
                None => Err((Held::Unwritable, StopReason::Invalid)),
            }
        })
    }
}

/// Degrees from 0 to 360, to a tenth.
fn bearing(angle: Angle) -> Option<String> {
    let degrees = angle.degrees();
    degrees.is_finite().then(|| {
        let tenths = (degrees.rem_euclid(360.0) * 10.0).round() % 3600.0;
        format!("{:.1}", tenths / 10.0)
    })
}

/// A finite number with this many places.
fn fixed(value: f64, places: usize) -> Option<String> {
    (value.is_finite() && value.abs() < 1e9).then(|| format!("{value:.places$}"))
}

fn knots(metres_per_second: f64) -> Option<String> {
    fixed(metres_per_second / KNOT, 1)
}

/// `ddmm.mmmm` and its hemisphere.
fn coordinate(degrees: f64, width: usize, positive: &str, negative: &str) -> Option<[String; 2]> {
    if !degrees.is_finite() {
        return None;
    }
    // Ten-thousandths of a minute, so that rounding carries into the degrees.
    let units = (degrees.abs() * 600_000.0).round() as u64;
    let (whole, rest) = (units / 600_000, units % 600_000);
    let text = format!("{whole:0width$}{:02}.{:04}", rest / 10_000, rest % 10_000);
    let hemisphere = if degrees < 0.0 { negative } else { positive };
    Some([text, hemisphere.to_owned()])
}

fn sentence(talker: Talker, value: RelayValue) -> Option<String> {
    let e = String::new;
    let w = |text: &str| text.to_owned();
    let (formatter, fields) = match value {
        RelayValue::Position(position) => {
            let [lat, ns] = coordinate(position.latitude_degrees(), 2, "N", "S")?;
            let [lon, ew] = coordinate(position.longitude_degrees(), 3, "E", "W")?;
            ("GLL", vec![lat, ns, lon, ew, e(), w("A"), w("A")])
        }
        RelayValue::CogSog { course, speed } => (
            "VTG",
            vec![
                bearing(course)?,
                w("T"),
                e(),
                w("M"),
                knots(speed)?,
                w("N"),
                fixed(speed * 3.6, 1)?,
                w("K"),
                w("A"),
            ],
        ),
        RelayValue::Heading {
            angle,
            magnetic: false,
        } => ("HDT", vec![bearing(angle)?, w("T")]),
        RelayValue::Heading {
            angle,
            magnetic: true,
        } => ("HDG", vec![bearing(angle)?, e(), e(), e(), e()]),
        RelayValue::Depth { below, offset } => (
            "DPT",
            vec![
                fixed(below, 2)?,
                match offset {
                    Some(offset) => fixed(offset, 2)?,
                    None => e(),
                },
            ],
        ),
        RelayValue::Speed(speed) => (
            "VHW",
            vec![
                e(),
                w("T"),
                e(),
                w("M"),
                knots(speed)?,
                w("N"),
                fixed(speed * 3.6, 1)?,
                w("K"),
            ],
        ),
        RelayValue::Wind { angle, speed } => (
            "MWV",
            vec![bearing(angle)?, w("R"), knots(speed)?, w("N"), w("A")],
        ),
        RelayValue::WaterTemperature(kelvin) => ("MTW", vec![fixed(kelvin - 273.15, 1)?, w("C")]),
        RelayValue::Rudder(angle) => ("RSA", vec![fixed(angle.degrees(), 1)?, w("A"), e(), e()]),
        // No sentence carries these here.
        RelayValue::EngineRapid { .. }
        | RelayValue::EngineDynamic(_)
        | RelayValue::Transmission(_) => return None,
    };
    let body = format!("{}{formatter},{}", talker.as_str(), fields.join(","));
    let text = format!("${body}*{:02X}", checksum(&body));
    (text.len() <= MAX_OUTPUT_LEN).then_some(text)
}

/// The fields that have a value.
fn known<const N: usize>(
    fields: [(&'static str, Option<f64>); N],
) -> impl Iterator<Item = (&'static str, Value<'static>)> {
    fields
        .into_iter()
        .filter_map(|(id, value)| Some((id, Value::Number(value?))))
}

fn message(value: RelayValue) -> Option<OutputMessage> {
    let number = Value::Number;
    let code = Value::Code;
    let angle = |a: Angle| {
        let turn = core::f64::consts::TAU;
        number(a.radians().rem_euclid(turn))
    };
    let (of, values): (u32, Vec<(&str, Value<'static>)>) = match value {
        RelayValue::Position(p) => (
            129_025,
            vec![
                ("latitude", number(p.latitude_degrees().to_radians())),
                ("longitude", number(p.longitude_degrees().to_radians())),
            ],
        ),
        RelayValue::CogSog { course, speed } => (
            129_026,
            vec![
                ("cogReference", code(0)),
                ("cog", angle(course)),
                ("sog", number(speed)),
            ],
        ),
        RelayValue::Heading {
            angle: heading,
            magnetic,
        } => (
            127_250,
            vec![
                ("heading", angle(heading)),
                ("reference", code(u64::from(magnetic))),
            ],
        ),
        RelayValue::Depth { below, offset } => {
            let mut values = vec![("depth", number(below))];
            if let Some(offset) = offset {
                values.push(("offset", number(offset)));
            }
            (128_267, values)
        }
        RelayValue::Speed(speed) => (128_259, vec![("speedWaterReferenced", number(speed))]),
        RelayValue::Wind { angle: from, speed } => (
            130_306,
            vec![
                ("windSpeed", number(speed)),
                ("windAngle", angle(from)),
                ("reference", code(2)),
            ],
        ),
        RelayValue::WaterTemperature(kelvin) => (
            130_316,
            vec![
                ("instance", number(0.0)),
                ("source", code(0)),
                ("temperature", number(kelvin)),
            ],
        ),
        RelayValue::EngineRapid {
            instance,
            revolutions,
            boost,
        } => {
            let mut values = vec![("instance", code(u64::from(instance)))];
            // The store has revolutions a second, the message radians.
            let speed = revolutions.map(|hertz| hertz * core::f64::consts::TAU);
            values.extend(known([("speed", speed), ("boostPressure", boost)]));
            (127_488, values)
        }
        RelayValue::EngineDynamic(engine) => {
            let mut values = vec![
                ("instance", code(u64::from(engine.instance))),
                // Neither field can say "not available", and all ones raises every warning.
                ("discreteStatus1", code(u64::from(engine.warnings))),
                ("discreteStatus2", code(0)),
            ];
            values.extend(known([
                ("oilPressure", engine.oil_pressure),
                ("oilTemperature", engine.oil_temperature),
                ("temperature", engine.temperature),
                ("alternatorPotential", engine.voltage),
                ("fuelRate", engine.fuel_rate),
                ("totalEngineHours", engine.run_time),
                ("coolantPressure", engine.coolant_pressure),
                ("fuelPressure", engine.fuel_pressure),
                ("engineLoad", engine.load),
                ("engineTorque", engine.torque),
            ]));
            (127_489, values)
        }
        RelayValue::Transmission(of) => {
            let mut values = vec![
                ("instance", code(u64::from(of.instance))),
                ("discreteStatus1", code(u64::from(of.warnings))),
            ];
            if let Some(gear) = of.gear {
                values.push(("transmissionGear", code(u64::from(gear))));
            }
            values.extend(known([
                ("oilPressure", of.oil_pressure),
                ("oilTemperature", of.oil_temperature),
            ]));
            (127_493, values)
        }
        RelayValue::Rudder(position) => (
            127_245,
            vec![
                ("instance", number(0.0)),
                ("position", number(position.radians())),
            ],
        ),
    };
    let values: Vec<FieldValue<'_>> = values
        .into_iter()
        .map(|(id, value)| FieldValue {
            id,
            repetition: 0,
            inner: 0,
            value,
        })
        .collect();
    let data = encode(definitions(of).first()?, &values).ok()?;
    let priority = pgn::lookup(of).first().and_then(|row| row.priority)?;
    Some(OutputMessage {
        pgn: of,
        priority,
        data,
    })
}

#[cfg(test)]
mod tests;
