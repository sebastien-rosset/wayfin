//! The anchor watch (SPEC-0106): from the watch, the position and the time to what is to be raised
//! or ended. Pure.

use std::borrow::Cow;
use std::time::Duration;

use engine_api::{AlertId, Condition, Details, Identity, Monotonic, Origin, Priority, Subject};
use geodesy::{Angle, Distance, Position};

use crate::alerts::{Alerts, Raise};

/// The least radius of a watch, in metres: less than this is within the wander of a GNSS.
pub const MIN_RADIUS: f64 = 10.0;

/// The greatest radius, in metres: more than the swing on the longest chain that yachts carry. It is
/// the floor of ADR-0017 for this setting, where smaller is safer.
pub const MAX_RADIUS: f64 = 500.0;

/// How long the boat is outside before the alarm, and inside before its end.
pub const DRAG_DELAY: Duration = Duration::from_secs(10);

/// How long the watch goes without a position before that is an alarm.
pub const BLIND_DELAY: Duration = Duration::from_secs(30);

/// How much farther than when it was acknowledged a boat gets before the alarm is raised again, in
/// metres.
pub const FARTHER: f64 = 20.0;

/// The kind of the alarm for a boat outside its circle.
pub const DRAG: &str = "anchor.drag";

/// The kind of the alarm for a watch that cannot tell.
pub const BLIND: &str = "anchor.blind";

/// The producer of both.
pub const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("anchor"));

/// Where the anchor is and how far from it the boat may be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Watch {
    /// The anchor.
    pub anchor: Position,
    /// In metres.
    pub radius: f64,
}

/// Whether a watch can have this radius.
pub fn radius_in_range(metres: f64) -> bool {
    (MIN_RADIUS..=MAX_RADIUS).contains(&metres)
}

/// Where an anchor that went down at the bow is, from the position of the antenna `from_bow` metres
/// behind the bow of a boat on this true heading.
pub fn ahead(antenna: Position, heading: Angle, from_bow: f64) -> Option<Position> {
    geodesy::geodesic::direct(antenna, heading, Distance::from_metres(from_bow))
        .ok()
        .map(|direct| direct.end)
}

/// What the watch remembers between ticks.
#[derive(Debug, Default)]
pub struct Watcher {
    watch: Option<Watch>,
    /// The document of the watch cannot be read.
    unreadable: bool,
    outside_since: Option<Monotonic>,
    inside_since: Option<Monotonic>,
    no_position_since: Option<Monotonic>,
    /// The drag alarm that was seen acknowledged, and how far the boat was then.
    acknowledged: Option<(AlertId, f64)>,
    distance: Option<f64>,
}

fn identity(kind: &'static str) -> Identity {
    Identity {
        kind: kind.into(),
        subject: Subject::OwnVessel,
        origin: ORIGIN,
    }
}

/// The alert of this kind while its condition is not over.
fn live(alerts: &Alerts, kind: &str) -> Option<(AlertId, Condition, bool)> {
    alerts
        .cell()
        .load()
        .iter()
        .find(|alert| {
            alert.identity.origin == ORIGIN
                && alert.identity.kind == kind
                && alert.condition != Condition::Ended
        })
        .map(|alert| (alert.id, alert.condition, alert.acknowledged.is_some()))
}

impl Watcher {
    /// The watch that is on.
    pub fn watch(&self) -> Option<Watch> {
        self.watch
    }

    /// How far the boat was from the anchor at the last step; `None` with no watch or no position.
    pub fn distance(&self) -> Option<f64> {
        self.distance
    }

    /// Starts, changes or stops the watch. A new anchor is a new watch; a new radius alone starts
    /// the delays again.
    pub fn set(&mut self, watch: Option<Watch>, alerts: &mut Alerts, at: Monotonic) {
        if watch == self.watch {
            return;
        }
        let moved = watch.map(|w| w.anchor) != self.watch.map(|w| w.anchor);
        self.watch = watch;
        self.outside_since = None;
        self.inside_since = None;
        self.distance = None;
        if moved {
            self.acknowledged = None;
            self.no_position_since = None;
            alerts.end(&identity(DRAG), at);
        }
        if watch.is_none() && !self.unreadable {
            alerts.end(&identity(BLIND), at);
        }
    }

    /// Says whether the document of the watch can be read.
    pub fn unreadable(&mut self, unreadable: bool) {
        self.unreadable = unreadable;
    }

    /// Does what is due now. `position` is one that is fresh, valid and not doubted, or `None`.
    pub fn step(&mut self, position: Option<Position>, alerts: &mut Alerts, now: Monotonic) {
        let blind = self.blind(position.is_some(), now);
        if blind {
            if live(alerts, BLIND).is_none() {
                self.raise(BLIND, Details::default(), alerts, now);
            }
        } else if live(alerts, BLIND).is_some() {
            alerts.end(&identity(BLIND), now);
        }
        let Some(watch) = self.watch else {
            return;
        };
        let Some(position) = position else {
            self.outside_since = None;
            self.inside_since = None;
            self.distance = None;
            if live(alerts, DRAG).is_some() {
                alerts.unknown(&identity(DRAG), now);
            }
            return;
        };
        let distance = geodesy::geodesic::inverse(watch.anchor, position)
            .distance
            .metres();
        // Where the boat was when anyone who has acknowledged since the last step did so.
        let before = self.distance.replace(distance).unwrap_or(distance);
        self.drag(watch, position, (before, distance), alerts, now);
    }

    fn blind(&mut self, position: bool, now: Monotonic) -> bool {
        if self.watch.is_none() || position {
            self.no_position_since = None;
            return self.unreadable;
        }
        let since = *self.no_position_since.get_or_insert(now);
        self.unreadable || now.since(since) >= BLIND_DELAY
    }

    fn drag(
        &mut self,
        watch: Watch,
        position: Position,
        (before, distance): (f64, f64),
        alerts: &mut Alerts,
        now: Monotonic,
    ) {
        let details = || Details {
            values: vec![
                ("distance".into(), distance),
                ("radius".into(), watch.radius),
            ],
            position: Some(position),
            ..Details::default()
        };
        let outside = distance > watch.radius;
        let since = if outside {
            self.inside_since = None;
            *self.outside_since.get_or_insert(now)
        } else {
            self.outside_since = None;
            *self.inside_since.get_or_insert(now)
        };
        let due = now.since(since) >= DRAG_DELAY;
        let Some((id, condition, acknowledged)) = live(alerts, DRAG) else {
            if outside && due {
                self.raise(DRAG, details(), alerts, now);
            }
            return;
        };
        if !outside && due {
            alerts.end(&identity(DRAG), now);
            return;
        }
        if condition == Condition::Unknown {
            // It can tell again; only ten seconds inside end it.
            self.raise(DRAG, details(), alerts, now);
        }
        if !acknowledged {
            return;
        }
        let then = match self.acknowledged {
            Some((seen, then)) if seen == id => then,
            _ => {
                self.acknowledged = Some((id, before));
                before
            }
        };
        if outside && distance >= then + FARTHER {
            // Acknowledged and over, it goes; raised again, it is a new one.
            alerts.end(&identity(DRAG), now);
            self.raise(DRAG, details(), alerts, now);
        }
    }

    fn raise(&self, kind: &'static str, details: Details, alerts: &mut Alerts, now: Monotonic) {
        let raise = Raise {
            identity: identity(kind),
            priority: Priority::Alarm,
            details,
        };
        // What there is no room for is counted by the manager.
        let _ = alerts.raise(raise, now);
    }
}

#[cfg(test)]
mod tests;
