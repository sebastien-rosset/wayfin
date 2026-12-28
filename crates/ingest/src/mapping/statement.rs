//! What the rows found, said as statements (SPEC-0139): the basis of each value and the time the
//! message carries.

use engine_api::{Basis, Content, Statement, Valid};

use super::{Date, Entry, Sentence, UtcTime, days};
use crate::n2k::typed::{Typed, UtcStamp, typed};
use navcore::store::Report;

/// What is always worked out from other measurements or from a model.
const COMPUTED: [&str; 15] = [
    "environment.wind.angleTrueWater",
    "environment.wind.speedTrue",
    "environment.wind.speedOverGround",
    "environment.wind.directionTrue",
    "environment.wind.directionMagnetic",
    "environment.current.drift",
    "environment.current.setTrue",
    "environment.current.setMagnetic",
    "environment.outside.dewPointTemperature",
    "navigation.magneticVariation",
    "navigation.courseOverGroundMagnetic",
    "navigation.gnss.geoidalSeparation",
    "environment.outside.apparentWindChillTemperature",
    "environment.outside.theoreticalWindChillTemperature",
    "environment.outside.heatIndexTemperature",
];

/// The same for paths with an instance: how the paths of an engine or a battery end.
const COMPUTED_ENDINGS: [&str; 6] = [
    ".engineLoad",
    ".engineTorque",
    ".fuel.rate",
    ".stateOfCharge",
    ".stateOfHealth",
    ".timeRemaining",
];

/// The depths a mapping adds an offset to.
const DEPTHS_WITH_OFFSET: [&str; 2] = [
    "environment.depth.belowSurface",
    "environment.depth.belowKeel",
];

/// The heading a mapping adds a deviation to.
const CORRECTED_HEADING: [&str; 1] = ["navigation.headingMagnetic"];

/// What one message says about all the values it gives.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Carried {
    /// The date and time it carries.
    valid: Option<Valid>,
    /// The paths the mapping works out from this message.
    derived: &'static [&'static str],
}

fn computed(path: &str, carried: &Carried) -> bool {
    COMPUTED.contains(&path)
        || COMPUTED_ENDINGS.iter().any(|end| path.ends_with(end))
        || carried.derived.contains(&path)
}

/// The entries of one message as statements.
pub(crate) fn statements(entries: Vec<Entry>, carried: Carried) -> Vec<Statement> {
    entries
        .into_iter()
        .map(|entry| {
            let path = entry.key.path;
            let basis = if computed(path.as_str(), &carried) {
                Basis::Computed
            } else {
                Basis::Measured
            };
            let content = match entry.report {
                Report::Value { value, quality } => Content::Value {
                    path,
                    value,
                    quality,
                },
                Report::NoValidData => Content::NoValidData { path },
            };
            Statement {
                subject: entry.key.context,
                content,
                source: entry.source,
                basis,
                valid: carried.valid,
            }
        })
        .collect()
}

/// What a sentence carries. The time counts whether or not the sentence is void.
pub(crate) fn carried(sentence: &Sentence) -> Carried {
    let (date, time): (Option<Date>, Option<UtcTime>) = match sentence {
        Sentence::Rmc(s) => (s.date, s.time),
        Sentence::Zda(s) => (s.date, s.time),
        Sentence::Gga(s) => (None, s.time),
        Sentence::Gns(s) => (None, s.time),
        Sentence::Gll(s) => (None, s.time),
        _ => (None, None),
    };
    let days = date.and_then(|date| u32::try_from(days(date)).ok());
    let seconds = time.map(|t| f64::from(t.hour) * 3600.0 + f64::from(t.minute) * 60.0 + t.second);
    let derived: &[&str] = match sentence {
        Sentence::Dpt(_) | Sentence::Pskpdpt(_) => &DEPTHS_WITH_OFFSET,
        Sentence::Hdg(s) if s.deviation.is_some() => &CORRECTED_HEADING,
        _ => &[],
    };
    Carried {
        valid: Valid::new(days, seconds),
        derived,
    }
}

/// What an NMEA 2000 message carries.
pub(crate) fn carried_n2k(pgn: u32, data: &[u8]) -> Carried {
    let mut carried = Carried::default();
    // The numbers whose values reach the store and need a look.
    if !matches!(
        pgn,
        126_992 | 127_250 | 128_267 | 128_275 | 129_029 | 129_033
    ) {
        return carried;
    }
    let utc = match typed(pgn, data) {
        Some(Typed::Heading(v)) => {
            if v.deviation.is_some() {
                carried.derived = &CORRECTED_HEADING;
            }
            None
        }
        Some(Typed::WaterDepth(_)) => {
            carried.derived = &DEPTHS_WITH_OFFSET;
            None
        }
        Some(Typed::DistanceLog(v)) => Some(v.utc),
        Some(Typed::GnssPosition(v)) => Some(v.utc),
        Some(Typed::SystemTime(v)) => Some(v.utc),
        Some(Typed::TimeDate(v)) => Some(v.utc),
        _ => None,
    };
    carried.valid = utc.and_then(|UtcStamp { days, seconds }| Valid::new(days, seconds));
    carried
}

/// The entry a statement was made from, for tests that compare with the rows.
#[cfg(test)]
pub(crate) fn as_entry(statement: Statement) -> Entry {
    let (path, report) = match statement.content {
        Content::Value {
            path,
            value,
            quality,
        } => (path, Report::Value { value, quality }),
        Content::NoValidData { path } => (path, Report::NoValidData),
        Content::Record(record) => panic!("a record has no row: {record:?}"),
    };
    Entry {
        key: engine_api::Key::new(statement.subject, path),
        source: statement.source,
        report,
    }
}

#[cfg(test)]
mod tests;
