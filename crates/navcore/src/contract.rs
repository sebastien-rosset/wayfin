//! The contract of each path (SPEC-0138, rule R6): its type and the range that physics or the unit
//! allows. Whether a believable number is wrong for this boat is plausibility, which is not here.

use std::f64::consts::{PI, TAU};

use engine_api::Value;

/// What a path takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Contract {
    /// A finite number in this range, both ends included.
    Number(f64, f64),
    /// One of these words.
    Word(&'static [&'static str]),
    /// A position: the type keeps it in range.
    Position,
    /// A date and time.
    Time,
}

impl Contract {
    /// Whether the value is one the path takes.
    pub fn admits(self, value: &Value) -> bool {
        match (self, value) {
            (Contract::Number(low, high), Value::Number(number)) => {
                number.is_finite() && (low..=high).contains(number)
            }
            (Contract::Word(words), Value::Code(word)) => words.contains(&word.as_ref()),
            (Contract::Position, Value::Position(_)) | (Contract::Time, Value::Time(_)) => true,
            _ => false,
        }
    }
}

const ANY: Contract = Contract::Number(f64::MIN, f64::MAX);
const POSITIVE: Contract = Contract::Number(0.0, f64::MAX);
/// A direction, clockwise from north.
const DIRECTION: Contract = Contract::Number(0.0, TAU);
/// An angle to either side.
const SIDES: Contract = Contract::Number(-PI, PI);
const RATIO: Contract = Contract::Number(0.0, 1.0);
const SIGNED_RATIO: Contract = Contract::Number(-1.0, 1.0);

const METHODS: &[&str] = &[
    "no GPS",
    "GNSS Fix",
    "DGNSS fix",
    "Precise GNSS",
    "RTK fixed integer",
    "RTK float",
    "Estimated (DR) mode",
    "Manual input",
    "Simulator mode",
];
const INTEGRITY: &[&str] = &["no Integrity checking", "Safe", "Caution", "Unsafe"];
const GEARS: &[&str] = &["Forward", "Neutral", "Reverse"];
const CHARGING: &[&str] = &[
    "not charging",
    "bulk",
    "absorption",
    "overcharge",
    "equalise",
    "float",
    "no float",
    "constant VI",
    "disabled",
    "fault",
];
const DIMENSIONS: &[&str] = &["2D", "3D"];
const INVERTING: &[&str] = &[
    "invert",
    "ac passthrough",
    "load sense",
    "fault",
    "disabled",
];

/// The paths and their contracts. A `*` stands for one segment: an instance or a zone.
const PATHS: &[(&str, Contract)] = &[
    ("navigation.position", Contract::Position),
    ("navigation.datetime", Contract::Time),
    ("navigation.headingTrue", DIRECTION),
    ("navigation.headingMagnetic", DIRECTION),
    ("navigation.courseOverGroundTrue", DIRECTION),
    ("navigation.courseOverGroundMagnetic", DIRECTION),
    ("navigation.speedOverGround", POSITIVE),
    ("performance.targetSpeed", POSITIVE),
    ("performance.tackMagnetic", DIRECTION),
    ("performance.targetAngle", SIDES),
    ("performance.velocityMadeGood", ANY),
    ("navigation.speedThroughWater", ANY),
    ("navigation.speedThroughWaterTransverse", ANY),
    ("navigation.rateOfTurn", ANY),
    ("navigation.magneticDeviation", SIDES),
    ("navigation.magneticVariation", SIDES),
    ("navigation.attitude.roll", Contract::Number(-TAU, TAU)),
    ("navigation.attitude.pitch", Contract::Number(-TAU, TAU)),
    ("navigation.attitude.yaw", Contract::Number(-TAU, TAU)),
    ("navigation.log", POSITIVE),
    ("navigation.trip.log", POSITIVE),
    ("navigation.gnss.antennaAltitude", ANY),
    ("navigation.gnss.geoidalSeparation", ANY),
    ("navigation.gnss.differentialAge", POSITIVE),
    ("navigation.gnss.differentialReference", ANY),
    ("navigation.gnss.horizontalDilution", POSITIVE),
    ("navigation.gnss.positionDilution", POSITIVE),
    ("navigation.gnss.positionError", POSITIVE),
    ("navigation.gnss.satellites", POSITIVE),
    ("navigation.gnss.verticalDilution", POSITIVE),
    ("navigation.gnss.fixDimension", Contract::Word(DIMENSIONS)),
    ("navigation.gnss.methodQuality", Contract::Word(METHODS)),
    ("navigation.gnss.integrity", Contract::Word(INTEGRITY)),
    // Seconds ahead of UTC, -12 h to +14 h (SPEC-0168).
    (
        "environment.time.timezoneOffset",
        Contract::Number(-43_200.0, 50_400.0),
    ),
    ("environment.wind.angleApparent", SIDES),
    ("environment.wind.angleTrueWater", SIDES),
    ("environment.wind.angleTrueGround", SIDES),
    ("environment.wind.directionTrue", DIRECTION),
    ("environment.wind.directionMagnetic", DIRECTION),
    ("environment.wind.speedApparent", POSITIVE),
    ("environment.wind.speedTrue", POSITIVE),
    ("environment.wind.speedOverGround", POSITIVE),
    ("environment.current.drift", POSITIVE),
    ("environment.current.setTrue", DIRECTION),
    ("environment.current.setMagnetic", DIRECTION),
    ("environment.depth.belowTransducer", POSITIVE),
    ("environment.depth.belowSurface", POSITIVE),
    ("environment.depth.belowKeel", ANY),
    ("environment.depth.surfaceToTransducer", POSITIVE),
    ("environment.depth.transducerToKeel", POSITIVE),
    ("environment.water.temperature", POSITIVE),
    ("environment.water.salinity", POSITIVE),
    ("environment.outside.temperature", POSITIVE),
    ("environment.outside.dewPointTemperature", POSITIVE),
    ("environment.outside.pressure", POSITIVE),
    ("environment.outside.relativeHumidity", RATIO),
    ("environment.inside.temperature", POSITIVE),
    ("environment.inside.pressure", POSITIVE),
    ("environment.inside.relativeHumidity", RATIO),
    ("environment.inside.*.temperature", POSITIVE),
    ("environment.inside.*.pressure", POSITIVE),
    ("environment.inside.*.relativeHumidity", RATIO),
    ("navigation.leewayAngle", SIDES),
    ("environment.heave", ANY),
    ("environment.outside.apparentWindChillTemperature", POSITIVE),
    (
        "environment.outside.theoreticalWindChillTemperature",
        POSITIVE,
    ),
    ("environment.outside.heatIndexTemperature", POSITIVE),
    ("steering.rudderAngle", SIDES),
    ("steering.trimTab.port", ANY),
    ("steering.trimTab.starboard", ANY),
    ("propulsion.*.revolutions", ANY),
    ("propulsion.*.boostPressure", ANY),
    ("propulsion.*.drive.trimState", SIGNED_RATIO),
    ("propulsion.*.oilPressure", ANY),
    ("propulsion.*.oilTemperature", POSITIVE),
    ("propulsion.*.temperature", POSITIVE),
    ("propulsion.*.coolantTemperature", POSITIVE),
    ("propulsion.*.exhaustTemperature", POSITIVE),
    ("propulsion.*.intakeManifoldTemperature", POSITIVE),
    ("propulsion.*.alternatorVoltage", ANY),
    ("propulsion.*.fuel.rate", ANY),
    ("propulsion.*.fuel.pressure", ANY),
    ("propulsion.*.runTime", POSITIVE),
    ("propulsion.*.coolantPressure", ANY),
    ("propulsion.*.engineLoad", RATIO),
    ("propulsion.*.engineTorque", SIGNED_RATIO),
    ("propulsion.*.transmission.gear", Contract::Word(GEARS)),
    ("propulsion.*.transmission.oilPressure", ANY),
    ("propulsion.*.transmission.oilTemperature", POSITIVE),
    ("tanks.*.*.currentLevel", RATIO),
    ("tanks.*.*.currentVolume", POSITIVE),
    ("tanks.*.*.capacity", POSITIVE),
    ("tanks.*.*.temperature", POSITIVE),
    ("tanks.*.*.pressure", ANY),
    ("electrical.batteries.*.voltage", ANY),
    ("electrical.batteries.*.current", ANY),
    ("electrical.batteries.*.temperature", POSITIVE),
    ("electrical.batteries.*.capacity.stateOfCharge", RATIO),
    ("electrical.batteries.*.capacity.stateOfHealth", RATIO),
    ("electrical.batteries.*.capacity.timeRemaining", POSITIVE),
    ("electrical.alternators.*.voltage", ANY),
    ("electrical.alternators.*.current", ANY),
    ("electrical.alternators.*.regulatorTemperature", POSITIVE),
    ("electrical.inverters.*.ac.frequency", POSITIVE),
    (
        "electrical.inverters.*.inverterMode",
        Contract::Word(INVERTING),
    ),
    (
        "electrical.chargers.*.chargingMode",
        Contract::Word(CHARGING),
    ),
    ("electrical.switches.bank.*.*.state", RATIO),
    ("electrical.ac.*.phase.*.voltage", POSITIVE),
    ("electrical.ac.*.phase.*.current", ANY),
    ("electrical.ac.*.phase.*.realPower", ANY),
    ("electrical.ac.*.phase.*.reactivePower", ANY),
    ("electrical.ac.*.phase.*.powerFactor", SIGNED_RATIO),
    ("electrical.ac.*.phase.*.frequency", POSITIVE),
];

fn matches(pattern: &str, path: &str) -> bool {
    let mut path = path.split('.');
    pattern
        .split('.')
        .all(|part| path.next().is_some_and(|own| part == "*" || part == own))
        && path.next().is_none()
}

/// The contract of a path, or `None` when the path has none and takes nothing.
pub fn of(path: &str) -> Option<Contract> {
    PATHS
        .iter()
        .find(|(pattern, _)| matches(pattern, path))
        .map(|&(_, contract)| contract)
}

#[cfg(test)]
mod tests;
