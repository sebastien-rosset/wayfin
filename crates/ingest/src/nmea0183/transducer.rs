//! XDR groups as SI measurements, as established software reads them.
//!
//! Spec: `specs/0033-nmea0183-xdr-measurements.md`. Pure: no I/O, never panics. The table is
//! data (`ROWS`); a group that is not in it stays raw (SPEC-0017).

use super::parse::Transducer;

/// What a measurement is a measurement of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantity {
    /// Kelvin.
    Temperature,
    /// Radians.
    Angle,
    /// Pascal.
    Pressure,
    /// A ratio from 0 to 1.
    RelativeHumidity,
    /// Hertz.
    Frequency,
    /// Newton.
    Force,
    /// Cubic metres per second.
    FlowRate,
    /// Revolutions per second.
    Rotation,
    /// Cubic metres.
    Volume,
    /// Metres: a depth or a linear displacement.
    Length,
    /// Volts.
    Voltage,
    /// Amperes.
    Current,
    /// Kilograms per cubic metre.
    AbsoluteHumidity,
    /// A mass ratio (parts per thousand divided by 1000).
    Salinity,
}

/// What a group is, when the sender's name says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Roll.
    Roll,
    /// Pitch.
    Pitch,
    /// Air temperature.
    AirTemperature,
    /// Water temperature.
    WaterTemperature,
    /// Barometric pressure.
    BarometricPressure,
}

/// A group in SI units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measurement {
    /// What was measured.
    pub quantity: Quantity,
    /// The value in the SI unit of the quantity.
    pub value: f64,
    /// What the name says the group is.
    pub role: Option<Role>,
}

/// One (type, unit) pair of the table: SI value = value x `scale` + `offset`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row {
    /// The type letter.
    pub kind: char,
    /// The unit letter, read with the type letter.
    pub unit: char,
    /// What it measures.
    pub quantity: Quantity,
    /// Factor to the SI unit.
    pub scale: f64,
    /// Added after scaling.
    pub offset: f64,
}

/// The table (SPEC-0033).
const fn row(kind: char, unit: char, quantity: Quantity, scale: f64, offset: f64) -> Row {
    Row {
        kind,
        unit,
        quantity,
        scale,
        offset,
    }
}

/// The table (SPEC-0033).
pub const ROWS: &[Row] = &[
    row('C', 'C', Quantity::Temperature, 1.0, 273.15),
    row(
        'C',
        'F',
        Quantity::Temperature,
        5.0 / 9.0,
        273.15 - 160.0 / 9.0,
    ),
    row('C', 'K', Quantity::Temperature, 1.0, 0.0),
    row('A', 'D', Quantity::Angle, std::f64::consts::PI / 180.0, 0.0),
    row('P', 'B', Quantity::Pressure, 100_000.0, 0.0),
    row('P', 'P', Quantity::Pressure, 1.0, 0.0),
    row('H', 'P', Quantity::RelativeHumidity, 0.01, 0.0),
    row('F', 'H', Quantity::Frequency, 1.0, 0.0),
    row('N', 'N', Quantity::Force, 1.0, 0.0),
    row('R', 'I', Quantity::FlowRate, 0.001, 0.0),
    row('T', 'R', Quantity::Rotation, 1.0 / 60.0, 0.0),
    row('V', 'M', Quantity::Volume, 1.0, 0.0),
    row('D', 'M', Quantity::Length, 1.0, 0.0),
    row('U', 'V', Quantity::Voltage, 1.0, 0.0),
    row('I', 'A', Quantity::Current, 1.0, 0.0),
    row('B', 'K', Quantity::AbsoluteHumidity, 1.0, 0.0),
    row('L', 'S', Quantity::Salinity, 0.001, 0.0),
];

/// The measurement of a group, or `None` (SPEC-0033).
pub fn measure(group: &Transducer) -> Option<Measurement> {
    let kind = single_letter(group.kind.as_deref()?)?;
    let unit = single_letter(group.unit.as_deref()?)?;
    let value = group.value.filter(|v| v.is_finite())?;
    let row = ROWS
        .iter()
        .find(|row| row.kind == kind && row.unit == unit)?;
    let si = limit(row.quantity, value * row.scale + row.offset)?;
    Some(Measurement {
        quantity: row.quantity,
        value: si,
        role: role(kind, group.name.as_deref()),
    })
}

/// The one upper-case ASCII letter of a code, or `None` for anything else.
fn single_letter(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let letter = chars.next()?;
    (chars.next().is_none() && letter.is_ascii_uppercase()).then_some(letter)
}

/// The value if a sensor can have it, else `None` (SPEC-0033, Decision 4): a temperature of at least
/// absolute zero and a humidity of 0 to 100 percent. Conversion can leave a rounding error just
/// outside the limit, which is pulled back to it.
fn limit(quantity: Quantity, value: f64) -> Option<f64> {
    const SLACK: f64 = 1e-9;
    let (low, high) = match quantity {
        Quantity::Temperature => (0.0, f64::INFINITY),
        Quantity::RelativeHumidity => (0.0, 1.0),
        // No limit is known for the others.
        _ => return Some(value),
    };
    (value >= low - SLACK && value <= high + SLACK).then(|| value.clamp(low, high))
}

/// The role the exact name of a group gives it (SPEC-0033, the role table).
fn role(kind: char, name: Option<&str>) -> Option<Role> {
    match (kind, name?) {
        ('A', "ROLL") => Some(Role::Roll),
        ('A', "PTCH" | "PITCH") => Some(Role::Pitch),
        ('C', "AirTemp" | "TempAir" | "ENV_OUTAIR_T" | "ENV_OUTSIDE_T") => {
            Some(Role::AirTemperature)
        }
        ('C', "WTHI" | "ENV_WATER_T") => Some(Role::WaterTemperature),
        ('P', "Barometer" | "BARO" | "ENV_ATMOS_P") => Some(Role::BarometricPressure),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
