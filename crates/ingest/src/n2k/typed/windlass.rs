//! Typed values of the anchor windlass (SPEC-0059).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never off and never zero. 128776 says what a windlass is told to do: it is read, never sent.

use super::Decoded;
use super::gnss::{byte, lookup};
use super::number;
use super::steering::yes_no;
use super::{Value, code};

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
fn events(d: &Decoded<'_>, id: &str) -> Option<u8> {
    code(d, id).and_then(|bits| u8::try_from(bits).ok())
}

/// The one byte of a binary field. 255 is "not available" on the bus, so it is absent (SPEC-0059 Decision 1).
fn first_byte(d: &Decoded<'_>, id: &str) -> Option<u8> {
    match d.fields.iter().find(|f| f.info.id == id).map(|f| &f.value) {
        Some(Value::Bytes(bytes)) => bytes.first().copied().filter(|b| *b != u8::MAX),
        _ => None,
    }
}

pub(super) fn windlass_control(d: &Decoded<'_>) -> WindlassControl {
    WindlassControl {
        sequence_id: byte(d, "sid"),
        windlass_id: byte(d, "windlassId"),
        direction: lookup(d, "windlassDirectionControl", WindlassDirection::from_code),
        anchor_docking_control: yes_no(d, "anchorDockingControl"),
        speed_type: lookup(d, "speedControlType", SpeedType::from_code),
        speed_control: first_byte(d, "speedControl"),
        power_enabled: yes_no(d, "powerEnable"),
        mechanical_lock: yes_no(d, "mechanicalLock"),
        deck_wash: yes_no(d, "deckAndAnchorWash"),
        anchor_light: yes_no(d, "anchorLight"),
        command_timeout: number(d, "commandTimeout"),
        events: events(d, "windlassControlEvents").map(WindlassControlEvents),
    }
}

pub(super) fn windlass_operating(d: &Decoded<'_>) -> WindlassOperatingStatus {
    WindlassOperatingStatus {
        sequence_id: byte(d, "sid"),
        windlass_id: byte(d, "windlassId"),
        direction: lookup(d, "windlassDirectionControl", WindlassDirection::from_code),
        motion: lookup(d, "windlassMotionStatus", WindlassMotion::from_code),
        rode_type: lookup(d, "rodeTypeStatus", RodeType::from_code),
        rode_length: number(d, "rodeCounterValue"),
        line_speed: number(d, "windlassLineSpeed"),
        docking: lookup(d, "anchorDockingStatus", DockingStatus::from_code),
        events: events(d, "windlassOperatingEvents").map(WindlassOperatingEvents),
    }
}

pub(super) fn windlass_monitoring(d: &Decoded<'_>) -> WindlassMonitoringStatus {
    WindlassMonitoringStatus {
        sequence_id: byte(d, "sid"),
        windlass_id: byte(d, "windlassId"),
        events: events(d, "windlassMonitoringEvents").map(WindlassMonitoringEvents),
        controller_voltage: number(d, "controllerVoltage"),
        motor_current: number(d, "motorCurrent"),
        motor_time: number(d, "totalMotorTime"),
    }
}

#[cfg(test)]
mod tests;
