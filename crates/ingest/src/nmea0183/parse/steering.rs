//! Heading to steer, speed parallel to wind and radar data: HSC, VPW and RSD (SPEC-0120).

use super::*;

/// HSC: the heading somebody wants steered. Decoding it steers nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Hsc {
    /// Who sent it.
    pub talker: Talker,
    /// Heading to steer, true.
    pub heading_true: Option<Angle>,
    /// Heading to steer, magnetic.
    pub heading_magnetic: Option<Angle>,
}

/// VPW: speed made good parallel to the wind.
#[derive(Debug, Clone, PartialEq)]
pub struct Vpw {
    /// Who sent it.
    pub talker: Talker,
    /// Metres per second, negative downwind.
    pub speed: Option<f64>,
}

/// How the radar picture is turned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RadarOrientation {
    /// `C`.
    CourseUp,
    /// `H`.
    HeadUp,
    /// `N`.
    NorthUp,
}

/// One of the two origins of an RSD, with its range marker and bearing line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadarOrigin {
    /// Range of the origin, metres.
    pub range: Option<f64>,
    /// Bearing of the origin, as sent.
    pub bearing: Option<Angle>,
    /// Variable range marker, metres.
    pub marker_range: Option<f64>,
    /// Electronic bearing line, as sent.
    pub marker_bearing: Option<Angle>,
}

/// RSD: the radar display's markers and cursor.
#[derive(Debug, Clone, PartialEq)]
pub struct Rsd {
    /// Who sent it.
    pub talker: Talker,
    /// The two origins.
    pub origins: [RadarOrigin; 2],
    /// Cursor range from own ship, metres.
    pub cursor_range: Option<f64>,
    /// Cursor bearing, clockwise, as sent.
    pub cursor_bearing: Option<Angle>,
    /// Range scale in use, metres.
    pub range_scale: Option<f64>,
    /// Display orientation.
    pub orientation: Option<RadarOrientation>,
}

pub(super) fn decode_hsc(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    unit(at(f, 0), at(f, 1), "T", Field::Heading)?;
    unit(at(f, 2), at(f, 3), "M", Field::MagneticHeading)?;
    Ok(Sentence::Hsc(Hsc {
        talker,
        heading_true: angle(at(f, 0), Field::Heading)?,
        heading_magnetic: angle(at(f, 2), Field::MagneticHeading)?,
    }))
}

/// A speed that may be negative, with the precision it was printed with.
fn signed_reading(text: &str, unit_size: f64) -> Result<Option<Reading>, ParseError> {
    let (sign, magnitude) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text),
    };
    // Checks the whole text: a second sign is not a number.
    number(text, Field::Speed)?;
    Ok(
        reading(magnitude, unit_size, Field::Speed)?.map(|r| Reading {
            // `+ 0.0` turns a negative zero into zero.
            value: sign * r.value + 0.0,
            ..r
        }),
    )
}

pub(super) fn decode_vpw(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    unit(at(f, 0), at(f, 1), "N", Field::Speed)?;
    unit(at(f, 2), at(f, 3), "M", Field::Speed)?;
    let speed = agreed_speed(&[
        signed_reading(at(f, 0), KNOT)?,
        signed_reading(at(f, 2), 1.0)?,
    ])?;
    Ok(Sentence::Vpw(Vpw { talker, speed }))
}

pub(super) fn decode_rsd(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let metres = match at(f, 11) {
        "" => None,
        "K" => Some(1000.0),
        "N" => Some(NAUTICAL_MILE),
        "S" => Some(STATUTE_MILE),
        _ => return Err(ParseError::InvalidUnit(Field::Distance)),
    };
    let distance = |index| -> Result<Option<f64>, ParseError> {
        let value = non_negative(at(f, index), Field::Distance)?;
        Ok(value.zip(metres).map(|(value, size)| value * size))
    };
    let origin = |first| -> Result<RadarOrigin, ParseError> {
        Ok(RadarOrigin {
            range: distance(first)?,
            bearing: angle(at(f, first + 1), Field::Bearing)?,
            marker_range: distance(first + 2)?,
            marker_bearing: angle(at(f, first + 3), Field::Bearing)?,
        })
    };
    let orientation = match at(f, 12) {
        "" => None,
        "C" => Some(RadarOrientation::CourseUp),
        "H" => Some(RadarOrientation::HeadUp),
        "N" => Some(RadarOrientation::NorthUp),
        _ => return Err(ParseError::InvalidIndicator(Field::Mode)),
    };
    Ok(Sentence::Rsd(Rsd {
        talker,
        origins: [origin(0)?, origin(4)?],
        cursor_range: distance(8)?,
        cursor_bearing: angle(at(f, 9), Field::Bearing)?,
        range_scale: distance(10)?,
        orientation,
    }))
}
