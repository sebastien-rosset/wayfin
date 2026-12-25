//! What the rows found, said as statements (SPEC-0139): the basis of each value and the time the
//! message carries.

use engine_api::{Basis, Content, Statement, Valid};

use super::{Date, Entry, Sentence, UtcTime, days};
use crate::n2k::typed::{Typed, UtcStamp, typed};
use navcore::store::Report;

/// What instruments work out from other measurements.
const COMPUTED: [&str; 10] = [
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
];

/// The entries of one message, each with the time the message carries.
pub(crate) fn statements(entries: Vec<Entry>, valid: Option<Valid>) -> Vec<Statement> {
    entries
        .into_iter()
        .map(|entry| {
            let path = entry.key.path;
            let basis = if COMPUTED.contains(&path.as_str()) {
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
                valid,
            }
        })
        .collect()
}

/// The date and time a sentence carries, void or not.
pub(crate) fn valid_of(sentence: &Sentence) -> Option<Valid> {
    let (date, time): (Option<Date>, Option<UtcTime>) = match sentence {
        Sentence::Rmc(s) => (s.date, s.time),
        Sentence::Zda(s) => (s.date, s.time),
        Sentence::Gga(s) => (None, s.time),
        Sentence::Gns(s) => (None, s.time),
        Sentence::Gll(s) => (None, s.time),
        Sentence::Gst(s) => (None, s.time),
        Sentence::Gbs(s) => (None, s.time),
        Sentence::Grs(s) => (None, s.time),
        _ => return None,
    };
    let days = date.and_then(|date| u32::try_from(days(date)).ok());
    let seconds = time.map(|t| f64::from(t.hour) * 3600.0 + f64::from(t.minute) * 60.0 + t.second);
    Valid::new(days, seconds)
}

/// The date and time an NMEA 2000 message carries.
pub(crate) fn valid_of_n2k(pgn: u32, data: &[u8]) -> Option<Valid> {
    // The numbers whose values reach the store and that carry one.
    if !matches!(pgn, 126_992 | 129_029 | 129_033) {
        return None;
    }
    let UtcStamp { days, seconds } = match typed(pgn, data)? {
        Typed::SystemTime(v) => v.utc,
        Typed::GnssPosition(v) => v.utc,
        Typed::TimeDate(v) => v.utc,
        _ => return None,
    };
    Valid::new(days, seconds)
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
    };
    Entry {
        key: engine_api::Key::new(statement.subject, path),
        source: statement.source,
        report,
    }
}

#[cfg(test)]
mod tests;
