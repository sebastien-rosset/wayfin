//! The warning for a transponder that sends another MMSI than the one that was set (SPEC-0113). Pure.

use std::borrow::Cow;

use engine_api::{Monotonic, Origin, SourceId};

use crate::alerts::Alerts;

/// The kind of the alert.
pub const KIND: &str = "ais.own-mmsi-mismatch";
/// Its producer.
pub const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("ais"));
/// Most transponders that are remembered.
pub const MAX_HEARD: usize = 64;

/// What the transponders said.
#[derive(Debug, Default)]
pub struct Check {}

impl Check {
    /// Takes the number as the skipper set it.
    pub fn set(&mut self, mmsi: Option<u32>) {}

    /// Takes an own transmission.
    pub fn said(&mut self, source: &SourceId, mmsi: u32, at: Monotonic) {}

    /// Forgets the sources whose names start like these.
    pub fn withdraw(&mut self, prefixes: &[String]) {}

    /// Raises or ends what is due.
    pub fn step(&mut self, alerts: &mut Alerts, now: Monotonic) {}
}

#[cfg(test)]
mod tests;
