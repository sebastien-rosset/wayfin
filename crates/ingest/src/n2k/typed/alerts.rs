//! Typed values of the alert PGNs other than the text (SPEC-0050).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Nothing here raises, silences, acknowledges or escalates an alert, and nothing reaches an
//! alarm output or a command: these are values read from the bus. The database marks all five PGNs as
//! incomplete, so only what it lists is read and nothing is guessed (Decision 1).

use super::messages::{Message, Named};
use super::steering::yes_no_code;
use super::texts::{AlertCategory, AlertType, name_of};
use super::{Typed, small};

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

/// The fields that name an alert, which every alert message starts with.
macro_rules! id {
    ($m:ident) => {
        AlertId {
            alert_type: lookup($m.alert_type, AlertType::from_code),
            category: lookup($m.alert_category, AlertCategory::from_code),
            system: small($m.alert_system),
            sub_system: small($m.alert_sub_system),
            alert_id: small($m.alert_id),
            data_source: name_of($m.data_source_network_id_name.as_ref()),
            data_source_instance: small($m.data_source_instance),
            data_source_index: small($m.data_source_index_source),
            occurrence: small($m.alert_occurrence_number),
        }
    };
}

fn lookup<T>(sent: Option<Named>, from: fn(u64) -> Option<T>) -> Option<T> {
    sent.and_then(|s| from(s.code))
}

/// The typed value of an alert message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::Alert(m) => Typed::Alert(Alert {
            id: id!(m),
            temporary_silenced: lookup(m.temporary_silence_status, yes_no_code),
            acknowledged: lookup(m.acknowledge_status, yes_no_code),
            escalated: lookup(m.escalation_status, yes_no_code),
            silence_supported: lookup(m.temporary_silence_support, yes_no_code),
            acknowledge_supported: lookup(m.acknowledge_support, yes_no_code),
            escalation_supported: lookup(m.escalation_support, yes_no_code),
            acknowledge_source: name_of(m.acknowledge_source_network_id_name.as_ref()),
            trigger: lookup(m.trigger_condition, AlertTrigger::from_code),
            threshold_status: lookup(m.threshold_status, AlertThresholdStatus::from_code),
            priority: small(m.alert_priority),
            state: lookup(m.alert_state, AlertState::from_code),
        }),
        Message::AlertResponse(m) => Typed::AlertResponse(AlertResponse {
            id: id!(m),
            acknowledge_source: name_of(m.acknowledge_source_network_id_name.as_ref()),
            command: lookup(m.response_command, AlertResponseCommand::from_code),
        }),
        Message::AlertConfiguration(m) => Typed::AlertConfiguration(AlertConfiguration {
            id: id!(m),
            control: small(m.alert_control),
            user_defined_assignment: small(m.user_defined_alert_assignment),
            reactivation_period: small(m.reactivation_period),
            temporary_silence_period: small(m.temporary_silence_period),
            escalation_period: small(m.escalation_period),
        }),
        Message::AlertThreshold(m) => Typed::AlertThreshold(AlertThreshold {
            id: id!(m),
            parameter_count: small(m.number_of_parameters),
            parameters: m
                .items
                .iter()
                .map(|i| ThresholdParameter {
                    number: small(i.parameter_number),
                    trigger_method: small(i.trigger_method),
                    data_format: small(i.threshold_data_format),
                    level: i.threshold_level,
                })
                .collect(),
        }),
        Message::AlertValue(m) => Typed::AlertValue(AlertValue {
            id: id!(m),
            parameter_count: small(m.number_of_parameters),
            values: m
                .items
                .iter()
                .map(|i| ValueParameter {
                    number: small(i.value_parameter_number),
                    data_format: small(i.value_data_format),
                    data: i.value_data,
                })
                .collect(),
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
