//! Vendor sentences that carry what a boat measures: PGRMM, PNKEP, PRDID, PHTRO, PSKPDPT, PSXN,
//! PTNL,AVR and PFEC (SPEC-0125). Their values are read and fill nothing.

use super::*;

/// PGRMM: the datum a Garmin receiver gives positions in.
#[derive(Debug, Clone, PartialEq)]
pub struct Pgrmm {
    /// The datum's name, as sent.
    pub datum: Option<String>,
}

/// PNKEP,01: NKE's target speed.
#[derive(Debug, Clone, PartialEq)]
pub struct Pnkep01 {
    /// Metres per second.
    pub target_speed: Option<f64>,
}

/// PNKEP,02: NKE's course on the next tack.
#[derive(Debug, Clone, PartialEq)]
pub struct Pnkep02 {
    /// Course; the reference does not say whether true or magnetic.
    pub next_tack_course: Option<Angle>,
}

/// PNKEP,03: NKE's best angle for velocity made good, and how well the boat does.
#[derive(Debug, Clone, PartialEq)]
pub struct Pnkep03 {
    /// Optimum wind angle.
    pub optimum_angle: Option<Angle>,
    /// Performance upwind, as a ratio.
    pub upwind_performance: Option<f64>,
    /// Performance downwind, as a ratio.
    pub downwind_performance: Option<f64>,
}

/// PRDID: pitch, roll and heading.
#[derive(Debug, Clone, PartialEq)]
pub struct Prdid {
    /// Pitch, as sent.
    pub pitch: Option<Angle>,
    /// Roll, as sent.
    pub roll: Option<Angle>,
    /// True heading.
    pub heading: Option<Angle>,
}

/// PHTRO: pitch and roll with their directions.
#[derive(Debug, Clone, PartialEq)]
pub struct Phtro {
    /// Positive bow up.
    pub pitch: Option<Angle>,
    /// Positive port up.
    pub roll: Option<Angle>,
}

/// PSKPDPT: a Skipper echo sounder's depth.
#[derive(Debug, Clone, PartialEq)]
pub struct Pskpdpt {
    /// Depth below the transducer, metres.
    pub depth: Option<f64>,
    /// Offset of the transducer, metres.
    pub offset: Option<f64>,
    /// Largest range of the scale in use, metres.
    pub range: Option<f64>,
    /// Bottom echo strength, 0 to 9.
    pub echo_strength: Option<u8>,
    /// Echo sounder channel, 0 to 99.
    pub channel: Option<u8>,
    /// Where the transducer is, as sent.
    pub location: Option<String>,
}

/// PSXN,20: a Seapath's quality codes, each 0 normal, 1 reduced, 2 invalid.
#[derive(Debug, Clone, PartialEq)]
pub struct Psxn20 {
    /// Horizontal position and velocity.
    pub position_quality: Option<u8>,
    /// Height and vertical velocity.
    pub height_quality: Option<u8>,
    /// Heading.
    pub heading_quality: Option<u8>,
    /// Roll and pitch.
    pub attitude_quality: Option<u8>,
}

/// PSXN,23: a Seapath's attitude.
#[derive(Debug, Clone, PartialEq)]
pub struct Psxn23 {
    /// Positive port up.
    pub roll: Option<Angle>,
    /// Positive bow up.
    pub pitch: Option<Angle>,
    /// True heading.
    pub heading: Option<Angle>,
    /// Metres, positive down.
    pub heave: Option<f64>,
}

/// PTNL,AVR: a Trimble receiver's attitude from two antennas.
#[derive(Debug, Clone, PartialEq)]
pub struct Ptnlavr {
    /// UTC time.
    pub time: Option<UtcTime>,
    /// Yaw of the line between the antennas.
    pub yaw: Option<Angle>,
    /// Tilt of that line.
    pub tilt: Option<Angle>,
    /// Roll.
    pub roll: Option<Angle>,
    /// Distance between the antennas, metres.
    pub baseline: Option<f64>,
    /// GPS quality indicator, as sent.
    pub quality: Option<u32>,
    /// Position dilution of precision.
    pub pdop: Option<f64>,
    /// Satellites used.
    pub satellites: Option<u32>,
}

/// PFEC,GPatt: a Furuno satellite compass's attitude.
#[derive(Debug, Clone, PartialEq)]
pub struct Pfecatt {
    /// True heading.
    pub heading: Option<Angle>,
    /// Pitch, as sent.
    pub pitch: Option<Angle>,
    /// Roll, as sent.
    pub roll: Option<Angle>,
}

/// PFEC,GPhve: a Furuno satellite compass's heave.
#[derive(Debug, Clone, PartialEq)]
pub struct Pfechve {
    /// Metres; void with a status that is not `A`.
    pub heave: Validity<Option<f64>>,
}

pub(super) fn decode_pgrmm(f: &[&str]) -> Result<Sentence, ParseError> {
    let datum = at(f, 0);
    Ok(Sentence::Pgrmm(Pgrmm {
        datum: (!datum.is_empty()).then(|| datum.to_string()),
    }))
}

pub(super) fn decode_pnkep01(f: &[&str]) -> Result<Sentence, ParseError> {
    unit(at(f, 1), at(f, 2), "N", Field::Speed)?;
    unit(at(f, 3), at(f, 4), "K", Field::Speed)?;
    let knots = non_negative(at(f, 1), Field::Speed)?.map(|knots| knots * KNOT);
    let kmh = non_negative(at(f, 3), Field::Speed)?.map(|kmh| kmh / 3.6);
    Ok(Sentence::Pnkep01(Pnkep01 {
        target_speed: knots.or(kmh),
    }))
}

pub(super) fn decode_pnkep02(f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Pnkep02(Pnkep02 {
        next_tack_course: angle(at(f, 1), Field::Course)?,
    }))
}

pub(super) fn decode_pnkep03(f: &[&str]) -> Result<Sentence, ParseError> {
    let ratio = |index: usize| -> Result<Option<f64>, ParseError> {
        Ok(non_negative(at(f, index), Field::Performance)?.map(|percent| percent / 100.0))
    };
    Ok(Sentence::Pnkep03(Pnkep03 {
        optimum_angle: angle(at(f, 1), Field::WindAngle)?,
        upwind_performance: ratio(2)?,
        downwind_performance: ratio(3)?,
    }))
}

pub(super) fn decode_prdid(f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Prdid(Prdid {
        pitch: signed_angle(at(f, 0), Field::Pitch, 180.0)?,
        roll: signed_angle(at(f, 1), Field::Roll, 180.0)?,
        heading: angle(at(f, 2), Field::Heading)?,
    }))
}

/// An angle without a sign, and the letter that gives its direction.
fn directed(
    value: &str,
    letter: &str,
    positive: &str,
    negative: &str,
    field: Field,
) -> Result<Option<Angle>, ParseError> {
    let sign = match letter {
        "" if value.is_empty() => return Ok(None),
        l if l == positive => 1.0,
        l if l == negative => -1.0,
        _ => return Err(ParseError::InvalidIndicator(field)),
    };
    Ok(up_to(value, field, 180.0)?.map(|degrees| Angle::from_degrees(sign * degrees + 0.0)))
}

pub(super) fn decode_phtro(f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Phtro(Phtro {
        pitch: directed(at(f, 0), at(f, 1), "M", "P", Field::Pitch)?,
        roll: directed(at(f, 2), at(f, 3), "T", "B", Field::Roll)?,
    }))
}

pub(super) fn decode_pskpdpt(f: &[&str]) -> Result<Sentence, ParseError> {
    let location = at(f, 5);
    Ok(Sentence::Pskpdpt(Pskpdpt {
        depth: non_negative(at(f, 0), Field::Depth)?,
        offset: number(at(f, 1), Field::DepthOffset)?,
        range: non_negative(at(f, 2), Field::Distance)?,
        echo_strength: whole_u8(at(f, 3), Field::Quality, 0, 9)?,
        channel: whole_u8(at(f, 4), Field::Number, 0, 99)?,
        location: (!location.is_empty()).then(|| location.to_string()),
    }))
}

pub(super) fn decode_psxn20(f: &[&str]) -> Result<Sentence, ParseError> {
    let code = |index: usize| whole_u8(at(f, index), Field::Quality, 0, 2);
    Ok(Sentence::Psxn20(Psxn20 {
        position_quality: code(1)?,
        height_quality: code(2)?,
        heading_quality: code(3)?,
        attitude_quality: code(4)?,
    }))
}

pub(super) fn decode_psxn23(f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Psxn23(Psxn23 {
        roll: signed_angle(at(f, 1), Field::Roll, 180.0)?,
        pitch: signed_angle(at(f, 2), Field::Pitch, 180.0)?,
        heading: angle(at(f, 3), Field::Heading)?,
        heave: number(at(f, 4), Field::Heave)?,
    }))
}

pub(super) fn decode_ptnlavr(f: &[&str]) -> Result<Sentence, ParseError> {
    // Each angle is followed by its name.
    let named = |index: usize, name: &str, field: Field, limit: f64| {
        unit(at(f, index), at(f, index + 1), name, field)?;
        signed_angle(at(f, index), field, limit)
    };
    Ok(Sentence::Ptnlavr(Ptnlavr {
        time: time(at(f, 1))?,
        yaw: named(2, "Yaw", Field::Heading, 360.0)?,
        tilt: named(4, "Tilt", Field::Pitch, 90.0)?,
        roll: named(6, "Roll", Field::Roll, 180.0)?,
        baseline: non_negative(at(f, 8), Field::Distance)?,
        quality: whole(at(f, 9), Field::Quality, 0, u32::MAX)?,
        pdop: non_negative(at(f, 10), Field::Dilution)?,
        satellites: whole(at(f, 11), Field::Satellites, 0, u32::MAX)?,
    }))
}

pub(super) fn decode_pfecatt(f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Pfecatt(Pfecatt {
        heading: angle(at(f, 1), Field::Heading)?,
        pitch: signed_angle(at(f, 2), Field::Pitch, 180.0)?,
        roll: signed_angle(at(f, 3), Field::Roll, 180.0)?,
    }))
}

pub(super) fn decode_pfechve(f: &[&str]) -> Result<Sentence, ParseError> {
    let heave = if at(f, 2) == "A" {
        Validity::Valid(number(at(f, 1), Field::Heave)?)
    } else {
        number(at(f, 1), Field::Heave)?;
        Validity::Void
    };
    Ok(Sentence::Pfechve(Pfechve { heave }))
}
