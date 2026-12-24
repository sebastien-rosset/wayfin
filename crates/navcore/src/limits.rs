//! Limits the crew sets on live values (SPEC-0110): from the limits, the fresh values and the time
//! to what is to be raised or ended. Pure.

use std::borrow::Cow;
use std::time::Duration;

use engine_api::{Monotonic, Origin, Priority};

use crate::alerts::Alerts;

/// The kind of the alert for a value past its limit.
pub const LIMIT: &str = "limit";
/// The kind of the alert for a limit that cannot be watched.
pub const BLIND: &str = "limit.blind";
/// The producer of both.
pub const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("limits"));
/// How long a value is missing before that is told, and the longest gap that the delay goes through.
pub const BLIND_AFTER: Duration = Duration::from_secs(30);
/// How often the values of a live alert are told anew.
pub const VALUES_EVERY: Duration = Duration::from_secs(10);

/// Which side of the number is past it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Bound {
    /// Less than this is past.
    Below(f64),
    /// More than this is past.
    Above(f64),
}

/// One limit, as its document says.
#[derive(Debug, Clone, PartialEq)]
pub struct Limit {
    /// The name of its document.
    pub name: String,
    /// A number of the own vessel.
    pub path: String,
    /// The limit, in the value's SI unit.
    pub bound: Bound,
    /// How urgent.
    pub priority: Priority,
    /// How long past it before the alert.
    pub delay: Duration,
    /// How far back over it ends the alert.
    pub margin: f64,
    /// Whether the absolute value is compared.
    pub magnitude: bool,
}

/// What the store has for the path of a limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sample {
    /// A number that can be relied on now.
    Fresh(f64),
    /// Nothing that can.
    Nothing,
    /// Something that is no number.
    NotANumber,
}

/// Every limit that runs, and what is remembered of each.
#[derive(Debug, Default)]
pub struct Monitor {}

impl Monitor {
    /// Takes the limits there are now.
    pub fn set(&mut self, limits: &[Limit], alerts: &mut Alerts, now: Monotonic) {}

    /// Raises and ends what is due. Returns the names of the limits that are now found to be on a
    /// path that holds no number.
    pub fn step(
        &mut self,
        sample: impl Fn(&str) -> Sample,
        alerts: &mut Alerts,
        now: Monotonic,
    ) -> Vec<String> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests;
