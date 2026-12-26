//! Typed values for the PGNs made of texts (SPEC-0043).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading an alert's text starts nothing: raising, silencing and acknowledging an alert belong
//! to the alert manager, and nothing here sends a message.

use super::messages::{Message, Named};
use super::satellites::non_empty;
use super::{Typed, small};

/// The type of an alert (the database's `ALERT_TYPE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertType {
    /// 1: emergency alarm.
    EmergencyAlarm,
    /// 2: alarm.
    Alarm,
    /// 5: warning.
    Warning,
    /// 8: caution.
    Caution,
}

impl AlertType {
    /// The type of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            1 => Self::EmergencyAlarm,
            2 => Self::Alarm,
            5 => Self::Warning,
            8 => Self::Caution,
            _ => return None,
        })
    }
}

/// The category of an alert (the database's `ALERT_CATEGORY`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertCategory {
    /// 0: navigational.
    Navigational,
    /// 1: technical.
    Technical,
}

impl AlertCategory {
    /// The category of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Navigational,
            1 => Self::Technical,
            _ => return None,
        })
    }
}

/// PGN 126998: what the installer wrote about the installation.
#[derive(Debug, Clone, PartialEq)]
pub struct ConfigurationInformation {
    /// The first line of the installation description.
    pub installation_description1: Option<String>,
    /// The second line of the installation description.
    pub installation_description2: Option<String>,
    /// What the maker of the device says about it.
    pub manufacturer_information: Option<String>,
}

/// PGN 127498: what an engine is, which does not change.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineStatic {
    /// The engine instance, as sent.
    pub instance: Option<u8>,
    /// The rated speed, radians per second.
    pub rated_speed: Option<f64>,
    /// The vehicle identification number of the engine.
    pub vin: Option<String>,
    /// The identifier of the engine's software.
    pub software_id: Option<String>,
}

/// PGN 126985: an alert in words.
#[derive(Debug, Clone, PartialEq)]
pub struct AlertText {
    /// The type of the alert.
    pub alert_type: Option<AlertType>,
    /// The category of the alert.
    pub alert_category: Option<AlertCategory>,
    /// The system that raised it, as sent.
    pub system: Option<u8>,
    /// The sub-system that raised it, as sent.
    pub sub_system: Option<u8>,
    /// The alert's number within its system.
    pub alert_id: Option<u16>,
    /// The ISO NAME of the device that raised it, as one little-endian `u64`.
    pub data_source: Option<u64>,
    /// The instance of the data source, as sent.
    pub data_source_instance: Option<u8>,
    /// The index of the data source, as sent.
    pub data_source_index: Option<u8>,
    /// How many times the alert has occurred, as sent.
    pub occurrence: Option<u8>,
    /// The number of the language of the texts (the database's `ALERT_LANGUAGE_ID`).
    pub language: Option<u8>,
    /// What the alert says.
    pub description: Option<String>,
    /// Where the alert says it is.
    pub location: Option<String>,
}

/// An 8 byte NAME; all ones says nothing is named.
pub(super) fn name_of(sent: Option<&Vec<u8>>) -> Option<u64> {
    <[u8; 8]>::try_from(sent?.as_slice())
        .ok()
        .map(u64::from_le_bytes)
        .filter(|name| *name != u64::MAX)
}

fn lookup<T>(sent: Option<Named>, from: fn(u64) -> Option<T>) -> Option<T> {
    sent.and_then(|s| from(s.code))
}

/// The typed value of a text message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::ConfigurationInformation(m) => {
            Typed::ConfigurationInformation(ConfigurationInformation {
                installation_description1: non_empty(m.installation_description1.as_ref()),
                installation_description2: non_empty(m.installation_description2.as_ref()),
                manufacturer_information: non_empty(m.manufacturer_information.as_ref()),
            })
        }
        Message::EngineParametersStatic(m) => Typed::EngineStatic(EngineStatic {
            instance: small(m.instance.map(|i| i.code)),
            rated_speed: m.rated_engine_speed,
            vin: non_empty(m.vin.as_ref()),
            software_id: non_empty(m.software_id.as_ref()),
        }),
        Message::AlertText(m) => Typed::AlertText(AlertText {
            alert_type: lookup(m.alert_type, AlertType::from_code),
            alert_category: lookup(m.alert_category, AlertCategory::from_code),
            system: small(m.alert_system),
            sub_system: small(m.alert_sub_system),
            alert_id: small(m.alert_id),
            data_source: name_of(m.data_source_network_id_name.as_ref()),
            data_source_instance: small(m.data_source_instance),
            data_source_index: small(m.data_source_index_source),
            occurrence: small(m.alert_occurrence_number),
            language: small(m.language_id.map(|l| l.code)),
            description: non_empty(m.alert_text_description.as_ref()),
            location: non_empty(m.alert_location_text_description.as_ref()),
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
