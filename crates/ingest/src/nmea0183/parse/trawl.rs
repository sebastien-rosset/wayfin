//! Trawl sentences: HFB, ITS, TDS, TFI, TPC, TPR and TPT (SPEC-0123).

use super::*;

/// HFB: headrope to footrope and to the bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct Hfb {
    /// Who sent it.
    pub talker: Talker,
    /// Headrope to footrope, metres.
    pub footrope: Option<f64>,
    /// Headrope to bottom, metres.
    pub bottom: Option<f64>,
}

/// ITS: the second door spread.
#[derive(Debug, Clone, PartialEq)]
pub struct Its {
    /// Who sent it.
    pub talker: Talker,
    /// Metres.
    pub distance: Option<f64>,
}

/// TDS: the door spread.
#[derive(Debug, Clone, PartialEq)]
pub struct Tds {
    /// Who sent it.
    pub talker: Talker,
    /// Metres.
    pub distance: Option<f64>,
}

/// What a catch sensor reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatchSensor {
    /// `0`.
    Off,
    /// `1`.
    On,
    /// `2`.
    NoAnswer,
}

/// TFI: how full the net is, by three catch sensors.
#[derive(Debug, Clone, PartialEq)]
pub struct Tfi {
    /// Who sent it.
    pub talker: Talker,
    /// Sensor 1.
    pub first: Option<CatchSensor>,
    /// Sensor 2.
    pub second: Option<CatchSensor>,
    /// Sensor 3.
    pub third: Option<CatchSensor>,
}

/// TPC: where the trawl is, as distances.
#[derive(Debug, Clone, PartialEq)]
pub struct Tpc {
    /// Who sent it.
    pub talker: Talker,
    /// From the vessel's centre line, metres, signed as sent.
    pub across: Option<f64>,
    /// From the transducer along the centre line, metres, positive astern.
    pub along: Option<f64>,
    /// Below the surface, metres.
    pub depth: Option<f64>,
}

/// TPR: where the trawl is, from the vessel's heading.
#[derive(Debug, Clone, PartialEq)]
pub struct Tpr {
    /// Who sent it.
    pub talker: Talker,
    /// Horizontal range, metres.
    pub range: Option<f64>,
    /// Bearing relative to the heading.
    pub bearing: Option<Angle>,
    /// Below the surface, metres.
    pub depth: Option<f64>,
}

/// TPT: where the trawl is, from true north.
#[derive(Debug, Clone, PartialEq)]
pub struct Tpt {
    /// Who sent it.
    pub talker: Talker,
    /// Horizontal range, metres.
    pub range: Option<f64>,
    /// True bearing.
    pub bearing: Option<Angle>,
    /// Below the surface, metres.
    pub depth: Option<f64>,
}

/// A value in the field at `index` with its `M` after it.
fn metres(f: &[&str], index: usize, field: Field) -> Result<Option<f64>, ParseError> {
    unit(at(f, index), at(f, index + 1), "M", field)?;
    number(at(f, index), field)
}

/// The TPC distance along the centre line. The reference's layout shows `P` after it and its field
/// list says metres, so both are taken (SPEC-0123, Decision 2).
fn along(f: &[&str]) -> Result<Option<f64>, ParseError> {
    if at(f, 3) != "P" {
        unit(at(f, 2), at(f, 3), "M", Field::Distance)?;
    }
    number(at(f, 2), Field::Distance)
}

/// [`metres`] that cannot be negative.
fn length(f: &[&str], index: usize, field: Field) -> Result<Option<f64>, ParseError> {
    unit(at(f, index), at(f, index + 1), "M", field)?;
    non_negative(at(f, index), field)
}

fn catch_sensor(text: &str) -> Result<Option<CatchSensor>, ParseError> {
    match text {
        "" => Ok(None),
        "0" => Ok(Some(CatchSensor::Off)),
        "1" => Ok(Some(CatchSensor::On)),
        "2" => Ok(Some(CatchSensor::NoAnswer)),
        _ => Err(ParseError::InvalidIndicator(Field::CatchSensor)),
    }
}

pub(super) fn decode_hfb(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Hfb(Hfb {
        talker,
        footrope: length(f, 0, Field::Distance)?,
        bottom: length(f, 2, Field::Distance)?,
    }))
}

pub(super) fn decode_its(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Its(Its {
        talker,
        distance: length(f, 0, Field::Distance)?,
    }))
}

pub(super) fn decode_tds(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Tds(Tds {
        talker,
        distance: length(f, 0, Field::Distance)?,
    }))
}

pub(super) fn decode_tfi(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Tfi(Tfi {
        talker,
        first: catch_sensor(at(f, 0))?,
        second: catch_sensor(at(f, 1))?,
        third: catch_sensor(at(f, 2))?,
    }))
}

pub(super) fn decode_tpc(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Tpc(Tpc {
        talker,
        across: metres(f, 0, Field::Distance)?,
        along: along(f)?,
        depth: length(f, 4, Field::Depth)?,
    }))
}

pub(super) fn decode_tpr(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Tpr(Tpr {
        talker,
        range: length(f, 0, Field::Distance)?,
        bearing: angle(at(f, 2), Field::Bearing)?,
        depth: length(f, 4, Field::Depth)?,
    }))
}

pub(super) fn decode_tpt(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Tpt(Tpt {
        talker,
        range: length(f, 0, Field::Distance)?,
        bearing: angle(at(f, 2), Field::Bearing)?,
        depth: length(f, 4, Field::Depth)?,
    }))
}
