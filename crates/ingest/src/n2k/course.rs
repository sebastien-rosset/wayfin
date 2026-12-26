//! The payloads that tell an autopilot the leg being followed (SPEC-0150).

use geodesy::{Angle, Position};

use crate::n2k::pgn::EncodeError;

/// Cross track error.
pub const CROSS_TRACK_ERROR: u32 = 129_283;
/// Navigation data.
pub const NAVIGATION_DATA: u32 = 129_284;

/// How the leg is calculated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Calculation {
    GreatCircle,
    Rhumbline,
}

/// What navigation data says. Angles are true.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Navigation {
    /// From the boat to the destination, metres.
    pub distance: f64,
    pub calculation: Calculation,
    /// Both the perpendicular and the arrival circle.
    pub arrived: bool,
    /// The direction of the leg.
    pub leg_bearing: Angle,
    /// From the boat to the destination.
    pub bearing: Angle,
    pub destination: Position,
    /// Toward the destination, metres a second.
    pub closing_speed: Option<f64>,
}

/// Cross track error. `to_port` is the error in metres, positive when the way back is to port.
pub fn cross_track_error(sid: u8, to_port: f64) -> Result<Vec<u8>, EncodeError> {
    let _ = (sid, to_port);
    Err(EncodeError::TooLong)
}

/// Navigation data.
pub fn navigation_data(sid: u8, leg: &Navigation) -> Result<Vec<u8>, EncodeError> {
    let _ = (sid, leg);
    Err(EncodeError::TooLong)
}

#[cfg(test)]
mod tests;
