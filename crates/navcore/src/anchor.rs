//! The anchor watch (SPEC-0106): from the watch, the position and the time to what is to be raised
//! or ended. Pure.

use std::borrow::Cow;
use std::time::Duration;

use engine_api::{
    AlertId, AnchorSector, Condition, Details, Identity, Monotonic, Origin, Priority, Subject,
};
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

/// The narrowest and widest sector, in degrees.
const SECTOR_WIDTH: std::ops::RangeInclusive<f64> = 10.0..=350.0;

/// How far the position wanders, in metres, which a suggested radius allows for.
const WANDER: f64 = 5.0;

/// Whether a watch can be held to this sector.
pub fn sector_in_range(sector: AnchorSector) -> bool {
    let width = (sector.to - sector.from).rem_euclid(std::f64::consts::TAU);
    SECTOR_WIDTH.contains(&width.to_degrees())
}

/// The radius for `rode` metres out in `depth` metres of water, of a boat whose antenna is
/// `from_bow` metres behind the bow: the reach of a straight rode, which a hanging chain stays
/// within. `None` where the rode does not reach along the ground.
pub fn suggested_radius(rode: f64, depth: f64, from_bow: Option<f64>) -> Option<f64> {
    let depth = depth.max(0.0);
    let reach = (rode > depth).then(|| (rode * rode - depth * depth).sqrt())?;
    let radius = reach + from_bow.unwrap_or(0.0) + WANDER;
    radius
        .is_finite()
        .then(|| radius.clamp(MIN_RADIUS, MAX_RADIUS))
}

/// Where the anchor is and how far from it the boat may be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Watch {
    /// The anchor.
    pub anchor: Position,
    /// In metres.
    pub radius: f64,
    /// The part of the circle it may be in; `None` for all of it.
    pub sector: Option<AnchorSector>,
}

impl Watch {
    /// How far from the anchor the boat counts as being, for the alarm: its distance within the
    /// area, and beyond the radius by as much as it is outside the circle or the sector.
    fn counted(&self, position: Position) -> (f64, f64) {
        let line = geodesy::geodesic::inverse(self.anchor, position);
        let distance = line.distance.metres();
        let mut beyond = (distance - self.radius).max(0.0);
        if let Some(sector) = self.sector
            && distance > MIN_RADIUS
        {
            let tau = std::f64::consts::TAU;
            let bearing = line.initial_azimuth.radians();
            let along = (bearing - sector.from).rem_euclid(tau);
            let width = (sector.to - sector.from).rem_euclid(tau);
            if along > width {
                // The angle to the nearer side, and how far across from that side that is.
                let off = (along - width).min(tau - along);
                let across = distance * off.min(std::f64::consts::FRAC_PI_2).sin();
                beyond = beyond.max(across);
            }
        }
        let counted = if beyond > 0.0 {
            self.radius + beyond
        } else {
            distance
        };
        (distance, counted)
    }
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
    /// The distance at the last position, kept through a gap.
    last: Option<f64>,
    /// Why the watch could not tell at the last step: no position, an unreadable document.
    causes: (bool, bool),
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
        // The first watch after a restart is the one that a restored alarm is of.
        let taken_up = self.watch.is_none() && alerts.restored(&identity(DRAG));
        let moved = watch.map(|w| w.anchor) != self.watch.map(|w| w.anchor) && !taken_up;
        self.watch = watch;
        self.outside_since = None;
        self.inside_since = None;
        self.distance = None;
        if moved {
            self.last = None;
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
        self.blind(position.is_some(), alerts, now);
        let Some(watch) = self.watch else {
            // Restored with no watch to judge it: it is over, unless the document cannot be read.
            if !self.unreadable && alerts.restored(&identity(DRAG)) {
                alerts.end(&identity(DRAG), now);
            }
            return;
        };
        let Some(position) = position else {
            // A gap does not start the 10 s outside again: reports that come and go would never
            // add up to them. A long one is too long to count as time within.
            if self
                .no_position_since
                .is_some_and(|since| now.since(since) >= BLIND_DELAY)
            {
                self.inside_since = None;
            }
            self.distance = None;
            if live(alerts, DRAG).is_some() {
                alerts.unknown(&identity(DRAG), now);
            }
            return;
        };
        let (distance, counted) = watch.counted(position);
        // Where the boat was when anyone who has acknowledged since the last position did so.
        let before = self.last.replace(counted).unwrap_or(counted);
        self.distance = Some(distance);
        self.drag(watch, position, (before, distance, counted), alerts, now);
    }

    /// Raises or ends the alarm for a watch that cannot tell.
    fn blind(&mut self, position: bool, alerts: &mut Alerts, now: Monotonic) {
        let lost = if self.watch.is_none() || position {
            self.no_position_since = None;
            false
        } else {
            let since = *self.no_position_since.get_or_insert(now);
            now.since(since) >= BLIND_DELAY
        };
        let before = std::mem::replace(&mut self.causes, (lost, self.unreadable));
        // What was acknowledged was another reason.
        let another = (lost && !before.0) || (self.unreadable && !before.1);
        let alarm = live(alerts, BLIND);
        let restored = alerts.restored(&identity(BLIND));
        if !lost && !self.unreadable {
            // Restored, the watch can tell only once it has had a position.
            let judged = !restored || position || self.watch.is_none();
            if alarm.is_some() && judged {
                alerts.end(&identity(BLIND), now);
            }
            return;
        }
        match alarm {
            // Said again, it is the same alarm.
            Some(_) if restored => self.raise(BLIND, Details::default(), alerts, now),
            Some((_, _, acknowledged)) if !(acknowledged && another) => {}
            found => {
                if found.is_some() {
                    alerts.end(&identity(BLIND), now);
                }
                self.raise(BLIND, Details::default(), alerts, now);
            }
        }
    }

    fn drag(
        &mut self,
        watch: Watch,
        position: Position,
        (before, distance, counted): (f64, f64, f64),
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
        let outside = counted > watch.radius;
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
        // Restored and back inside, it is not said again: it ends once it has been in long enough.
        let restored = alerts.restored(&identity(DRAG));
        if restored && !outside {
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
        if outside && counted >= then + FARTHER {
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
