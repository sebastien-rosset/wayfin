//! Typed values of switch banks and load controllers (SPEC-0054).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never off and never zero. 127502 is a command another device sent: it is read, never applied.

use super::messages::Message;
use super::{Typed, small};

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
/// The typed value of a switch or load controller message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::BinarySwitchBankStatus(m) => Typed::SwitchBankStatus(SwitchBankStatus {
            instance: small(m.instance),
            indicators: [
                m.indicator1,
                m.indicator2,
                m.indicator3,
                m.indicator4,
                m.indicator5,
                m.indicator6,
                m.indicator7,
                m.indicator8,
                m.indicator9,
                m.indicator10,
                m.indicator11,
                m.indicator12,
                m.indicator13,
                m.indicator14,
                m.indicator15,
                m.indicator16,
                m.indicator17,
                m.indicator18,
                m.indicator19,
                m.indicator20,
                m.indicator21,
                m.indicator22,
                m.indicator23,
                m.indicator24,
                m.indicator25,
                m.indicator26,
                m.indicator27,
                m.indicator28,
            ],
        }),
        Message::SwitchBankControl(m) => Typed::SwitchBankControl(SwitchBankControl {
            instance: small(m.instance),
            switches: [
                m.switch1, m.switch2, m.switch3, m.switch4, m.switch5, m.switch6, m.switch7,
                m.switch8, m.switch9, m.switch10, m.switch11, m.switch12, m.switch13, m.switch14,
                m.switch15, m.switch16, m.switch17, m.switch18, m.switch19, m.switch20, m.switch21,
                m.switch22, m.switch23, m.switch24, m.switch25, m.switch26, m.switch27, m.switch28,
            ]
            .map(|s| s.and_then(|s| SwitchAction::from_code(s.code))),
        }),
        Message::LoadControllerConnectionStateControl(m) => Typed::LoadController(LoadController {
            sequence_id: small(m.sequence_id),
            connection_id: small(m.connection_id),
            state: small(m.state),
            status: small(m.status),
            operational_status_control: small(m.operational_status_control),
            pwm_duty_cycle: small(m.pwm_duty_cycle),
            time_on: small(m.timeon),
            time_off: small(m.timeoff),
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
