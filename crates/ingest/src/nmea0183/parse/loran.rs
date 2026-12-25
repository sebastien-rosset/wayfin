//! Loran-C, Omega, Decca and TRANSIT sentences: GLC, LCD, OLN, DCN and GXA (SPEC-0124). Their values
//! are read and fill nothing, so none of them can be shown as a live fix.

use super::*;

/// One Loran-C time difference of a GLC.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LoranDifference {
    /// Time difference, seconds.
    pub time_difference: Option<f64>,
    /// Signal status, as sent.
    pub status: Option<String>,
}

/// GLC: a position as Loran-C arrival time and time differences.
#[derive(Debug, Clone, PartialEq)]
pub struct Glc {
    /// Who sent it.
    pub talker: Talker,
    /// Group repetition interval, seconds.
    pub repetition_interval: Option<f64>,
    /// Arrival time of the master's signal, seconds.
    pub master_arrival: Option<f64>,
    /// Status of the master's signal, as sent.
    pub master_status: Option<String>,
    /// The five time differences.
    pub differences: [LoranDifference; 5],
}

/// LCD: Loran-C signal quality. The numbers are as sent. The one public layout labels each pair a time
/// difference and a status, but shows both as three-digit numbers, so no unit is assumed.
#[derive(Debug, Clone, PartialEq)]
pub struct Lcd {
    /// Who sent it.
    pub talker: Talker,
    /// Group repetition interval, seconds.
    pub repetition_interval: Option<f64>,
    /// The master's signal to noise ratio.
    pub master_snr: Option<f64>,
    /// The master's envelope to cycle difference.
    pub master_ecd: Option<f64>,
    /// Two numbers for each of five secondaries.
    pub stations: [[Option<f64>; 2]; 5],
}

/// One Omega station pair of an OLN.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OmegaPair {
    /// The pair's name.
    pub pair: Option<String>,
    /// Its two numbers, as sent.
    pub values: [Option<f64>; 2],
}

/// OLN: Omega lane numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct Oln {
    /// Who sent it.
    pub talker: Talker,
    /// Three pairs.
    pub pairs: [OmegaPair; 3],
}

/// One Decca line of position.
#[derive(Debug, Clone, PartialEq)]
pub struct DeccaLine {
    /// Zone identifier.
    pub zone: Option<String>,
    /// Line of position.
    pub position_line: Option<f64>,
    /// Whether the master line is valid.
    pub master_valid: Option<bool>,
    /// Whether the line is used for navigation.
    pub used: Option<bool>,
}

/// DCN: a Decca position.
#[derive(Debug, Clone, PartialEq)]
pub struct Dcn {
    /// Who sent it.
    pub talker: Talker,
    /// Chain identifier.
    pub chain: Option<String>,
    /// The red line.
    pub red: DeccaLine,
    /// The green line.
    pub green: DeccaLine,
    /// The purple line.
    pub purple: DeccaLine,
    /// Position uncertainty, metres.
    pub uncertainty: Option<f64>,
    /// Fix data basis: 1 normal pattern, 2 lane identification pattern, 3 lane identification
    /// transmissions.
    pub basis: Option<u8>,
}

/// GXA: a TRANSIT position.
#[derive(Debug, Clone, PartialEq)]
pub struct Gxa {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time of the fix.
    pub time: Option<UtcTime>,
    /// Position.
    pub position: Option<Position>,
    /// Waypoint.
    pub waypoint: Option<WaypointId>,
    /// Satellite number.
    pub satellite: Option<u32>,
}

/// Text kept as sent.
fn as_sent(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_string())
}

/// A time of zero or more in units of `scale` seconds.
fn seconds(text: &str, scale: f64) -> Result<Option<f64>, ParseError> {
    Ok(non_negative(text, Field::TimeDifference)?.map(|value| value * scale))
}

const MICROSECOND: f64 = 1e-6;

/// The group repetition interval is sent in tens of microseconds.
const INTERVAL_UNIT: f64 = 1e-5;

pub(super) fn decode_glc(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let mut differences: [LoranDifference; 5] = Default::default();
    for (index, difference) in differences.iter_mut().enumerate() {
        let first = 3 + 2 * index;
        *difference = LoranDifference {
            time_difference: seconds(at(f, first), MICROSECOND)?,
            status: status_flag(at(f, first + 1))?,
        };
    }
    Ok(Sentence::Glc(Glc {
        talker,
        repetition_interval: seconds(at(f, 0), INTERVAL_UNIT)?,
        master_arrival: seconds(at(f, 1), MICROSECOND)?,
        master_status: status_flag(at(f, 2))?,
        differences,
    }))
}

pub(super) fn decode_lcd(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let value = |index: usize| number(at(f, index), Field::SignalValue);
    let mut stations = [[None; 2]; 5];
    for (index, station) in stations.iter_mut().enumerate() {
        *station = [value(3 + 2 * index)?, value(4 + 2 * index)?];
    }
    Ok(Sentence::Lcd(Lcd {
        talker,
        repetition_interval: seconds(at(f, 0), INTERVAL_UNIT)?,
        master_snr: value(1)?,
        master_ecd: value(2)?,
        stations,
    }))
}

pub(super) fn decode_oln(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let value = |index: usize| number(at(f, index), Field::SignalValue);
    let mut pairs: [OmegaPair; 3] = Default::default();
    for (index, pair) in pairs.iter_mut().enumerate() {
        let first = 3 * index;
        *pair = OmegaPair {
            pair: as_sent(at(f, first)),
            values: [value(first + 1)?, value(first + 2)?],
        };
    }
    Ok(Sentence::Oln(Oln { talker, pairs }))
}

/// `A` is yes and `V` is no.
fn yes_no(text: &str) -> Result<Option<bool>, ParseError> {
    match text {
        "" => Ok(None),
        "A" => Ok(Some(true)),
        "V" => Ok(Some(false)),
        _ => Err(ParseError::InvalidIndicator(Field::Status)),
    }
}

pub(super) fn decode_dcn(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let line = |colour: usize| -> Result<DeccaLine, ParseError> {
        let first = 1 + 3 * colour;
        Ok(DeccaLine {
            zone: as_sent(at(f, first)),
            position_line: number(at(f, first + 1), Field::SignalValue)?,
            master_valid: yes_no(at(f, first + 2))?,
            used: yes_no(at(f, 10 + colour))?,
        })
    };
    Ok(Sentence::Dcn(Dcn {
        talker,
        chain: as_sent(at(f, 0)),
        red: line(0)?,
        green: line(1)?,
        purple: line(2)?,
        uncertainty: nautical_miles(at(f, 13), at(f, 14), Field::Distance)?,
        basis: whole_u8(at(f, 15), Field::Mode, 1, 3)?,
    }))
}

pub(super) fn decode_gxa(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Gxa(Gxa {
        talker,
        time: time(at(f, 0))?,
        position: position(at(f, 1), at(f, 2), at(f, 3), at(f, 4))?,
        waypoint: waypoint_id(at(f, 5))?,
        satellite: whole(at(f, 6), Field::Satellite, 0, u32::MAX)?,
    }))
}
