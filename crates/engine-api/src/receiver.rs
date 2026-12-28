//! What a GNSS receiver says about itself (SPEC-0181).

use std::sync::Arc;

use crate::{Angle, Monotonic, SourceId};

/// The constellation a satellite belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SatelliteSystem {
    /// GPS.
    Gps,
    /// A geostationary augmentation satellite.
    Sbas,
    /// GLONASS.
    Glonass,
    /// Galileo.
    Galileo,
    /// BeiDou.
    BeiDou,
    /// QZSS.
    Qzss,
    /// NavIC.
    Navic,
}

/// One satellite a receiver sees. Whatever it does not say is absent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Satellite {
    /// Its constellation.
    pub system: Option<SatelliteSystem>,
    /// Its number, as sent.
    pub number: u16,
    /// Above the horizon.
    pub elevation: Option<Angle>,
    /// From true north.
    pub azimuth: Option<Angle>,
    /// Signal strength in decibels.
    pub snr_db: Option<f64>,
    /// Whether the fix uses it.
    pub used: Option<bool>,
}

/// What one message says of the satellites.
#[derive(Debug, Clone, PartialEq)]
pub enum SkyReport {
    /// One whole set of satellites in view. It replaces the last set of the same name.
    InView {
        /// What tells this set from the others of the device: talker and signal.
        set: String,
        /// The satellites.
        satellites: Vec<Satellite>,
    },
    /// The satellites of one constellation that the fix uses.
    Used {
        /// The constellation, when the message says it.
        system: Option<SatelliteSystem>,
        /// Their numbers.
        numbers: Vec<u16>,
    },
}

/// A text of a receiver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiverMessage {
    /// Its words.
    pub text: Arc<str>,
    /// When it was last heard.
    pub heard: Monotonic,
}

/// One receiver.
#[derive(Debug, Clone, PartialEq)]
pub struct Receiver {
    /// The device, as the names of its sources start.
    pub device: SourceId,
    /// The satellites in view, by constellation and number; empty when none were heard lately.
    pub satellites: Vec<Satellite>,
    /// When satellites were last heard.
    pub satellites_heard: Option<Monotonic>,
    /// Its latest different messages, the oldest first.
    pub messages: Vec<ReceiverMessage>,
}
