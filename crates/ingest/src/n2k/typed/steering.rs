//! Typed values for steering, navigation data, transmission and log PGNs (SPEC-0038).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero. Nothing here is a command: these are values read from the bus.

use geodesy::{Angle, Position};

use crate::nmea0183::parse::{CrossTrack, Steer};

use super::gnss::{UtcStamp, recognised, utc_from};
use super::messages::{Message, Named};
use super::{
    Decoded, DirectionReference, code, direction_reference, position_in_range, signed_angle,
    unsigned_angle,
};
use super::{Typed, small};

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
    code(d, id).and_then(yes_no_code)
}

/// "No" and "yes" of the database's two values.
pub(super) fn yes_no_code(code: u64) -> Option<bool> {
    match Some(code) {
        Some(0) => Some(false),
        Some(1) => Some(true),
        _ => None,
    }
}

fn lookup<T>(sent: Option<Named>, from: fn(u64) -> Option<T>) -> Option<T> {
    sent.and_then(|s| from(s.code))
}

/// The typed value of a steering or direction message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message, xte_sentinel: bool) -> Option<Typed> {
    Some(match message {
        Message::SmallCraftStatus(m) => Typed::SmallCraftStatus(SmallCraftStatus {
            port_trim_tab: m.port_trim_tab,
            starboard_trim_tab: m.starboard_trim_tab,
        }),
        Message::Rudder(m) => Typed::Rudder(Rudder {
            instance: small(m.instance),
            direction_order: lookup(m.direction_order, RudderDirection::from_code),
            angle_order: signed_angle(m.angle_order),
            position: signed_angle(m.position),
        }),
        Message::TransmissionParametersDynamic(m) => Typed::Transmission(Transmission {
            instance: small(m.instance.map(|i| i.code)),
            gear: lookup(m.transmission_gear, Gear::from_code),
            oil_pressure: m.oil_pressure,
            oil_temperature: m.oil_temperature,
            status: small(m.discrete_status1).map(TransmissionStatus),
        }),
        Message::DistanceLog(m) => Typed::DistanceLog(DistanceLog {
            utc: utc_from(m.date, m.time),
            total: m.log,
            trip: m.trip_log,
        }),
        Message::CrossTrackError(m) => Typed::CrossTrackError(CrossTrackError {
            sid: small(m.sid),
            mode: recognised(
                m.xte_mode,
                xte_sentinel,
                DataMode::from_code,
                DataMode::Unrecognised,
            ),
            navigation_terminated: m.navigation_terminated,
            xte: m.xte,
        }),
        Message::NavigationData(m) => {
            let (reference, in_error) =
                match direction_reference(m.course_bearing_reference.map(|r| r.code)) {
                    Ok(reference) => (reference, false),
                    Err(()) => (None, true),
                };
            Typed::NavigationData(NavigationData {
                sid: small(m.sid),
                distance_to_waypoint: m.distance_to_waypoint,
                bearing_reference: reference,
                perpendicular_crossed: m.perpendicular_crossed,
                arrival_circle_entered: m.arrival_circle_entered,
                calculation: lookup(m.calculation_type, BearingMode::from_code),
                eta: utc_from(m.eta_date, m.eta_time),
                bearing_origin_to_destination: if in_error {
                    None
                } else {
                    unsigned_angle(m.bearing_origin_to_destination_waypoint)
                },
                bearing_position_to_destination: if in_error {
                    None
                } else {
                    unsigned_angle(m.bearing_position_to_destination_waypoint)
                },
                origin_waypoint: small(m.origin_waypoint_number),
                destination_waypoint: small(m.destination_waypoint_number),
                destination: m
                    .destination_latitude
                    .zip(m.destination_longitude)
                    .and_then(|(lat, lon)| position_in_range(lat, lon)),
                closing_velocity: m.waypoint_closing_velocity,
            })
        }
        Message::DirectionData(m) => {
            let (reference, in_error) = match direction_reference(m.cog_reference.map(|r| r.code)) {
                Ok(reference) => (reference, false),
                Err(()) => (None, true),
            };
            Typed::DirectionData(DirectionData {
                mode: lookup(m.data_mode, DataMode::from_code),
                cog_reference: reference,
                sid: small(m.sid),
                cog: if in_error {
                    None
                } else {
                    unsigned_angle(m.cog)
                },
                sog: m.sog,
                heading: unsigned_angle(m.heading),
                speed_through_water: m.speed_through_water,
                set: unsigned_angle(m.set),
                drift: m.drift,
            })
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
