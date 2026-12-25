//! Alert sentences: ALF, ALC, ARC, ACN and ALA (SPEC-0119).

use super::*;

/// The highest alert identifier (SPEC-0119, criterion 7).
const MAX_ALERT_IDENTIFIER: u32 = 99_999;

/// The category of an alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertCategory {
    /// `A`.
    A,
    /// `B`.
    B,
    /// `C`.
    C,
}

/// The priority of an alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertPriority {
    /// `E`.
    Emergency,
    /// `A`.
    Alarm,
    /// `W`.
    Warning,
    /// `C`.
    Caution,
}

/// The state of an alert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertState {
    /// `A`.
    Acknowledged,
    /// `S`.
    Silenced,
    /// `O`: active, responsibility transferred.
    Transferred,
    /// `U`: rectified, not acknowledged.
    RectifiedUnacknowledged,
    /// `V`.
    Unacknowledged,
    /// `N`.
    Normal,
}

/// What an ACN asks for, or an ARC refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertCommand {
    /// `A`.
    Acknowledge,
    /// `Q`: request or repeat the information.
    Request,
    /// `O`: transfer responsibility.
    Transfer,
    /// `S`.
    Silence,
}

/// Which alert of which equipment is meant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertKey {
    /// Manufacturer's mnemonic code; absent for a standardised alert.
    pub manufacturer: Option<String>,
    /// Alert identifier, up to 99999.
    pub identifier: Option<u32>,
    /// Instance of that alert.
    pub instance: Option<u32>,
}

/// ALF: one alert. A long text continues in a second sentence, which is not assembled here.
#[derive(Debug, Clone, PartialEq)]
pub struct Alf {
    /// Who sent it.
    pub talker: Talker,
    /// Sentences in this message, 1 or 2.
    pub total_sentences: Option<u8>,
    /// This sentence's place; 0 is accepted (SPEC-0119, Decision 4).
    pub number: Option<u8>,
    /// Ties the sentences of one message together, 0 to 9.
    pub message_id: Option<u8>,
    /// UTC time of the last change.
    pub time: Option<UtcTime>,
    /// Category.
    pub category: Option<AlertCategory>,
    /// Priority.
    pub priority: Option<AlertPriority>,
    /// State.
    pub state: Option<AlertState>,
    /// Which alert.
    pub alert: AlertKey,
    /// Revision counter, 1 to 99.
    pub revision: Option<u8>,
    /// Escalation counter, 0 to 9.
    pub escalation: Option<u8>,
    /// Alert text.
    pub text: Option<String>,
}

/// One entry of an ALC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertListEntry {
    /// Which alert.
    pub alert: AlertKey,
    /// Revision counter, 1 to 99.
    pub revision: Option<u8>,
}

/// ALC: part of the cyclic list of alerts.
#[derive(Debug, Clone, PartialEq)]
pub struct Alc {
    /// Who sent it.
    pub talker: Talker,
    /// Sentences in this list, 1 to 16.
    pub total_sentences: Option<u8>,
    /// This sentence's place.
    pub number: Option<u8>,
    /// Ties the sentences of one list together, 0 to 99.
    pub message_id: Option<u8>,
    /// The alerts in this sentence.
    pub entries: Vec<AlertListEntry>,
}

/// ARC: an alert command was refused.
#[derive(Debug, Clone, PartialEq)]
pub struct Arc {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time.
    pub time: Option<UtcTime>,
    /// Which alert.
    pub alert: AlertKey,
    /// The refused command.
    pub command: Option<AlertCommand>,
}

/// ACN: an alert command. Decoding it acts on nothing.
#[derive(Debug, Clone, PartialEq)]
pub struct Acn {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time.
    pub time: Option<UtcTime>,
    /// Which alert.
    pub alert: AlertKey,
    /// The command.
    pub command: Option<AlertCommand>,
    /// Sentence status flag, as sent (`C` for a command).
    pub status_flag: Option<String>,
}

/// ALA: a system fault or alarm.
#[derive(Debug, Clone, PartialEq)]
pub struct Ala {
    /// Who sent it.
    pub talker: Talker,
    /// UTC time of the event.
    pub time: Option<UtcTime>,
    /// System indicator of the source.
    pub system: Option<String>,
    /// Subsystem indicator.
    pub subsystem: Option<String>,
    /// Equipment instance, 0 to 99.
    pub instance: Option<u8>,
    /// Alarm type, 0 to 999.
    pub alarm_type: Option<u32>,
    /// Condition, as sent (`N` normal, `H` fault).
    pub condition: Option<String>,
    /// Acknowledge state, as sent (`A`, `H`, `V`, `O`).
    pub acknowledge_state: Option<String>,
    /// Description.
    pub message: Option<String>,
}

fn alert_key(manufacturer: &str, identifier: &str, instance: &str) -> Result<AlertKey, ParseError> {
    Ok(AlertKey {
        manufacturer: plain_text(manufacturer, Field::Text)?,
        identifier: whole(identifier, Field::AlertIdentifier, 0, MAX_ALERT_IDENTIFIER)?,
        instance: whole(instance, Field::Instance, 0, u32::MAX)?,
    })
}

fn alert_command(text: &str) -> Result<Option<AlertCommand>, ParseError> {
    match text {
        "" => Ok(None),
        "A" => Ok(Some(AlertCommand::Acknowledge)),
        "Q" => Ok(Some(AlertCommand::Request)),
        "O" => Ok(Some(AlertCommand::Transfer)),
        "S" => Ok(Some(AlertCommand::Silence)),
        _ => Err(ParseError::InvalidIndicator(Field::AlertCommand)),
    }
}

pub(super) fn decode_alf(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let category = match at(f, 4) {
        "" => None,
        "A" => Some(AlertCategory::A),
        "B" => Some(AlertCategory::B),
        "C" => Some(AlertCategory::C),
        _ => return Err(ParseError::InvalidIndicator(Field::AlertCategory)),
    };
    let priority = match at(f, 5) {
        "" => None,
        "E" => Some(AlertPriority::Emergency),
        "A" => Some(AlertPriority::Alarm),
        "W" => Some(AlertPriority::Warning),
        "C" => Some(AlertPriority::Caution),
        _ => return Err(ParseError::InvalidIndicator(Field::AlertPriority)),
    };
    let state = match at(f, 6) {
        "" => None,
        "A" => Some(AlertState::Acknowledged),
        "S" => Some(AlertState::Silenced),
        "O" => Some(AlertState::Transferred),
        "U" => Some(AlertState::RectifiedUnacknowledged),
        "V" => Some(AlertState::Unacknowledged),
        "N" => Some(AlertState::Normal),
        _ => return Err(ParseError::InvalidIndicator(Field::AlertState)),
    };
    Ok(Sentence::Alf(Alf {
        talker,
        total_sentences: whole_u8(at(f, 0), Field::Total, 1, 2)?,
        number: whole_u8(at(f, 1), Field::Number, 0, 2)?,
        message_id: whole_u8(at(f, 2), Field::TextId, 0, 9)?,
        time: time(at(f, 3))?,
        category,
        priority,
        state,
        alert: alert_key(at(f, 7), at(f, 8), at(f, 9))?,
        revision: whole_u8(at(f, 10), Field::Revision, 1, 99)?,
        escalation: whole_u8(at(f, 11), Field::Escalation, 0, 9)?,
        text: plain_text(&f.get(12..).unwrap_or_default().join(","), Field::Text)?,
    }))
}

pub(super) fn decode_alc(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    let found = f.len();
    let count = whole(at(f, 3), Field::Entries, 0, u32::MAX)?.unwrap_or(0);
    let entries = f.get(4..).unwrap_or_default();
    let (entries, rest) = entries.as_chunks::<4>();
    if !rest.is_empty() || u32::try_from(entries.len()) != Ok(count) {
        return Err(ParseError::FieldCount { found });
    }
    Ok(Sentence::Alc(Alc {
        talker,
        total_sentences: whole_u8(at(f, 0), Field::Total, 1, 16)?,
        number: whole_u8(at(f, 1), Field::Number, 1, 16)?,
        message_id: whole_u8(at(f, 2), Field::TextId, 0, 99)?,
        entries: entries
            .iter()
            .map(|entry| {
                Ok(AlertListEntry {
                    alert: alert_key(entry[0], entry[1], entry[2])?,
                    revision: whole_u8(entry[3], Field::Revision, 1, 99)?,
                })
            })
            .collect::<Result<_, ParseError>>()?,
    }))
}

pub(super) fn decode_arc(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Arc(Arc {
        talker,
        time: time(at(f, 0))?,
        alert: alert_key(at(f, 1), at(f, 2), at(f, 3))?,
        command: alert_command(at(f, 4))?,
    }))
}

pub(super) fn decode_acn(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Acn(Acn {
        talker,
        time: time(at(f, 0))?,
        alert: alert_key(at(f, 1), at(f, 2), at(f, 3))?,
        command: alert_command(at(f, 4))?,
        status_flag: plain_text(at(f, 5), Field::Status)?,
    }))
}

pub(super) fn decode_ala(talker: Talker, f: &[&str]) -> Result<Sentence, ParseError> {
    Ok(Sentence::Ala(Ala {
        talker,
        time: time(at(f, 0))?,
        system: plain_text(at(f, 1), Field::Text)?,
        subsystem: plain_text(at(f, 2), Field::Text)?,
        instance: whole_u8(at(f, 3), Field::Instance, 0, 99)?,
        alarm_type: whole(at(f, 4), Field::AlertIdentifier, 0, 999)?,
        condition: plain_text(at(f, 5), Field::Condition)?,
        acknowledge_state: plain_text(at(f, 6), Field::Acknowledge)?,
        message: plain_text(&f.get(7..).unwrap_or_default().join(","), Field::Text)?,
    }))
}
