//! Typed values of trip parameters (SPEC-0056).
//!
//! The same rules as the rest of `typed`: anything absent, unknown, reserved or out of range is `None`,
//! never zero.

use super::messages::Message;
use super::{Typed, small};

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

/// The typed value of a trip message. The rules have judged it (SPEC-0140).
pub(super) fn typed(message: &Message) -> Option<Typed> {
    Some(match message {
        Message::TripParametersVessel(m) => Typed::VesselTripParameters(VesselTripParameters {
            time_to_empty: m.time_to_empty,
            distance_to_empty: m.distance_to_empty,
            fuel_remaining: m.estimated_fuel_remaining,
            run_time: m.trip_run_time,
        }),
        Message::TripParametersEngine(m) => Typed::EngineTripParameters(EngineTripParameters {
            instance: small(m.instance.map(|i| i.code)),
            fuel_used: m.trip_fuel_used,
            average_fuel_rate: m.fuel_rate_average,
            economy_fuel_rate: m.fuel_rate_economy,
            instantaneous_fuel_economy: m.instantaneous_fuel_economy,
        }),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
