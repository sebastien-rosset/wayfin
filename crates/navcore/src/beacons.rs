//! Man overboard and distress beacons (SPEC-0114): from what is heard, pressed and ended, and the
//! time, to the alerts. Pure.

use std::time::Duration;

use engine_api::{AlertId, BeaconState, DistressBeacon, Monotonic, NotEnded, NotRaised};
use geodesy::Position;

use crate::alerts::Alerts;

/// How long a beacon or an emitter goes unheard before what it raised is unknown, and before one
/// that a person ended may raise again.
pub const SILENT_AFTER: Duration = Duration::from_secs(10 * 60);

/// Most beacons and emitters followed at once; the one heard longest ago makes room.
pub const MAX_FOLLOWED: usize = 512;

/// What an emitter on the bus says (PGN 127233).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Says {
    /// Someone is overboard: activated, the button, or nothing about its state.
    Overboard,
    /// It is being tested.
    Test,
    /// It is not active.
    Over,
}

/// One man overboard notification.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobReport {
    /// The emitter, as it numbers itself.
    pub emitter: Option<u32>,
    /// Its state.
    pub says: Says,
    /// Where it is.
    pub position: Option<Position>,
}

/// What one AIS distress beacon was last heard to say.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sighting {
    /// Its MMSI.
    pub mmsi: u32,
    /// The range of its MMSI.
    pub beacon: DistressBeacon,
    /// Its state, if it has said one.
    pub state: Option<BeaconState>,
    /// Where it last was.
    pub position: Option<Position>,
    /// When it was last heard.
    pub heard: Monotonic,
}

/// What is remembered of the beacons and emitters.
#[derive(Debug, Default)]
pub struct Beacons {}

impl Beacons {
    /// Takes what an AIS beacon was last heard to say; the same hearing again changes nothing.
    pub fn sighted(&mut self, _sighting: Sighting, _alerts: &mut Alerts, _now: Monotonic) {}

    /// Takes a notification from the bus.
    pub fn notified(&mut self, _report: MobReport, _alerts: &mut Alerts, _at: Monotonic) {}

    /// The crew's button.
    ///
    /// # Errors
    ///
    /// Why nothing was raised.
    pub fn press(
        &mut self,
        _position: Option<Position>,
        _alerts: &mut Alerts,
        _at: Monotonic,
    ) -> Result<(), NotRaised> {
        Err(NotRaised::NoRoom)
    }

    /// Ends an alert that only a person can close.
    ///
    /// # Errors
    ///
    /// Why nothing was ended.
    pub fn end(
        &mut self,
        _id: AlertId,
        _alerts: &mut Alerts,
        _at: Monotonic,
    ) -> Result<(), NotEnded> {
        Err(NotEnded::NoSuchAlert)
    }

    /// Does what is due at `now`.
    pub fn tick(&mut self, _alerts: &mut Alerts, _now: Monotonic) {}
}

#[cfg(test)]
mod tests;
