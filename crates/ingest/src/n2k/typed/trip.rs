//! Typed values of trip parameters (SPEC-0056).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use super::Decoded;

/// PGN 127496: what is left in the tanks for this trip.
#[derive(Debug, Clone, PartialEq)]
pub struct VesselTripParameters {
    /// Seconds.
    pub time_to_empty: Option<f64>,
    /// Metres.
    pub distance_to_empty: Option<f64>,
    /// The estimate, cubic metres.
    pub fuel_remaining: Option<f64>,
    /// The time run on this trip, seconds.
    pub run_time: Option<f64>,
}

/// PGN 127497: one engine's fuel use on this trip.
#[derive(Debug, Clone, PartialEq)]
pub struct EngineTripParameters {
    /// The engine instance, as sent.
    pub instance: Option<u8>,
    /// Cubic metres.
    pub fuel_used: Option<f64>,
    /// Cubic metres per second, signed as sent.
    pub average_fuel_rate: Option<f64>,
    /// Cubic metres per second, signed as sent.
    pub economy_fuel_rate: Option<f64>,
    /// Cubic metres per second, signed as sent.
    pub instantaneous_fuel_economy: Option<f64>,
}

pub(super) fn vessel_trip_parameters(_d: &Decoded<'_>) -> VesselTripParameters {
    VesselTripParameters {
        time_to_empty: None,
        distance_to_empty: None,
        fuel_remaining: None,
        run_time: None,
    }
}

pub(super) fn engine_trip_parameters(_d: &Decoded<'_>) -> EngineTripParameters {
    EngineTripParameters {
        instance: None,
        fuel_used: None,
        average_fuel_rate: None,
        economy_fuel_rate: None,
        instantaneous_fuel_economy: None,
    }
}

#[cfg(test)]
mod tests;
