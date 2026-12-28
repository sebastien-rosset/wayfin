//! Writing an alert of the engine's own to the boat's instruments (SPEC-0189): ALR and ALF for
//! NMEA 0183, and PGN 126983 with 126985 for NMEA 2000. No standard is at hand that says which
//! instrument reads which, so the user names the format (Decision 2). Nothing written says that the
//! engine takes an answer.

use crate::n2k::pgn::{EncodeError, FieldValue, Value, definitions, encode};
use crate::nmea0183::checksum;
use crate::nmea0183::encode::MAX_OUTPUT_LEN;

use super::{Origin, Outgoing, OutputGuard, OutputMessage, Protocol, Sentence};

/// Alert.
const ALERT: u32 = 126_983;
/// Alert text.
const ALERT_TEXT: u32 = 126_985;
/// The priority on the bus of both.
const BUS_PRIORITY: u8 = 2;
/// The longest text put in a message.
const LONGEST_MESSAGE_TEXT: usize = 60;
/// Characters that frame, separate or escape in a sentence.
const RESERVED: &str = ",*$!\\^~";

/// What an alert can be written as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlertFormat {
    /// ALR sentences.
    Alr,
    /// ALF sentences.
    Alf,
    /// PGN 126983 with 126985.
    Alert,
}

impl AlertFormat {
    /// The format that a connection document names so.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "alr" => Some(AlertFormat::Alr),
            "alf" => Some(AlertFormat::Alf),
            "alert" => Some(AlertFormat::Alert),
            _ => None,
        }
    }

    /// Which network it is written to.
    pub fn protocol(self) -> Protocol {
        match self {
            AlertFormat::Alr | AlertFormat::Alf => Protocol::Nmea0183,
            AlertFormat::Alert => Protocol::Nmea2000,
        }
    }
}

/// How urgent an alert that is sent is. A caution is not sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertLevel {
    /// Danger to life or the vessel now.
    Emergency,
    /// Needs action at once.
    Alarm,
    /// Needs attention soon.
    Warning,
}

/// What one report of an alert says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlertReport<'a> {
    /// The number that stays the alert's while it lives, 1 to 999.
    pub number: u16,
    /// How urgent.
    pub level: AlertLevel,
    /// Whether its condition is over.
    pub over: bool,
    /// Whether someone acknowledged it.
    pub acknowledged: bool,
    /// Whether it is quietened.
    pub silenced: bool,
    /// Counts the changes of what is said, 1 to 99 (ALF).
    pub revision: u8,
    /// A short English text; what a format cannot carry is shortened or replaced.
    pub text: &'a str,
}

impl OutputGuard {
    /// The sentences or messages that say `report` in `format`; `None` for a value that is not the
    /// engine's (ADR-0013 rule 1), or that cannot be written.
    pub fn submit_alert(
        &self,
        format: AlertFormat,
        origin: Origin,
        report: &AlertReport<'_>,
    ) -> Option<Vec<Outgoing>> {
        if origin != Origin::Engine {
            return None;
        }
        let talker = self.policy.talker.as_str();
        let number = report.number;
        match format {
            AlertFormat::Alr => {
                let condition = if report.over { 'V' } else { 'A' };
                let acknowledged = if report.acknowledged { 'A' } else { 'V' };
                // The time is left out: the engine says what is so now.
                let start = format!("{talker}ALR,,{number:03},{condition},{acknowledged},");
                Some(vec![sentence(start, report.text).into()])
            }
            AlertFormat::Alf => {
                let priority = match report.level {
                    AlertLevel::Emergency => 'E',
                    AlertLevel::Alarm => 'A',
                    AlertLevel::Warning => 'W',
                };
                let state = if report.over {
                    'N'
                } else if report.acknowledged {
                    'A'
                } else if report.silenced {
                    'S'
                } else {
                    'V'
                };
                let revision = report.revision;
                // One sentence of one, category B, no manufacturer's code, no escalation.
                let start =
                    format!("{talker}ALF,1,1,0,,B,{priority},{state},,{number},,{revision},0,");
                Some(vec![sentence(start, report.text).into()])
            }
            AlertFormat::Alert => messages(report).ok(),
        }
    }
}

/// `text` as a report carries it, before it is cut to fit.
pub fn carried_text(text: &str) -> String {
    carried(text, usize::MAX)
}

/// `text` as printable ASCII with nothing that frames or separates, at most `longest` characters.
fn carried(text: &str, longest: usize) -> String {
    text.chars()
        .take(longest)
        .map(|c| match c {
            c if RESERVED.contains(c) || c.is_control() => ' ',
            c if c.is_ascii() => c,
            _ => '?',
        })
        .collect()
}

/// The sentence that begins with `start` and ends with as much of `text` as fits.
fn sentence(start: String, text: &str) -> Sentence {
    // The `$`, the `*` and two digits of checksum.
    let room = MAX_OUTPUT_LEN.saturating_sub(start.len() + 4);
    let body = start + &carried(text, room);
    let sum = checksum(&body);
    Sentence(format!("${body}*{sum:02X}"))
}

fn write(pgn: u32, values: &[(&str, Value<'static>)]) -> Result<Outgoing, EncodeError> {
    let values: Vec<FieldValue<'_>> = values
        .iter()
        .map(|(id, value)| FieldValue {
            id,
            repetition: 0,
            inner: 0,
            value: value.clone(),
        })
        .collect();
    let definition = definitions(pgn).first().ok_or(EncodeError::TooLong)?;
    Ok(Outgoing::Message(OutputMessage {
        pgn,
        priority: BUS_PRIORITY,
        data: encode(definition, &values)?,
    }))
}

/// The state and then the text.
fn messages(report: &AlertReport<'_>) -> Result<Vec<Outgoing>, EncodeError> {
    let kind = match report.level {
        AlertLevel::Emergency => 1,
        AlertLevel::Alarm => 2,
        AlertLevel::Warning => 5,
    };
    let state = if report.over {
        1
    } else if report.acknowledged {
        4
    } else if report.silenced {
        3
    } else {
        2
    };
    // What both start with: a navigational alert of the first system of the first data source. The
    // ISO NAMEs are not known, and so are left out.
    let names = |kind: u64| {
        vec![
            ("alertType", Value::Code(kind)),
            ("alertCategory", Value::Code(0)),
            ("alertSystem", Value::Number(0.0)),
            ("alertSubSystem", Value::Number(0.0)),
            ("alertId", Value::Number(f64::from(report.number))),
            ("dataSourceInstance", Value::Number(0.0)),
            ("dataSourceIndexSource", Value::Number(0.0)),
            ("alertOccurrenceNumber", Value::Number(1.0)),
        ]
    };
    let flag = |set: bool| Value::Code(u64::from(set));
    let mut alert = names(kind);
    alert.extend([
        ("temporarySilenceStatus", flag(report.silenced)),
        ("acknowledgeStatus", flag(report.acknowledged)),
        ("escalationStatus", flag(false)),
        ("temporarySilenceSupport", flag(false)),
        ("acknowledgeSupport", flag(false)),
        ("escalationSupport", flag(false)),
        // Automatic.
        ("triggerCondition", Value::Code(1)),
        ("thresholdStatus", Value::Code(u64::from(!report.over))),
        ("alertState", Value::Code(state)),
    ]);
    let mut text = names(kind);
    text.extend([
        ("languageId", Value::Code(0)),
        (
            "alertTextDescription",
            Value::Text(carried(report.text, LONGEST_MESSAGE_TEXT)),
        ),
        ("alertLocationTextDescription", Value::Text(String::new())),
    ]);
    Ok(vec![write(ALERT, &alert)?, write(ALERT_TEXT, &text)?])
}

#[cfg(test)]
mod tests;
