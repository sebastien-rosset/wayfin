//! Typed values for steering, navigation data, transmission and log PGNs (SPEC-0038).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Nothing here is a command: these are values read from the bus.

use geodesy::{Angle, Position};

use super::gnss::{UtcStamp, byte, lookup, utc_of};
use super::{
    Decoded, DirectionReference, code, direction_reference, number, position_in_range,
    signed_angle, unsigned_angle,
};

/// The direction a rudder is ordered to move (the database's `DIRECTION_RUDDER`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RudderDirection {
    /// 0: no order.
    NoOrder,
    /// 1: move to starboard.
    ToStarboard,
    /// 2: move to port.
    ToPort,
}

/// The gear a transmission is in (the database's `GEAR_STATUS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gear {
    /// 0: forward.
    Forward,
    /// 1: neutral.
    Neutral,
    /// 2: reverse.
    Reverse,
}

/// What a data source says about the data it sends (the database's `RESIDUAL_MODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataMode {
    /// 0: autonomous.
    Autonomous,
    /// 1: differential enhanced.
    DifferentialEnhanced,
    /// 2: estimated.
    Estimated,
    /// 3: simulator.
    Simulator,
    /// 4: manual.
    Manual,
}

/// How a bearing is calculated (the database's `BEARING_MODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BearingMode {
    /// 0: great circle.
    GreatCircle,
    /// 1: rhumb line.
    Rhumbline,
}

/// One bit of the transmission status (the database's `TRANSMISSION_STATUS_1`); the discriminant is the
/// bit number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TransmissionFlag {
    /// Bit 0: check the transmission.
    CheckTransmission = 0,
    /// Bit 1: over temperature.
    OverTemperature = 1,
    /// Bit 2: low oil pressure.
    LowOilPressure = 2,
    /// Bit 3: low oil level.
    LowOilLevel = 3,
    /// Bit 4: sail drive.
    SailDrive = 4,
}

impl TransmissionFlag {
    /// Every flag, in bit order.
    pub const ALL: [TransmissionFlag; 5] = [
        Self::CheckTransmission,
        Self::OverTemperature,
        Self::LowOilPressure,
        Self::LowOilLevel,
        Self::SailDrive,
    ];
}

/// The transmission status byte, as sent; the bits above 4 are named by nothing (Decision 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransmissionStatus(pub u8);

impl TransmissionStatus {
    /// The bits as sent.
    pub fn bits(self) -> u8 {
        self.0
    }

    /// Whether the flag's bit is set.
    pub fn contains(self, flag: TransmissionFlag) -> bool {
        (self.0 >> (flag as u8)) & 1 == 1
    }

    /// The flags whose bits are set, in bit order.
    pub fn flags(self) -> Vec<TransmissionFlag> {
        TransmissionFlag::ALL
            .into_iter()
            .filter(|f| self.contains(*f))
            .collect()
    }
}

impl RudderDirection {
    /// The direction of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::NoOrder,
            1 => Self::ToStarboard,
            2 => Self::ToPort,
            _ => return None,
        })
    }
}

impl Gear {
    /// The gear of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Forward,
            1 => Self::Neutral,
            2 => Self::Reverse,
            _ => return None,
        })
    }
}

impl DataMode {
    /// The mode of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::Autonomous,
            1 => Self::DifferentialEnhanced,
            2 => Self::Estimated,
            3 => Self::Simulator,
            4 => Self::Manual,
            _ => return None,
        })
    }
}

impl BearingMode {
    /// The mode of a code of the database; `None` for a code that is not in the table.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            0 => Self::GreatCircle,
            1 => Self::Rhumbline,
            _ => return None,
        })
    }
}

/// PGN 127245.
#[derive(Debug, Clone, PartialEq)]
pub struct Rudder {
    /// The instance of the rudder, as sent.
    pub instance: Option<u8>,
    /// The direction the rudder is ordered to move.
    pub direction_order: Option<RudderDirection>,
    /// The ordered angle, within half a turn either way.
    pub angle_order: Option<Angle>,
    /// The angle of the rudder, within half a turn either way.
    pub position: Option<Angle>,
}

/// PGN 127493.
#[derive(Debug, Clone, PartialEq)]
pub struct Transmission {
    /// The instance of the transmission, as sent.
    pub instance: Option<u8>,
    /// The gear.
    pub gear: Option<Gear>,
    /// The oil pressure, pascal.
    pub oil_pressure: Option<f64>,
    /// The oil temperature, kelvin.
    pub oil_temperature: Option<f64>,
    /// The status byte.
    pub status: Option<TransmissionStatus>,
}

/// PGN 128275.
#[derive(Debug, Clone, PartialEq)]
pub struct DistanceLog {
    /// The date and the time of the reading.
    pub utc: UtcStamp,
    /// The cumulative distance, metres.
    pub total: Option<f64>,
    /// The distance since the last reset, metres.
    pub trip: Option<f64>,
}

/// PGN 129283.
#[derive(Debug, Clone, PartialEq)]
pub struct CrossTrackError {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// What the sender says about the error.
    pub mode: Option<DataMode>,
    /// Whether the navigation is terminated.
    pub navigation_terminated: Option<bool>,
    /// The cross-track error, metres, signed as sent; its sign is not interpreted (Decision 1, #184).
    pub xte: Option<f64>,
}

/// PGN 129284.
#[derive(Debug, Clone, PartialEq)]
pub struct NavigationData {
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// The distance to the waypoint, metres.
    pub distance_to_waypoint: Option<f64>,
    /// What the bearings are measured against.
    pub bearing_reference: Option<DirectionReference>,
    /// Whether the perpendicular of the leg has been crossed.
    pub perpendicular_crossed: Option<bool>,
    /// Whether the arrival circle has been entered.
    pub arrival_circle_entered: Option<bool>,
    /// How the bearings are calculated.
    pub calculation: Option<BearingMode>,
    /// The estimated time of arrival.
    pub eta: UtcStamp,
    /// The bearing from the origin to the destination waypoint, in [0, 2π).
    pub bearing_origin_to_destination: Option<Angle>,
    /// The bearing from the position to the destination waypoint, in [0, 2π).
    pub bearing_position_to_destination: Option<Angle>,
    /// The number of the origin waypoint (Decision 4).
    pub origin_waypoint: Option<u32>,
    /// The number of the destination waypoint (Decision 4).
    pub destination_waypoint: Option<u32>,
    /// The position of the destination waypoint.
    pub destination: Option<Position>,
    /// The speed of closing on the waypoint, m/s, signed as sent.
    pub closing_velocity: Option<f64>,
}

/// PGN 130577.
#[derive(Debug, Clone, PartialEq)]
pub struct DirectionData {
    /// What the sender says about the data.
    pub mode: Option<DataMode>,
    /// What the course is measured against.
    pub cog_reference: Option<DirectionReference>,
    /// The sequence id, as sent.
    pub sid: Option<u8>,
    /// The course over ground, in [0, 2π).
    pub cog: Option<Angle>,
    /// The speed over ground, m/s.
    pub sog: Option<f64>,
    /// The heading, in [0, 2π).
    pub heading: Option<Angle>,
    /// The speed through water, m/s.
    pub speed_through_water: Option<f64>,
    /// The set of the current, in [0, 2π).
    pub set: Option<Angle>,
    /// The drift of the current, m/s.
    pub drift: Option<f64>,
}

fn no_utc() -> UtcStamp {
    UtcStamp {
        days: None,
        seconds: None,
    }
}

pub(super) fn rudder(d: &Decoded<'_>) -> Rudder {
    let _ = (
        byte(d, ""),
        lookup(d, "", RudderDirection::from_code),
        signed_angle(None),
    );
    Rudder {
        instance: None,
        direction_order: None,
        angle_order: None,
        position: None,
    }
}

pub(super) fn transmission(d: &Decoded<'_>) -> Transmission {
    let _ = (code(d, ""), number(d, ""));
    Transmission {
        instance: None,
        gear: None,
        oil_pressure: None,
        oil_temperature: None,
        status: None,
    }
}

pub(super) fn distance_log(d: &Decoded<'_>) -> DistanceLog {
    let _ = utc_of(d, "", "");
    DistanceLog {
        utc: no_utc(),
        total: None,
        trip: None,
    }
}

pub(super) fn cross_track_error(_d: &Decoded<'_>) -> CrossTrackError {
    CrossTrackError {
        sid: None,
        mode: None,
        navigation_terminated: None,
        xte: None,
    }
}

pub(super) fn navigation_data(_d: &Decoded<'_>) -> NavigationData {
    let _ = (
        direction_reference(None),
        unsigned_angle(None),
        position_in_range,
    );
    NavigationData {
        sid: None,
        distance_to_waypoint: None,
        bearing_reference: None,
        perpendicular_crossed: None,
        arrival_circle_entered: None,
        calculation: None,
        eta: no_utc(),
        bearing_origin_to_destination: None,
        bearing_position_to_destination: None,
        origin_waypoint: None,
        destination_waypoint: None,
        destination: None,
        closing_velocity: None,
    }
}

pub(super) fn direction_data(_d: &Decoded<'_>) -> DirectionData {
    DirectionData {
        mode: None,
        cog_reference: None,
        sid: None,
        cog: None,
        sog: None,
        heading: None,
        speed_through_water: None,
        set: None,
        drift: None,
    }
}

#[cfg(test)]
mod tests;
