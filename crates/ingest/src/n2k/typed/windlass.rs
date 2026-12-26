//! Typed values of the anchor windlass (SPEC-0059).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never off and never zero. 128776 says what a windlass is told to do: it is read, never sent.

use super::messages::{Message, Named};
use super::{Typed, small};

/// Which way the windlass is told to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindlassDirection {
    /// 0: off.
    Off,
    /// 1: down.
    Down,
    /// 2: up.
    Up,
}

impl WindlassDirection {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Off,
            1 => Self::Down,
            2 => Self::Up,
            _ => return None,
        })
    }
}

/// What the windlass is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindlassMotion {
    /// 0: stopped.
    Stopped,
    /// 1: paying out.
    Deploying,
    /// 2: hauling in.
    Retrieving,
}

impl WindlassMotion {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Stopped,
            1 => Self::Deploying,
            2 => Self::Retrieving,
            _ => return None,
        })
    }
}

/// What is at the gypsy now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RodeType {
    /// 0: chain.
    Chain,
    /// 1: rope.
    Rope,
}

impl RodeType {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Chain,
            1 => Self::Rope,
            _ => return None,
        })
    }
}

/// Whether the anchor is home.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockingStatus {
    /// 0: not docked.
    NotDocked,
    /// 1: fully docked.
    FullyDocked,
}

impl DockingStatus {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::NotDocked,
            1 => Self::FullyDocked,
            _ => return None,
        })
    }
}

/// How the windlass speed can be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpeedType {
    /// 0: single speed.
    Single,
    /// 1: dual speed.
    Dual,
    /// 2: proportional speed.
    Proportional,
}

impl SpeedType {
    /// The value of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Single,
            1 => Self::Dual,
            2 => Self::Proportional,
            _ => return None,
        })
    }
}

/// One bit of [`WindlassControlEvents`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindlassControlEvent {
    /// Bit 0: another device is controlling the windlass.
    AnotherDeviceControlling,
}

impl WindlassControlEvent {
    /// Every flag, in bit order.
    pub const ALL: [WindlassControlEvent; 1] = [Self::AnotherDeviceControlling];
}

/// The control events; bits above 0 are named by nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindlassControlEvents(pub u8);

impl WindlassControlEvents {
    /// The bits as sent.
    pub fn bits(self) -> u8 {
        self.0
    }

    /// Whether the flag's bit is set.
    pub fn contains(self, flag: WindlassControlEvent) -> bool {
        (self.0 >> (flag as u8)) & 1 == 1
    }

    /// The flags whose bits are set, in bit order.
    pub fn flags(self) -> Vec<WindlassControlEvent> {
        WindlassControlEvent::ALL
            .into_iter()
            .filter(|f| self.contains(*f))
            .collect()
    }
}

/// One bit of [`WindlassOperatingEvents`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindlassOperatingEvent {
    /// Bit 0: system error.
    SystemError,
    /// Bit 1: sensor error.
    SensorError,
    /// Bit 2: no windlass motion detected.
    NoMotionDetected,
    /// Bit 3: retrieval docking distance reached.
    DockingDistanceReached,
    /// Bit 4: end of rode reached.
    EndOfRode,
}

impl WindlassOperatingEvent {
    /// Every flag, in bit order.
    pub const ALL: [WindlassOperatingEvent; 5] = [
        Self::SystemError,
        Self::SensorError,
        Self::NoMotionDetected,
        Self::DockingDistanceReached,
        Self::EndOfRode,
    ];
}

/// The operating events; bits above 4 are named by nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindlassOperatingEvents(pub u8);

impl WindlassOperatingEvents {
    /// The bits as sent.
    pub fn bits(self) -> u8 {
        self.0
    }

    /// Whether the flag's bit is set.
    pub fn contains(self, flag: WindlassOperatingEvent) -> bool {
        (self.0 >> (flag as u8)) & 1 == 1
    }

    /// The flags whose bits are set, in bit order.
    pub fn flags(self) -> Vec<WindlassOperatingEvent> {
        WindlassOperatingEvent::ALL
            .into_iter()
            .filter(|f| self.contains(*f))
            .collect()
    }
}

/// One bit of [`WindlassMonitoringEvents`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindlassMonitoringEvent {
    /// Bit 0: controller under voltage cut-out.
    UnderVoltage,
    /// Bit 1: controller over current cut-out.
    OverCurrent,
    /// Bit 2: controller over temperature cut-out.
    OverTemperature,
    /// Bit 3: manufacturer defined.
    ManufacturerDefined,
}

impl WindlassMonitoringEvent {
    /// Every flag, in bit order.
    pub const ALL: [WindlassMonitoringEvent; 4] = [
        Self::UnderVoltage,
        Self::OverCurrent,
        Self::OverTemperature,
        Self::ManufacturerDefined,
    ];
}

/// The monitoring events; bits above 3 are named by nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindlassMonitoringEvents(pub u8);

impl WindlassMonitoringEvents {
    /// The bits as sent.
    pub fn bits(self) -> u8 {
        self.0
    }

    /// Whether the flag's bit is set.
    pub fn contains(self, flag: WindlassMonitoringEvent) -> bool {
        (self.0 >> (flag as u8)) & 1 == 1
    }

    /// The flags whose bits are set, in bit order.
    pub fn flags(self) -> Vec<WindlassMonitoringEvent> {
        WindlassMonitoringEvent::ALL
            .into_iter()
            .filter(|f| self.contains(*f))
            .collect()
    }
}

/// PGN 128776: what a windlass is set to do.
#[derive(Debug, Clone, PartialEq)]
pub struct WindlassControl {
    /// The sequence id.
    pub sequence_id: Option<u8>,
    /// Which windlass.
    pub windlass_id: Option<u8>,
    /// The direction commanded.
    pub direction: Option<WindlassDirection>,
    /// Whether anchor docking control is on.
    pub anchor_docking_control: Option<bool>,
    /// The kind of speed control.
    pub speed_type: Option<SpeedType>,
    /// The speed setting as sent; its meaning depends on the speed type.
    pub speed_control: Option<u8>,
    /// Whether power is enabled.
    pub power_enabled: Option<bool>,
    /// Whether the mechanical lock is on.
    pub mechanical_lock: Option<bool>,
    /// Whether the deck and anchor wash is on.
    pub deck_wash: Option<bool>,
    /// Whether the anchor light is on.
    pub anchor_light: Option<bool>,
    /// Seconds after which a command lapses.
    pub command_timeout: Option<f64>,
    /// The control events.
    pub events: Option<WindlassControlEvents>,
}

/// PGN 128777: what a windlass is doing.
#[derive(Debug, Clone, PartialEq)]
pub struct WindlassOperatingStatus {
    /// The sequence id.
    pub sequence_id: Option<u8>,
    /// Which windlass.
    pub windlass_id: Option<u8>,
    /// The direction commanded.
    pub direction: Option<WindlassDirection>,
    /// What it is doing.
    pub motion: Option<WindlassMotion>,
    /// Chain or rope at the gypsy.
    pub rode_type: Option<RodeType>,
    /// The rode counter, metres.
    pub rode_length: Option<f64>,
    /// Metres per second.
    pub line_speed: Option<f64>,
    /// Whether the anchor is home.
    pub docking: Option<DockingStatus>,
    /// The operating events.
    pub events: Option<WindlassOperatingEvents>,
}

/// PGN 128778: a windlass's supply and running time.
#[derive(Debug, Clone, PartialEq)]
pub struct WindlassMonitoringStatus {
    /// The sequence id.
    pub sequence_id: Option<u8>,
    /// Which windlass.
    pub windlass_id: Option<u8>,
    /// The monitoring events.
    pub events: Option<WindlassMonitoringEvents>,
    /// Volts.
    pub controller_voltage: Option<f64>,
    /// Amperes.
    pub motor_current: Option<f64>,
    /// Seconds of running.
    pub motor_time: Option<f64>,
}

/// The bit field as sent; absent when its bits are not all in the message.
/// The first byte of a speed setting; all ones says nothing is set.
fn first_byte(sent: Option<&Vec<u8>>) -> Option<u8> {
    sent.and_then(|b| b.first().copied())
        .filter(|b| *b != u8::MAX)
}

fn lookup<T>(sent: Option<Named>, from: fn(u64) -> Option<T>) -> Option<T> {
    sent.and_then(|s| from(s.code))
}

/// The typed value of a windlass message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::WindlassControlStatus(m) => Typed::WindlassControl(WindlassControl {
            sequence_id: small(m.sid),
            windlass_id: small(m.windlass_id),
            direction: lookup(m.windlass_direction_control, WindlassDirection::from_code),
            anchor_docking_control: m.anchor_docking_control,
            speed_type: lookup(m.speed_control_type, SpeedType::from_code),
            speed_control: first_byte(m.speed_control.as_ref()),
            power_enabled: m.power_enable,
            mechanical_lock: m.mechanical_lock,
            deck_wash: m.deck_and_anchor_wash,
            anchor_light: m.anchor_light,
            command_timeout: m.command_timeout,
            events: small(m.windlass_control_events).map(WindlassControlEvents),
        }),
        Message::AnchorWindlassOperatingStatus(m) => {
            Typed::WindlassOperatingStatus(WindlassOperatingStatus {
                sequence_id: small(m.sid),
                windlass_id: small(m.windlass_id),
                direction: lookup(m.windlass_direction_control, WindlassDirection::from_code),
                motion: lookup(m.windlass_motion_status, WindlassMotion::from_code),
                rode_type: lookup(m.rode_type_status, RodeType::from_code),
                rode_length: m.rode_counter_value,
                line_speed: m.windlass_line_speed,
                docking: lookup(m.anchor_docking_status, DockingStatus::from_code),
                events: small(m.windlass_operating_events).map(WindlassOperatingEvents),
            })
        }
        Message::AnchorWindlassMonitoringStatus(m) => {
            Typed::WindlassMonitoringStatus(WindlassMonitoringStatus {
                sequence_id: small(m.sid),
                windlass_id: small(m.windlass_id),
                events: small(m.windlass_monitoring_events).map(WindlassMonitoringEvents),
                controller_voltage: m.controller_voltage,
                motor_current: m.motor_current,
                motor_time: m.total_motor_time,
            })
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
