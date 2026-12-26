//! Typed values for steering, navigation data, transmission and log PGNs (SPEC-0038).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Nothing here is a command: these are values read from the bus.

use geodesy::{Angle, Position};

use crate::nmea0183::parse::{CrossTrack, Steer};

use super::gnss::{UtcStamp, byte, lookup, recognised, utc_of};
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
    /// Sent and not recognised: a number the database does not list, or "out of range". It is not live.
    Unrecognised,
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

/// PGN 130576 (SPEC-0097). Each tab is the signed share that the message carries.
#[derive(Debug, Clone, PartialEq)]
pub struct SmallCraftStatus {
    /// The port trim tab, as a ratio.
    pub port_trim_tab: Option<f64>,
    /// The starboard trim tab, as a ratio.
    pub starboard_trim_tab: Option<f64>,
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
    /// The cross-track error, metres, signed as sent: positive when the boat is right of the track,
    /// as Signal K reads it and as a recording confirms (SPEC-0084). Use
    /// [`cross_track`](Self::cross_track) rather than the sign.
    pub xte: Option<f64>,
}

impl CrossTrackError {
    /// The error as NMEA 0183 states it, a distance and the way to steer (SPEC-0084); `None` when
    /// the error is not known. On the track there is no way to steer.
    pub fn cross_track(&self) -> Option<CrossTrack> {
        let xte = self.xte?;
        let steer = if xte > 0.0 {
            Some(Steer::Left)
        } else if xte < 0.0 {
            Some(Steer::Right)
        } else {
            None
        };
        Some(CrossTrack {
            distance: xte.abs(),
            steer,
        })
    }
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

/// A yes-no lookup: `Some(true)` for yes, `Some(false)` for no, else absent.
pub(super) fn yes_no(d: &Decoded<'_>, id: &str) -> Option<bool> {
    match code(d, id) {
        Some(0) => Some(false),
        Some(1) => Some(true),
        _ => None,
    }
}

/// A whole number of 32 bits, as sent.
fn number32(d: &Decoded<'_>, id: &str) -> Option<u32> {
    number(d, id).and_then(|n| u32::try_from(n as u64).ok())
}

pub(super) fn small_craft_status(d: &Decoded<'_>) -> SmallCraftStatus {
    SmallCraftStatus {
        port_trim_tab: number(d, "portTrimTab"),
        starboard_trim_tab: number(d, "starboardTrimTab"),
    }
}

pub(super) fn rudder(d: &Decoded<'_>) -> Rudder {
    Rudder {
        instance: byte(d, "instance"),
        direction_order: lookup(d, "directionOrder", RudderDirection::from_code),
        angle_order: signed_angle(number(d, "angleOrder")),
        position: signed_angle(number(d, "position")),
    }
}

pub(super) fn transmission(d: &Decoded<'_>) -> Transmission {
    Transmission {
        instance: code(d, "instance").and_then(|c| u8::try_from(c).ok()),
        gear: lookup(d, "transmissionGear", Gear::from_code),
        oil_pressure: number(d, "oilPressure"),
        oil_temperature: number(d, "oilTemperature"),
        status: code(d, "discreteStatus1")
            .and_then(|bits| u8::try_from(bits).ok())
            .map(TransmissionStatus),
    }
}

pub(super) fn distance_log(d: &Decoded<'_>) -> DistanceLog {
    DistanceLog {
        utc: utc_of(d, "date", "time"),
        total: number(d, "log"),
        trip: number(d, "tripLog"),
    }
}

pub(super) fn cross_track_error(d: &Decoded<'_>) -> CrossTrackError {
    CrossTrackError {
        sid: byte(d, "sid"),
        mode: recognised(d, "xteMode", DataMode::from_code, DataMode::Unrecognised),
        navigation_terminated: yes_no(d, "navigationTerminated"),
        xte: number(d, "xte"),
    }
}

pub(super) fn navigation_data(d: &Decoded<'_>) -> NavigationData {
    let (reference, in_error) = match direction_reference(code(d, "courseBearingReference")) {
        Ok(reference) => (reference, false),
        Err(()) => (None, true),
    };
    let bearing = |id: &str| {
        if in_error {
            None
        } else {
            unsigned_angle(number(d, id))
        }
    };
    let destination = match (
        number(d, "destinationLatitude"),
        number(d, "destinationLongitude"),
    ) {
        (Some(lat), Some(lon)) => position_in_range(lat, lon),
        _ => None,
    };
    NavigationData {
        sid: byte(d, "sid"),
        distance_to_waypoint: number(d, "distanceToWaypoint"),
        bearing_reference: reference,
        perpendicular_crossed: yes_no(d, "perpendicularCrossed"),
        arrival_circle_entered: yes_no(d, "arrivalCircleEntered"),
        calculation: lookup(d, "calculationType", BearingMode::from_code),
        eta: utc_of(d, "etaDate", "etaTime"),
        bearing_origin_to_destination: bearing("bearingOriginToDestinationWaypoint"),
        bearing_position_to_destination: bearing("bearingPositionToDestinationWaypoint"),
        origin_waypoint: number32(d, "originWaypointNumber"),
        destination_waypoint: number32(d, "destinationWaypointNumber"),
        destination,
        closing_velocity: number(d, "waypointClosingVelocity"),
    }
}

pub(super) fn direction_data(d: &Decoded<'_>) -> DirectionData {
    let (reference, in_error) = match direction_reference(code(d, "cogReference")) {
        Ok(reference) => (reference, false),
        Err(()) => (None, true),
    };
    DirectionData {
        mode: lookup(d, "dataMode", DataMode::from_code),
        cog_reference: reference,
        sid: byte(d, "sid"),
        cog: if in_error {
            None
        } else {
            unsigned_angle(number(d, "cog"))
        },
        sog: number(d, "sog"),
        heading: unsigned_angle(number(d, "heading")),
        speed_through_water: number(d, "speedThroughWater"),
        set: unsigned_angle(number(d, "set")),
        drift: number(d, "drift"),
    }
}

#[cfg(test)]
mod tests;
