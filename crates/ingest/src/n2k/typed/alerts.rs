//! Typed values of the alert PGNs other than the text (SPEC-0050).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Nothing here raises, silences, acknowledges or escalates an alert, and nothing reaches an
//! alarm output or a command: these are values read from the bus. The database marks all five PGNs as
//! incomplete, so only what it lists is read and nothing is guessed (Decision 1).

use super::Decoded;
use super::texts::{AlertCategory, AlertType};

/// The state of an alert (the database's `ALERT_STATE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertState {
    /// 0: disabled.
    Disabled,
    /// 1: normal.
    Normal,
    /// 2: active.
    Active,
    /// 3: silenced.
    Silenced,
    /// 4: acknowledged.
    Acknowledged,
    /// 5: awaiting acknowledge.
    AwaitingAcknowledge,
}

impl AlertState {
    /// The state of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Disabled,
            1 => Self::Normal,
            2 => Self::Active,
            3 => Self::Silenced,
            4 => Self::Acknowledged,
            5 => Self::AwaitingAcknowledge,
            _ => return None,
        })
    }
}

/// How an alert was triggered (the database's `ALERT_TRIGGER_CONDITION`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertTrigger {
    /// 0: manual.
    Manual,
    /// 1: automatic.
    Auto,
    /// 2: test.
    Test,
    /// 3: disabled.
    Disabled,
}

impl AlertTrigger {
    /// The trigger of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Manual,
            1 => Self::Auto,
            2 => Self::Test,
            3 => Self::Disabled,
            _ => return None,
        })
    }
}

/// Where an alert's value is against its threshold (the database's `ALERT_THRESHOLD_STATUS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertThresholdStatus {
    /// 0: normal.
    Normal,
    /// 1: the threshold is exceeded.
    ThresholdExceeded,
    /// 2: the extreme threshold is exceeded.
    ExtremeThresholdExceeded,
    /// 3: the low threshold is exceeded.
    LowThresholdExceeded,
    /// 4: acknowledged.
    Acknowledged,
    /// 5: awaiting acknowledge.
    AwaitingAcknowledge,
}

impl AlertThresholdStatus {
    /// The status of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Normal,
            1 => Self::ThresholdExceeded,
            2 => Self::ExtremeThresholdExceeded,
            3 => Self::LowThresholdExceeded,
            4 => Self::Acknowledged,
            5 => Self::AwaitingAcknowledge,
            _ => return None,
        })
    }
}

/// What a response to an alert asks for (the database's `ALERT_RESPONSE_COMMAND`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertResponseCommand {
    /// 0: acknowledge.
    Acknowledge,
    /// 1: silence for a while.
    TemporarySilence,
    /// 2: test command off.
    TestOff,
    /// 3: test command on.
    TestOn,
}

impl AlertResponseCommand {
    /// The command of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Acknowledge,
            1 => Self::TemporarySilence,
            2 => Self::TestOff,
            3 => Self::TestOn,
            _ => return None,
        })
    }
}

/// Which alert a message is about: the nine fields that start each of the alert PGNs.
#[derive(Debug, Clone, PartialEq)]
pub struct AlertId {
    /// The type of the alert.
    pub alert_type: Option<AlertType>,
    /// The category of the alert.
    pub category: Option<AlertCategory>,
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
}

/// PGN 126983: the state of an alert.
#[derive(Debug, Clone, PartialEq)]
pub struct Alert {
    /// Which alert.
    pub id: AlertId,
    /// True when the alert is silenced for a while.
    pub temporary_silenced: Option<bool>,
    /// True when the alert is acknowledged.
    pub acknowledged: Option<bool>,
    /// True when the alert is escalated.
    pub escalated: Option<bool>,
    /// True when the source can be silenced for a while.
    pub silence_supported: Option<bool>,
    /// True when the source can be acknowledged.
    pub acknowledge_supported: Option<bool>,
    /// True when the source can escalate.
    pub escalation_supported: Option<bool>,
    /// The ISO NAME of the device that acknowledged it, as one little-endian `u64`.
    pub acknowledge_source: Option<u64>,
    /// How the alert was triggered.
    pub trigger: Option<AlertTrigger>,
    /// Where the value is against the threshold.
    pub threshold_status: Option<AlertThresholdStatus>,
    /// The priority, as sent.
    pub priority: Option<u8>,
    /// The state of the alert.
    pub state: Option<AlertState>,
}

/// PGN 126984: what someone answered to an alert.
#[derive(Debug, Clone, PartialEq)]
pub struct AlertResponse {
    /// Which alert.
    pub id: AlertId,
    /// The ISO NAME of the device that answered, as one little-endian `u64`.
    pub acknowledge_source: Option<u64>,
    /// What the answer asks for.
    pub command: Option<AlertResponseCommand>,
}

/// PGN 126986: how an alert is configured. The database gives no unit and no table for these (Decision 3).
#[derive(Debug, Clone, PartialEq)]
pub struct AlertConfiguration {
    /// Which alert.
    pub id: AlertId,
    /// The alert control, as sent.
    pub control: Option<u8>,
    /// The user-defined alert assignment, as sent.
    pub user_defined_assignment: Option<u8>,
    /// The reactivation period, as sent.
    pub reactivation_period: Option<u8>,
    /// The temporary silence period, as sent.
    pub temporary_silence_period: Option<u8>,
    /// The escalation period, as sent.
    pub escalation_period: Option<u8>,
}

/// One parameter of an alert threshold.
#[derive(Debug, Clone, PartialEq)]
pub struct ThresholdParameter {
    /// The parameter's number, as sent.
    pub number: Option<u8>,
    /// The trigger method, as sent.
    pub trigger_method: Option<u8>,
    /// The data format, as sent: it says what `level` is (Decision 2).
    pub data_format: Option<u8>,
    /// The 64 bits of the level, as sent.
    pub level: Option<u64>,
}

/// PGN 126987: the thresholds an alert was raised for.
#[derive(Debug, Clone, PartialEq)]
pub struct AlertThreshold {
    /// Which alert.
    pub id: AlertId,
    /// How many parameters the sender says follow.
    pub parameter_count: Option<u8>,
    /// The parameters that are in the payload, in order.
    pub parameters: Vec<ThresholdParameter>,
}

/// One value of an alert.
#[derive(Debug, Clone, PartialEq)]
pub struct ValueParameter {
    /// The parameter's number, as sent.
    pub number: Option<u8>,
    /// The data format, as sent: it says what `data` is (Decision 2).
    pub data_format: Option<u8>,
    /// The 64 bits of the value, as sent.
    pub data: Option<u64>,
}

/// PGN 126988: the values an alert was raised for.
#[derive(Debug, Clone, PartialEq)]
pub struct AlertValue {
    /// Which alert.
    pub id: AlertId,
    /// How many values the sender says follow.
    pub parameter_count: Option<u8>,
    /// The values that are in the payload, in order.
    pub values: Vec<ValueParameter>,
}

fn empty_id() -> AlertId {
    AlertId {
        alert_type: None,
        category: None,
        system: None,
        sub_system: None,
        alert_id: None,
        data_source: None,
        data_source_instance: None,
        data_source_index: None,
        occurrence: None,
    }
}

pub(super) fn alert(_d: &Decoded<'_>) -> Alert {
    Alert {
        id: empty_id(),
        temporary_silenced: None,
        acknowledged: None,
        escalated: None,
        silence_supported: None,
        acknowledge_supported: None,
        escalation_supported: None,
        acknowledge_source: None,
        trigger: None,
        threshold_status: None,
        priority: None,
        state: None,
    }
}

pub(super) fn alert_response(_d: &Decoded<'_>) -> AlertResponse {
    AlertResponse {
        id: empty_id(),
        acknowledge_source: None,
        command: None,
    }
}

pub(super) fn alert_configuration(_d: &Decoded<'_>) -> AlertConfiguration {
    AlertConfiguration {
        id: empty_id(),
        control: None,
        user_defined_assignment: None,
        reactivation_period: None,
        temporary_silence_period: None,
        escalation_period: None,
    }
}

pub(super) fn alert_threshold(_d: &Decoded<'_>) -> AlertThreshold {
    AlertThreshold {
        id: empty_id(),
        parameter_count: None,
        parameters: Vec::new(),
    }
}

pub(super) fn alert_value(_d: &Decoded<'_>) -> AlertValue {
    AlertValue {
        id: empty_id(),
        parameter_count: None,
        values: Vec::new(),
    }
}

#[cfg(test)]
mod tests;
