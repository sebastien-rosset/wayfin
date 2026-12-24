//! Collision, lost target and guard zone alerts (SPEC-0108): from the own vessel, the targets and
//! the time to what is to be raised or ended. Pure.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use engine_api::{
    Condition, Details, Identity, Kind, Monotonic, Motion, Origin, Priority, Subject, Target,
};
use geodesy::cpa::{self, Velocity};
use geodesy::{Angle, Position};

use crate::alerts::{Alerts, Raise};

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

/// What is remembered of one target.
#[derive(Debug, Default, Clone)]
struct Followed {
    /// Since when its approach has been no danger.
    cpa_clear: Option<Monotonic>,
    /// Since when it has been outside the ring.
    guard_clear: Option<Monotonic>,
    /// When it was last heard, and where if its silence would then be told.
    heard: Option<Monotonic>,
    missed: Option<Position>,
    /// The alerts that may be live, by their place in [`KINDS`].
    raised: [bool; 3],
}

const KINDS: [&str; 3] = [CPA, LOST, GUARD];
const AT_CPA: usize = 0;
const AT_LOST: usize = 1;
const AT_GUARD: usize = 2;

/// What is remembered between assessments.
#[derive(Debug, Default)]
pub struct Assessor {
    limits: Limits,
    followed: BTreeMap<u32, Followed>,
    blind_since: Option<Monotonic>,
    /// Whether the caution that it is not watching may be live.
    blind: bool,
    last: Option<Monotonic>,
}

fn identity(kind: &'static str, subject: Subject) -> Identity {
    Identity {
        kind: kind.into(),
        subject,
        origin: ORIGIN,
    }
}

fn of_target(at: usize, mmsi: u32) -> Identity {
    let kind = KINDS.get(at).copied().unwrap_or(CPA);
    identity(kind, Subject::Target(mmsi))
}

/// The velocity of something that may be still: under [`STILL`] needs no course.
fn velocity(speed: Option<f64>, course: Option<Angle>) -> Option<Velocity> {
    let speed = speed.filter(|speed| speed.is_finite())?;
    if speed < STILL {
        return Some(Velocity::default());
    }
    Some(Velocity::new(speed, course?))
}

/// The motion of a target while it is fresh.
fn fresh(target: &Target, now: Monotonic) -> Option<&Motion> {
    let motion = target.motion.as_ref()?;
    motion
        .is_fresh(now, target.max_future)
        .then_some(&motion.value)
}

/// Vessels, and what does not say what it is: they can collide and be missed.
fn is_vessel(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::ClassA | Kind::ClassB | Kind::Aircraft | Kind::Unknown
    )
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
        if self.last.is_some_and(|last| now.since(last) < EVERY) {
            return;
        }
        self.last = Some(now);
        let way = own.and_then(|own| velocity(own.speed, own.course));
        let mut unheard: BTreeSet<u32> = self.followed.keys().copied().collect();
        let mut any = false;
        for target in targets {
            // Distress beacons have alerts of their own (SPEC-0114).
            if target.own || matches!(target.kind, Kind::Distress(_)) {
                continue;
            }
            any = true;
            unheard.remove(&target.mmsi);
            let mut followed = self.followed.remove(&target.mmsi).unwrap_or_default();
            self.assess(target, &mut followed, own, way, alerts, now);
            self.followed.insert(target.mmsi, followed);
        }
        self.forget(unheard, alerts, now);
        self.watching(any && way.is_none(), any, alerts, now);
    }

    fn assess(
        &self,
        target: &Target,
        followed: &mut Followed,
        own: Option<Own>,
        way: Option<Velocity>,
        alerts: &mut Alerts,
        now: Monotonic,
    ) {
        let motion = fresh(target, now);
        let position = motion.and_then(|motion| motion.position);
        self.cpa(target, followed, own.zip(way), motion, alerts, now);
        self.guard(target.mmsi, followed, own, position, alerts, now);
        self.lost(target, followed, own, alerts, now);
    }

    fn cpa(
        &self,
        target: &Target,
        followed: &mut Followed,
        own: Option<(Own, Velocity)>,
        motion: Option<&Motion>,
        alerts: &mut Alerts,
        now: Monotonic,
    ) {
        let other = motion
            .and_then(|m| m.position.zip(velocity(m.speed, m.course)))
            .filter(|_| is_vessel(target.kind));
        let found = own.zip(other).and_then(|((own, way), (position, theirs))| {
            Some((
                cpa::approach(own.position, way, position, theirs)?,
                position,
            ))
        });
        let Some((approach, position)) = found else {
            followed.cpa_clear = None;
            cannot_tell(followed, AT_CPA, target.mmsi, alerts, now);
            return;
        };
        let time = approach.time.filter(|_| approach.relative_speed >= STILL);
        let danger = approach.distance < self.limits.cpa
            && time.is_some_and(|time| (0.0..=self.limits.tcpa).contains(&time));
        if danger {
            followed.cpa_clear = None;
            let mut values = vec![
                ("distance".into(), approach.range.round()),
                ("cpa".into(), approach.distance.round()),
            ];
            values.extend(time.map(|time| ("tcpa".into(), time.round())));
            let details = Details {
                values,
                position: Some(position),
                ..Details::default()
            };
            raise(followed, AT_CPA, target.mmsi, details, alerts, now);
        } else {
            let since = *followed.cpa_clear.get_or_insert(now);
            if now.since(since) >= CLEAR_AFTER {
                end(followed, AT_CPA, target.mmsi, alerts, now);
            }
        }
    }

    fn guard(
        &self,
        mmsi: u32,
        followed: &mut Followed,
        own: Option<Own>,
        position: Option<Position>,
        alerts: &mut Alerts,
        now: Monotonic,
    ) {
        let Some(radius) = self.limits.guard_radius else {
            followed.guard_clear = None;
            end(followed, AT_GUARD, mmsi, alerts, now);
            return;
        };
        let range = own.zip(position).and_then(|(own, position)| {
            let still = Velocity::default();
            Some(cpa::approach(own.position, still, position, still)?.range)
        });
        let Some(range) = range else {
            followed.guard_clear = None;
            cannot_tell(followed, AT_GUARD, mmsi, alerts, now);
            return;
        };
        if range <= radius {
            followed.guard_clear = None;
            let details = Details {
                values: vec![("distance".into(), range.round())],
                position,
                ..Details::default()
            };
            raise(followed, AT_GUARD, mmsi, details, alerts, now);
        } else {
            let since = *followed.guard_clear.get_or_insert(now);
            if now.since(since) >= CLEAR_AFTER {
                end(followed, AT_GUARD, mmsi, alerts, now);
            }
        }
    }

    fn lost(
        &self,
        target: &Target,
        followed: &mut Followed,
        own: Option<Own>,
        alerts: &mut Alerts,
        now: Monotonic,
    ) {
        let again = followed.heard != Some(target.last_heard);
        if again {
            if followed.heard.is_some() {
                end(followed, AT_LOST, target.mmsi, alerts, now);
            }
            followed.heard = Some(target.last_heard);
            followed.missed = None;
        }
        if now.since(target.last_heard) < LOST_AFTER {
            // Judged while it is heard: where it was and how fast, from where we were.
            let motion = fresh(target, now);
            let judged = own.zip(motion).and_then(|(own, motion)| {
                let position = motion.position?;
                let under_way = motion.speed? >= UNDER_WAY && is_vessel(target.kind);
                let still = Velocity::default();
                let range = cpa::approach(own.position, still, position, still)?.range;
                Some((under_way && range <= self.limits.lost_range).then_some(position))
            });
            if let Some(judged) = judged {
                followed.missed = judged;
            }
        } else if let Some(position) = followed.missed.take() {
            let details = Details {
                position: Some(position),
                ..Details::default()
            };
            raise(followed, AT_LOST, target.mmsi, details, alerts, now);
        }
    }

    /// The targets that the store no longer has: their dangers cannot be told, and what a person has
    /// acknowledged of them goes.
    fn forget(&mut self, gone: BTreeSet<u32>, alerts: &mut Alerts, now: Monotonic) {
        if gone.is_empty() {
            return;
        }
        let listed = alerts.cell().load();
        for mmsi in gone {
            let Some(followed) = self.followed.get_mut(&mmsi) else {
                continue;
            };
            for at in 0..KINDS.len() {
                if !followed.raised.get(at).copied().unwrap_or(false) {
                    continue;
                }
                let wanted = of_target(at, mmsi);
                let live = listed
                    .iter()
                    .find(|a| a.identity == wanted && a.condition != Condition::Ended);
                match live {
                    Some(alert) if alert.acknowledged.is_none() => {
                        if at != AT_LOST {
                            alerts.unknown(&wanted, now);
                        }
                    }
                    _ => end(followed, at, mmsi, alerts, now),
                }
            }
            if followed.raised == [false; 3] {
                self.followed.remove(&mmsi);
            }
        }
    }

    /// Says when collision is not being assessed.
    fn watching(&mut self, blind: bool, any: bool, alerts: &mut Alerts, now: Monotonic) {
        let wanted = identity(NOT_WATCHING, Subject::OwnVessel);
        if !blind {
            self.blind_since = None;
            // What is over when there is nothing to watch, or it can be watched.
            if self.blind {
                alerts.end(&wanted, now);
                self.blind = false;
            }
            return;
        }
        let since = *self.blind_since.get_or_insert(now);
        if any && now.since(since) >= BLIND_AFTER {
            let raise = Raise {
                identity: wanted,
                priority: Priority::Caution,
                details: Details::default(),
            };
            self.blind = alerts.raise(raise, now).is_some() || self.blind;
        }
    }
}

fn raise(
    followed: &mut Followed,
    at: usize,
    mmsi: u32,
    details: Details,
    alerts: &mut Alerts,
    now: Monotonic,
) {
    let priority = if at == AT_CPA {
        Priority::Alarm
    } else {
        Priority::Warning
    };
    let raise = Raise {
        identity: of_target(at, mmsi),
        priority,
        details,
    };
    // What there is no room for is counted by the manager.
    let raised = alerts.raise(raise, now).is_some();
    if let Some(flag) = followed.raised.get_mut(at) {
        *flag |= raised;
    }
}

fn end(followed: &mut Followed, at: usize, mmsi: u32, alerts: &mut Alerts, now: Monotonic) {
    if let Some(flag) = followed.raised.get_mut(at)
        && std::mem::take(flag)
    {
        alerts.end(&of_target(at, mmsi), now);
    }
}

fn cannot_tell(followed: &Followed, at: usize, mmsi: u32, alerts: &mut Alerts, now: Monotonic) {
    if followed.raised.get(at).copied().unwrap_or(false) {
        alerts.unknown(&of_target(at, mmsi), now);
    }
}

#[cfg(test)]
mod tests;
