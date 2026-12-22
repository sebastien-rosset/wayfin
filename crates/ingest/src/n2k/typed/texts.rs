//! Typed values for the PGNs made of texts (SPEC-0043).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Reading an alert's text starts nothing: raising, silencing and acknowledging an alert belong
//! to the alert manager, and nothing here sends a message.

use super::Decoded;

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
    pub fn from_code(_code: u64) -> Option<Self> {
        None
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
    pub fn from_code(_code: u64) -> Option<Self> {
        None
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

pub(super) fn configuration_information(_d: &Decoded<'_>) -> ConfigurationInformation {
    ConfigurationInformation {
        installation_description1: None,
        installation_description2: None,
        manufacturer_information: None,
    }
}

pub(super) fn engine_static(_d: &Decoded<'_>) -> EngineStatic {
    EngineStatic {
        instance: None,
        rated_speed: None,
        vin: None,
        software_id: None,
    }
}

pub(super) fn alert_text(_d: &Decoded<'_>) -> AlertText {
    AlertText {
        alert_type: None,
        alert_category: None,
        system: None,
        sub_system: None,
        alert_id: None,
        data_source: None,
        data_source_instance: None,
        data_source_index: None,
        occurrence: None,
        language: None,
        description: None,
        location: None,
    }
}

#[cfg(test)]
mod tests;
