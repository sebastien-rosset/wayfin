//! Collision, lost target and guard zone alerts (SPEC-0108): from the own vessel, the targets and
//! the time to what is to be raised or ended. Pure.

use std::borrow::Cow;
use std::time::Duration;

use engine_api::{Monotonic, Origin, Target};
use geodesy::{Angle, Position};

use crate::alerts::Alerts;

/// The kind of the alarm for a vessel that will pass too close.
pub const CPA: &str = "ais.cpa";
/// The kind of the warning for a vessel near that is no longer heard.
pub const LOST: &str = "ais.target-lost";
/// The kind of the warning for a target within the ring.
pub const GUARD: &str = "ais.guard-zone";
/// The kind of the caution that collision is not being assessed.
pub const NOT_WATCHING: &str = "ais.not-watching";

/// The producer of them all.
pub const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("collision"));

/// A speed under this counts as still, in m/s.
pub const STILL: f64 = 0.25;
/// The least speed of a target whose silence is told, in m/s.
pub const UNDER_WAY: f64 = 1.0;
/// How long a target is silent before it is lost.
pub const LOST_AFTER: Duration = Duration::from_secs(6 * 60);
/// How long a danger is gone before its alert ends.
pub const CLEAR_AFTER: Duration = Duration::from_secs(30);
/// How long there is no own vessel to assess from before that is said.
pub const BLIND_AFTER: Duration = Duration::from_secs(30);
/// How often the targets are assessed.
pub const EVERY: Duration = Duration::from_secs(1);

/// The limits in force, in SI units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// The least distance that is no danger.
    pub cpa: f64,
    /// The longest time ahead at which an approach matters.
    pub tcpa: f64,
    /// Within this a target's silence is told.
    pub lost_range: f64,
    /// The radius of the ring; `None` is off.
    pub guard_radius: Option<f64>,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            cpa: 926.0,
            tcpa: 900.0,
            lost_range: 3704.0,
            guard_radius: None,
        }
    }
}

/// The own vessel: a position that can be relied on, and what is known of its way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Own {
    /// Where it is.
    pub position: Position,
    /// Over ground, in m/s.
    pub speed: Option<f64>,
    /// Over ground.
    pub course: Option<Angle>,
}

/// What is remembered between assessments.
#[derive(Debug, Default)]
pub struct Assessor {
    limits: Limits,
}

impl Assessor {
    /// Takes the limits in force.
    pub fn set_limits(&mut self, limits: Limits) {
        self.limits = limits;
    }

    /// Raises and ends what is due, at most once in [`EVERY`].
    pub fn step<'a>(
        &mut self,
        own: Option<Own>,
        targets: impl Iterator<Item = &'a Target>,
        alerts: &mut Alerts,
        now: Monotonic,
    ) {
    }
}

#[cfg(test)]
mod tests;
