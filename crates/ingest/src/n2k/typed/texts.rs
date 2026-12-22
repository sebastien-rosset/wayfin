//! Typed values for the PGNs made of texts (SPEC-0043).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading an alert's text starts nothing: raising, silencing and acknowledging an alert belong
//! to the alert manager, and nothing here sends a message.

use super::gnss::{byte, lookup};
use super::network::whole;
use super::power::instance;
use super::satellites::text;
use super::{Decoded, code, number};
use crate::n2k::pgn::Value;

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

pub(super) fn configuration_information(d: &Decoded<'_>) -> ConfigurationInformation {
    ConfigurationInformation {
        installation_description1: text(d, "installationDescription1"),
        installation_description2: text(d, "installationDescription2"),
        manufacturer_information: text(d, "manufacturerInformation"),
    }
}

pub(super) fn engine_static(d: &Decoded<'_>) -> EngineStatic {
    EngineStatic {
        instance: instance(d),
        rated_speed: number(d, "ratedEngineSpeed"),
        vin: text(d, "vin"),
        software_id: text(d, "softwareId"),
    }
}

pub(super) fn alert_text(d: &Decoded<'_>) -> AlertText {
    AlertText {
        alert_type: lookup(d, "alertType", AlertType::from_code),
        alert_category: lookup(d, "alertCategory", AlertCategory::from_code),
        system: byte(d, "alertSystem"),
        sub_system: byte(d, "alertSubSystem"),
        alert_id: whole(d, "alertId"),
        data_source: name(d, "dataSourceNetworkIdName"),
        data_source_instance: byte(d, "dataSourceInstance"),
        data_source_index: byte(d, "dataSourceIndexSource"),
        occurrence: byte(d, "alertOccurrenceNumber"),
        language: code(d, "languageId").and_then(|c| u8::try_from(c).ok()),
        description: text(d, "alertTextDescription"),
        location: text(d, "alertLocationTextDescription"),
    }
}

/// An ISO NAME as one little-endian number; all ones is "not available", as for any field of 64 bits.
pub(super) fn name(d: &Decoded<'_>, id: &str) -> Option<u64> {
    match &d.fields.iter().find(|f| f.info.id == id)?.value {
        Value::Bytes(bytes) => <[u8; 8]>::try_from(*bytes)
            .ok()
            .map(u64::from_le_bytes)
            .filter(|name| *name != u64::MAX),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
