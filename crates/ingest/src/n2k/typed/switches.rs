//! Typed values of switch banks and load controllers (SPEC-0054).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never off and never zero. 127502 is a command another device sent: it is read, never applied.

use super::Decoded;
use super::code;
use super::gnss::byte;
use super::power::instance;

/// How many switches or indicators one bank has.
pub const BANK_SIZE: usize = 28;

/// What a switch bank control asks of one switch (the database's `OFF_ON_CONTROL`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchAction {
    /// 0: switch off.
    Off,
    /// 1: switch on.
    On,
    /// 3: leave it as it is.
    NoChange,
}

impl SwitchAction {
    /// The action of a code of the database; `None` for "reserved" and for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Off,
            1 => Self::On,
            3 => Self::NoChange,
            _ => return None,
        })
    }
}

/// PGN 127501: which circuits of a bank are on.
#[derive(Debug, Clone, PartialEq)]
pub struct SwitchBankStatus {
    /// The bank instance, as sent.
    pub instance: Option<u8>,
    /// Indicator 1 first.
    pub indicators: [Option<bool>; BANK_SIZE],
}

/// PGN 127502: what a device asked a bank to do.
#[derive(Debug, Clone, PartialEq)]
pub struct SwitchBankControl {
    /// The bank instance, as sent.
    pub instance: Option<u8>,
    /// Switch 1 first.
    pub switches: [Option<SwitchAction>; BANK_SIZE],
}

/// PGN 127500: the state of a load controller connection; every number as sent (SPEC-0054 Decision 2).
#[derive(Debug, Clone, PartialEq)]
pub struct LoadController {
    /// The sequence id.
    pub sequence_id: Option<u8>,
    /// The connection id.
    pub connection_id: Option<u8>,
    /// The state.
    pub state: Option<u8>,
    /// The status.
    pub status: Option<u8>,
    /// The operational status and control.
    pub operational_status_control: Option<u8>,
    /// The PWM duty cycle.
    pub pwm_duty_cycle: Option<u8>,
    /// The time on.
    pub time_on: Option<u8>,
    /// The time off.
    pub time_off: Option<u8>,
}

/// The code of switch or indicator `n` (from 1) of a bank.
fn position(d: &Decoded<'_>, prefix: &str, n: usize) -> Option<u64> {
    code(d, &format!("{prefix}{n}"))
}

pub(super) fn switch_bank_status(d: &Decoded<'_>) -> SwitchBankStatus {
    SwitchBankStatus {
        instance: instance(d),
        indicators: core::array::from_fn(|i| match position(d, "indicator", i + 1) {
            Some(0) => Some(false),
            Some(1) => Some(true),
            _ => None,
        }),
    }
}

pub(super) fn switch_bank_control(d: &Decoded<'_>) -> SwitchBankControl {
    SwitchBankControl {
        instance: instance(d),
        switches: core::array::from_fn(|i| {
            position(d, "switch", i + 1).and_then(SwitchAction::from_code)
        }),
    }
}

pub(super) fn load_controller(d: &Decoded<'_>) -> LoadController {
    LoadController {
        sequence_id: byte(d, "sequenceId"),
        connection_id: byte(d, "connectionId"),
        state: byte(d, "state"),
        status: byte(d, "status"),
        operational_status_control: byte(d, "operationalStatusControl"),
        pwm_duty_cycle: byte(d, "pwmDutyCycle"),
        time_on: byte(d, "timeon"),
        time_off: byte(d, "timeoff"),
    }
}

#[cfg(test)]
mod tests;
