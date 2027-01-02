//! The rules a decoded field is judged by (SPEC-0140). A field's rule is the one in [`RULES`], else
//! the range the database states. The checks that cross fields are the functions below.

use std::f64::consts::PI;

use crate::n2k::pgn::{Decoded, DecodedField, Refusal, Value, to_si};
use crate::n2k::typed::ais_cut;

/// What a field's quantity must be, in SI units.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Rule {
    /// From 0 up to but not including 2π.
    Turn,
    /// From -π to π.
    HalfTurn,
    /// Within π/2 either way, a latitude; rounding at the limit is kept at it.
    QuarterTurn,
    /// Within the limits; rounding at a limit is kept at it.
    Ratio(f64, f64),
    /// Within the limits, with no allowance.
    Exact(f64, f64),
    /// From 0 up to but not including this.
    Below(f64),
    /// Not less than this.
    AtLeast(f64),
    /// Anything sent: the database's range is narrower than what real equipment sends.
    Any,
}

/// What the rounding of a conversion from degrees may add to an angle at its limit, radians.
const ANGLE_SLACK: f64 = 1.0 / 1_099_511_627_776.0;
/// What the rounding of the product of a step and a count may add to a ratio at its limit.
const RATIO_SLACK: f64 = 1e-9;
/// Seconds of a day, with room for a leap second.
const DAY_TIME: Rule = Rule::Below(86_401.0);
const NOT_NEGATIVE: Rule = Rule::AtLeast(0.0);
const UNIT: Rule = Rule::Ratio(0.0, 1.0);
const SIGNED_UNIT: Rule = Rule::Ratio(-1.0, 1.0);
const POWER_FACTOR: Rule = Rule::Exact(-1.0, 1.0);

/// The rules the database does not state, or states differently: by PGN and field.
const RULES: &[(u32, &[&str], Rule)] = &[
    (65006, &["powerFactor"], POWER_FACTOR),
    (65009, &["powerFactor"], POWER_FACTOR),
    (65012, &["powerFactor"], POWER_FACTOR),
    (65015, &["powerFactor"], POWER_FACTOR),
    (65019, &["powerFactor"], POWER_FACTOR),
    (65022, &["powerFactor"], POWER_FACTOR),
    (65025, &["powerFactor"], POWER_FACTOR),
    (65028, &["powerFactor"], POWER_FACTOR),
    (126992, &["time"], DAY_TIME),
    (127233, &["activationTime", "positionTime"], DAY_TIME),
    (127233, &["cog"], Rule::Turn),
    (
        127237,
        &["headingToSteerCourse", "track", "vesselHeading"],
        Rule::Turn,
    ),
    (
        127237,
        &["commandedRudderAngle", "rudderLimit", "offHeadingLimit"],
        Rule::HalfTurn,
    ),
    (127245, &["angleOrder", "position"], Rule::HalfTurn),
    (127250, &["heading"], Rule::Turn),
    (127250, &["deviation", "variation"], Rule::HalfTurn),
    (127257, &["yaw", "pitch", "roll"], Rule::HalfTurn),
    (127258, &["variation"], Rule::HalfTurn),
    (127488, &["tiltTrim"], SIGNED_UNIT),
    (127489, &["engineLoad"], UNIT),
    (127489, &["engineTorque"], SIGNED_UNIT),
    (127491, &["stateOfCharge"], UNIT),
    (
        127495,
        &["stateOfHealth", "maximumChargeSoc", "minimumChargeSoc"],
        UNIT,
    ),
    (127505, &["level"], UNIT),
    (127506, &["stateOfCharge", "stateOfHealth"], UNIT),
    (127510, &["chargeCurrentLimit"], UNIT),
    (127513, &["chargeEfficiencyFactor"], UNIT),
    // Lead-acid batteries have exponents above the database's 1.5.
    (127513, &["peukertExponent"], Rule::Any),
    (128000, &["leewayAngle"], Rule::HalfTurn),
    (128275, &["time"], DAY_TIME),
    (129026, &["cog"], Rule::Turn),
    (129028, &["cog"], Rule::Turn),
    (129029, &["time"], DAY_TIME),
    // The database's range is that of the 64-bit number; no vessel is 100 km from the ellipsoid.
    (129029, &["altitude"], Rule::Exact(-100_000.0, 100_000.0)),
    (129029, &["hdop", "pdop"], NOT_NEGATIVE),
    (129033, &["time"], DAY_TIME),
    (129033, &["localOffset"], Rule::Exact(-86_400.0, 86_400.0)),
    (129038, &["cog", "heading"], Rule::Turn),
    (129039, &["cog", "heading"], Rule::Turn),
    (129040, &["cog", "trueHeading"], Rule::Turn),
    (129284, &["etaTime"], DAY_TIME),
    (
        129284,
        &[
            "bearingOriginToDestinationWaypoint",
            "bearingPositionToDestinationWaypoint",
        ],
        Rule::Turn,
    ),
    (129285, &["wpLatitude"], Rule::QuarterTurn),
    (129285, &["wpLongitude"], Rule::Ratio(-PI, PI)),
    (129291, &["set"], Rule::Turn),
    (129302, &["bearingOriginToDestination"], Rule::Turn),
    (129539, &["hdop", "vdop", "tdop"], NOT_NEGATIVE),
    (129540, &["azimuth"], Rule::Turn),
    (129540, &["elevation"], Rule::QuarterTurn),
    (129793, &["positionTime"], DAY_TIME),
    (129794, &["etaTime"], DAY_TIME),
    (
        129795,
        &["numberOfBitsInBinaryDataField"],
        Rule::AtLeast(16.0),
    ),
    (
        129797,
        &["numberOfBitsInBinaryDataField"],
        Rule::AtLeast(16.0),
    ),
    (129798, &["cog"], Rule::Turn),
    (129813, &["cog"], Rule::Turn),
    (130306, &["windAngle"], Rule::Turn),
    (130311, &["humidity"], UNIT),
    (130313, &["actualHumidity", "setHumidity"], UNIT),
    (130320, &["measurementTime"], DAY_TIME),
    (130321, &["measurementTime"], DAY_TIME),
    (130322, &["measurementTime"], DAY_TIME),
    (130322, &["currentFlowDirection"], Rule::Turn),
    (130323, &["measurementTime"], DAY_TIME),
    (130323, &["windDirection"], Rule::Turn),
    (130324, &["measurementTime"], DAY_TIME),
    (130324, &["windDirection"], Rule::Turn),
    (130577, &["cog", "heading", "set"], Rule::Turn),
];

/// The numbers whose texts are padded as AIS pads them.
const AIS: &[u32] = &[
    129040, 129041, 129794, 129798, 129801, 129802, 129809, 129810,
];

/// A position is both of these or neither.
const PAIRS: &[(&str, &str)] = &[
    ("latitude", "longitude"),
    ("wpLatitude", "wpLongitude"),
    ("destinationLatitude", "destinationLongitude"),
    ("stationLatitude", "stationLongitude"),
    ("latitudeOfVesselReported", "longitudeOfVesselReported"),
    ("northEastLatitudeCorner1", "northEastLongitudeCorner1"),
    ("southWestLatitudeCorner2", "southWestLongitudeCorner2"),
];

/// Refuses the values that a rule does not take. The values of a group function (126208) are judged by
/// the database's range only: the other rules are those of the number the payload came on.
pub fn apply(decoded: &mut Decoded<'_>) {
    let pgn = decoded.definition.pgn;
    for field in &mut decoded.fields {
        one(pgn, field);
    }
    ais_texts(decoded);
    references(decoded);
    pairs(decoded);
    off_position(decoded);
}

/// Judges one value by the rule that the number it belongs to has for its field, or by the
/// database's range. The writer uses it on the values of a group function, which belong to the number
/// the function names (SPEC-0149 criterion 12).
pub(crate) fn one(pgn: u32, field: &mut DecodedField<'_>) {
    match rule_of(pgn, field.info.id) {
        Some(rule) => judge(field, rule),
        None => database_range(field),
    }
}

fn rule_of(pgn: u32, field: &str) -> Option<Rule> {
    RULES
        .iter()
        .find(|(number, fields, _)| *number == pgn && fields.contains(&field))
        .map(|(_, _, rule)| *rule)
}

fn judge(field: &mut DecodedField<'_>, rule: Rule) {
    let Value::Number(v) = field.value else {
        return;
    };
    let kept = match rule {
        Rule::Turn => (0.0..2.0 * PI).contains(&v).then_some(v),
        Rule::HalfTurn => (-PI..=PI).contains(&v).then_some(v),
        Rule::QuarterTurn => within(v, -PI / 2.0, PI / 2.0, ANGLE_SLACK),
        Rule::Ratio(low, high) => within(v, low, high, RATIO_SLACK),
        Rule::Exact(low, high) => (low..=high).contains(&v).then_some(v),
        Rule::Below(high) => (0.0..high).contains(&v).then_some(v),
        Rule::AtLeast(low) => (v >= low).then_some(v),
        Rule::Any => Some(v),
    };
    field.value = kept.map_or(Value::Refused(Refusal::Range), Value::Number);
}

/// The database's range: more than half a step outside is refused; within it the value is kept as sent.
fn database_range(field: &mut DecodedField<'_>) {
    let (Value::Number(v), Some((low, high))) = (&field.value, field.info.range) else {
        return;
    };
    let factor = to_si(field.info.unit).map_or(1.0, |(factor, _)| factor);
    let slack = (field.info.resolution * factor).abs() / 2.0;
    let kept = within(*v, low * factor, high * factor, slack);
    field.value = kept.map_or(Value::Refused(Refusal::Range), Value::Number);
}

/// `value`, as sent, when it is inside the limits or at most `slack` outside them.
fn within(value: f64, low: f64, high: f64, slack: f64) -> Option<f64> {
    (value >= low - slack && value <= high + slack).then_some(value)
}

fn code_of(decoded: &Decoded<'_>, id: &str) -> Option<u64> {
    match decoded.fields.iter().find(|f| f.info.id == id)?.value {
        Value::Code(code) => Some(code),
        _ => None,
    }
}

fn void(decoded: &mut Decoded<'_>, ids: &[&str], why: Refusal) {
    for field in &mut decoded.fields {
        let held = matches!(field.value, Value::Number(_) | Value::Code(_));
        if held && ids.contains(&field.info.id) {
            field.value = Value::Refused(why);
        }
    }
}

/// A direction or heading reference of "error" (2) voids what is measured from it. A wind angle means
/// nothing without a known reference.
fn references(decoded: &mut Decoded<'_>) {
    let (reference, ids): (&str, &[&str]) = match decoded.definition.pgn {
        127233 | 129026 | 130577 => ("cogReference", &["cog"]),
        127237 => (
            "headingReference",
            &["headingToSteerCourse", "track", "vesselHeading"],
        ),
        127250 => ("reference", &["heading", "deviation", "variation"]),
        128520 => ("bearingReference", &["bearing", "course"]),
        129028 => ("direction", &["cog"]),
        129284 => (
            "courseBearingReference",
            &[
                "bearingOriginToDestinationWaypoint",
                "bearingPositionToDestinationWaypoint",
            ],
        ),
        129291 => ("setReference", &["set"]),
        129302 => ("bearingReference", &["bearingOriginToDestination"]),
        130306 => ("reference", &["windAngle"]),
        130323 | 130324 => ("windReference", &["windDirection"]),
        _ => return,
    };
    let code = code_of(decoded, reference);
    let is_wind = matches!(decoded.definition.pgn, 130306 | 130323 | 130324);
    let voided = if is_wind {
        !code.is_some_and(|code| code <= 4)
    } else {
        code == Some(2)
    };
    if voided {
        void(decoded, ids, Refusal::Reference);
    }
}

fn pairs(decoded: &mut Decoded<'_>) {
    for (first, second) in PAIRS {
        for at in 0..decoded.fields.len() {
            if decoded.fields[at].info.id != *first {
                continue;
            }
            let repetition = decoded.fields[at].repetition;
            let Some(other) = decoded
                .fields
                .iter()
                .position(|f| f.info.id == *second && f.repetition == repetition)
            else {
                continue;
            };
            for (missing, kept) in [(at, other), (other, at)] {
                if !matches!(decoded.fields[missing].value, Value::Number(_))
                    && matches!(decoded.fields[kept].value, Value::Number(_))
                {
                    decoded.fields[kept].value = Value::Refused(Refusal::Pair);
                }
            }
        }
    }
}

/// An AIS text ends at the first `@`, and the spaces that pad it are not part of it.
fn ais_texts(decoded: &mut Decoded<'_>) {
    if !AIS.contains(&decoded.definition.pgn) {
        return;
    }
    for field in &mut decoded.fields {
        if let Value::Text(sent) = &field.value {
            let kept = ais_cut(sent);
            field.value = if kept.is_empty() {
                Value::Unknown
            } else {
                Value::Text(kept.to_owned())
            };
        }
    }
}

/// An aid's "off position" flag means something only with a time stamp in seconds.
fn off_position(decoded: &mut Decoded<'_>) {
    if decoded.definition.pgn == 129041 && code_of(decoded, "timeStamp").is_none_or(|s| s >= 60) {
        void(decoded, &["offPositionIndicator"], Refusal::Reference);
    }
}

#[cfg(test)]
mod tests;
