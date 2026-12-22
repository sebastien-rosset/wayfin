//! Typed values of switch banks and load controllers (SPEC-0054).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never off and never zero. 127502 is a command another device sent: it is read, never applied.

use super::Decoded;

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

pub(super) fn switch_bank_status(_d: &Decoded<'_>) -> SwitchBankStatus {
    SwitchBankStatus {
        instance: None,
        indicators: [None; BANK_SIZE],
    }
}

pub(super) fn switch_bank_control(_d: &Decoded<'_>) -> SwitchBankControl {
    SwitchBankControl {
        instance: None,
        switches: [None; BANK_SIZE],
    }
}

pub(super) fn load_controller(_d: &Decoded<'_>) -> LoadController {
    LoadController {
        sequence_id: None,
        connection_id: None,
        state: None,
        status: None,
        operational_status_control: None,
        pwm_duty_cycle: None,
        time_on: None,
        time_off: None,
    }
}

#[cfg(test)]
mod tests;
