//! Collision, lost target and guard zone alerts (SPEC-0108): from the own vessel, the targets and
//! the time to what is to be raised or ended. Pure.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use engine_api::{
    AidArea, AidAreaPart, AidShape, Alert, Approach, Condition, Details, EXTENT_KEPT_FOR, Identity,
    Kind, Monotonic, Motion, Origin, Priority, Subject, Target,
};
use geodesy::cpa::{self, Velocity};
use geodesy::{Angle, Position, geodesic};

use crate::alerts::{Alerts, Raise};
use crate::store::SnapshotCell;

/// The kind of the alarm for a vessel that will pass too close.
pub const CPA: &str = "ais.cpa";
/// The kind of the warning for a vessel near that is no longer heard.
pub const LOST: &str = "ais.target-lost";
/// The kind of the warning for a target within the ring.
pub const GUARD: &str = "ais.guard-zone";
/// The kind of the warning for the boat being inside an area that an aid marks (SPEC-0348).
pub const AID_AREA: &str = "ais.aid-area";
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
/// How often the values of a live alert are told anew.
pub const VALUES_EVERY: Duration = Duration::from_secs(10);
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

/// Where readers load the approaches, by MMSI.
pub type ApproachCell = SnapshotCell<BTreeMap<u32, Approach>>;

/// What is remembered of one target.
#[derive(Debug, Default, Clone)]
struct Followed {
    /// Since when its approach has been no danger.
    cpa_clear: Option<Monotonic>,
    /// Since when it has been outside the ring.
    guard_clear: Option<Monotonic>,
    /// Since when the boat has been outside the areas that it marks.
    area_clear: Option<Monotonic>,
    /// The kind of part whose area the boat was last found in.
    held: Option<AidAreaPart>,
    /// When it was last heard.
    heard: Option<Monotonic>,
    /// The motion that was last judged, and where it was if its silence would then be told.
    judged: Option<Monotonic>,
    missed: Option<Position>,
    /// When the values of each alert were last told; nothing when they are to be told at once.
    told: [Option<Monotonic>; 4],
    /// The alerts that may be live, by their place in [`KINDS`].
    raised: [bool; 4],
}

const KINDS: [&str; 4] = [CPA, LOST, GUARD, AID_AREA];
const AT_CPA: usize = 0;
const AT_LOST: usize = 1;
const AT_GUARD: usize = 2;
const AT_AREA: usize = 3;

/// What is remembered between assessments.
#[derive(Debug)]
pub struct Assessor {
    limits: Limits,
    followed: BTreeMap<u32, Followed>,
    blind_since: Option<Monotonic>,
    /// Whether the caution that it is not watching may be live.
    blind: bool,
    last: Option<Monotonic>,
    approaches: ApproachCell,
    /// Where the own vessel has been, the oldest first.
    trail: VecDeque<(Monotonic, Position)>,
    /// Since when places have been kept without a long break.
    unbroken: Option<Monotonic>,
    /// When a marked target was first heard elsewhere, with no report of it near us since.
    apart: BTreeMap<u32, Monotonic>,
    /// The targets marked as the own vessel that have been seen to be another ship.
    others: BTreeSet<u32>,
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

/// A target that the transponder marks as the own vessel is another ship when it is heard farther than
/// this, in metres, from everywhere the own vessel has lately been.
pub const ELSEWHERE: f64 = 500.0;

/// How long the own vessel's places are kept for that: as long as the mark is (SPEC-0066).
pub const TRAIL: Duration = Duration::from_secs(20 * 60);

/// How long they must have been kept before any marked target is taken for another ship: a feed may
/// give back where the own vessel was some minutes ago.
pub const TRAIL_ENOUGH: Duration = Duration::from_secs(10 * 60);

/// How long a marked target must go on being heard elsewhere before it is taken for another ship:
/// one stray report is not enough.
pub const ELSEWHERE_FOR: Duration = Duration::from_secs(30);

/// How often a place is kept, and the longest break after which the count of them starts again.
const TRAIL_EVERY: Duration = Duration::from_secs(10);
const TRAIL_BREAK: Duration = Duration::from_secs(60);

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

/// Seconds since the motion of a target was received.
fn age(target: &Target, now: Monotonic) -> f64 {
    target
        .motion
        .as_ref()
        .map_or(0.0, |motion| now.since(motion.received).as_secs_f64())
}

/// Vessels, and what does not say what it is: they can collide and be missed.
fn is_vessel(kind: Kind) -> bool {
    matches!(
        kind,
        Kind::ClassA | Kind::ClassB | Kind::Aircraft | Kind::Unknown
    )
}

impl Default for Assessor {
    fn default() -> Self {
        Self {
            limits: Limits::default(),
            followed: BTreeMap::new(),
            blind_since: None,
            blind: false,
            last: None,
            approaches: SnapshotCell::new(Arc::default()),
            trail: VecDeque::new(),
            unbroken: None,
            apart: BTreeMap::new(),
            others: BTreeSet::new(),
        }
    }
}

impl Assessor {
    /// Takes the limits in force.
    pub fn set_limits(&mut self, limits: Limits) {
        self.limits = limits;
    }

    /// Where readers load what the last assessment found for each target it could assess.
    pub fn approaches(&self) -> ApproachCell {
        self.approaches.clone()
    }

    /// Takes up the restored alerts (SPEC-0214): each waits for its target to be heard.
    pub fn take_up(&mut self, alerts: &[Alert], _now: Monotonic) {
        for alert in alerts {
            if alert.identity.origin != ORIGIN || alert.condition == Condition::Ended {
                continue;
            }
            if alert.identity.kind == NOT_WATCHING {
                self.blind = true;
                continue;
            }
            let Subject::Target(mmsi) = alert.identity.subject else {
                continue;
            };
            let Some(at) = KINDS.iter().position(|kind| alert.identity.kind == *kind) else {
                continue;
            };
            if let Some(flag) = self.followed.entry(mmsi).or_default().raised.get_mut(at) {
                *flag = true;
            }
        }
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
        if let Some(own) = own {
            self.keep(own.position, now);
        }
        let mut marked = BTreeSet::new();
        let mut unheard: BTreeSet<u32> = self.followed.keys().copied().collect();
        let mut others = Vec::new();
        for target in targets {
            unheard.remove(&target.mmsi);
            // Distress beacons have alerts of their own (SPEC-0114).
            if target.own {
                marked.insert(target.mmsi);
                if let Some(own) = own {
                    self.judge(target, own.position, now);
                }
            }
            let ours = target.own && !self.others.contains(&target.mmsi);
            if ours || matches!(target.kind, Kind::Distress(_)) {
                // What was raised before it was known for that is over.
                if let Some(mut followed) = self.followed.remove(&target.mmsi) {
                    for at in 0..KINDS.len() {
                        end(&mut followed, at, target.mmsi, alerts, now);
                    }
                }
                continue;
            }
            others.push(target);
        }
        // Seen elsewhere once stays so while it is marked: a ship coming at us passes where we are.
        self.others.retain(|mmsi| marked.contains(mmsi));
        self.apart.retain(|mmsi, _| marked.contains(mmsi));
        let any = !others.is_empty();
        let mut approaches = BTreeMap::new();
        // Every collision first: where there is room for few alerts, they are the ones that count.
        for target in &others {
            let mut followed = self.followed.remove(&target.mmsi).unwrap_or_default();
            if let Some(found) = self.cpa(target, &mut followed, own.zip(way), alerts, now) {
                approaches.insert(target.mmsi, found);
            }
            self.followed.insert(target.mmsi, followed);
        }
        for target in others {
            let mut followed = self.followed.remove(&target.mmsi).unwrap_or_default();
            self.guard(target, &mut followed, own, alerts, now);
            self.lost(target, &mut followed, own, alerts, now);
            self.aid_area(target, &mut followed, own, alerts, now);
            self.followed.insert(target.mmsi, followed);
        }
        self.approaches.store(Arc::new(approaches));
        self.forget(unheard, alerts, now);
        self.watching(any && way.is_none(), any, way.is_some(), alerts, now);
    }

    fn keep(&mut self, position: Position, now: Monotonic) {
        if let Some(&(last, _)) = self.trail.back() {
            if now.since(last) > TRAIL_BREAK {
                self.unbroken = None;
            } else if now.since(last) < TRAIL_EVERY {
                return;
            }
        }
        self.unbroken.get_or_insert(now);
        self.trail.push_back((now, position));
        while (self.trail.front()).is_some_and(|&(at, _)| now.since(at) > TRAIL) {
            self.trail.pop_front();
        }
    }

    /// Takes a marked target for another ship once it has gone on being heard where the own vessel
    /// has not lately been.
    fn judge(&mut self, target: &Target, own: Position, now: Monotonic) {
        let kept = self
            .unbroken
            .is_some_and(|since| now.since(since) >= TRAIL_ENOUGH);
        let there = fresh(target, now).and_then(|motion| motion.position);
        let (true, Some(there), Some(report)) = (kept, there, target.motion.as_ref()) else {
            return;
        };
        let far = |from| geodesic::inverse(from, there).distance.metres() > ELSEWHERE;
        if far(own) && self.trail.iter().all(|&(_, from)| far(from)) {
            let first = *self.apart.entry(target.mmsi).or_insert(report.received);
            if report.received.since(first) >= ELSEWHERE_FOR {
                self.others.insert(target.mmsi);
            }
        } else {
            self.apart.remove(&target.mmsi);
        }
    }

    fn cpa(
        &self,
        target: &Target,
        followed: &mut Followed,
        own: Option<(Own, Velocity)>,
        alerts: &mut Alerts,
        now: Monotonic,
    ) -> Option<Approach> {
        let other = fresh(target, now)
            .filter(|_| is_vessel(target.kind))
            .and_then(|m| m.position.zip(velocity(m.speed, m.course)));
        let found = own.zip(other).and_then(|((own, way), (position, theirs))| {
            let old = age(target, now);
            let approach = cpa::approach(own.position, way, position, theirs, old)?;
            Some((approach, position))
        });
        let Some((approach, position)) = found else {
            followed.cpa_clear = None;
            cannot_tell(followed, AT_CPA, target.mmsi, alerts, now);
            return None;
        };
        let time = approach.time.filter(|_| approach.relative_speed >= STILL);
        let danger = approach.distance < self.limits.cpa
            && time.is_some_and(|time| (0.0..=self.limits.tcpa).contains(&time));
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
        if danger {
            followed.cpa_clear = None;
            raise(followed, AT_CPA, target.mmsi, details, alerts, now);
        } else {
            let since = *followed.cpa_clear.get_or_insert(now);
            if now.since(since) >= CLEAR_AFTER {
                end(followed, AT_CPA, target.mmsi, alerts, now);
            } else {
                follow(followed, AT_CPA, target.mmsi, details, alerts, now);
            }
        }
        Some(Approach {
            distance: approach.range,
            cpa: approach.distance,
            tcpa: time,
            at: now,
        })
    }

    fn guard(
        &self,
        target: &Target,
        followed: &mut Followed,
        own: Option<Own>,
        alerts: &mut Alerts,
        now: Monotonic,
    ) {
        let mmsi = target.mmsi;
        let Some(radius) = self.limits.guard_radius else {
            followed.guard_clear = None;
            end(followed, AT_GUARD, mmsi, alerts, now);
            return;
        };
        let motion = fresh(target, now);
        let position = motion.and_then(|motion| motion.position);
        // Where it is by now, when its way is known.
        let theirs = motion
            .and_then(|motion| velocity(motion.speed, motion.course))
            .unwrap_or_default();
        let range = own.zip(position).and_then(|(own, position)| {
            let still = Velocity::default();
            let old = age(target, now);
            Some(cpa::approach(own.position, still, position, theirs, old)?.range)
        });
        let Some(range) = range else {
            followed.guard_clear = None;
            cannot_tell(followed, AT_GUARD, mmsi, alerts, now);
            return;
        };
        let details = Details {
            values: vec![("distance".into(), range.round())],
            position,
            ..Details::default()
        };
        if range <= radius {
            followed.guard_clear = None;
            raise(followed, AT_GUARD, mmsi, details, alerts, now);
        } else {
            let since = *followed.guard_clear.get_or_insert(now);
            if now.since(since) >= CLEAR_AFTER {
                end(followed, AT_GUARD, mmsi, alerts, now);
            } else {
                follow(followed, AT_GUARD, mmsi, details, alerts, now);
            }
        }
    }

    fn aid_area(
        &self,
        target: &Target,
        followed: &mut Followed,
        own: Option<Own>,
        alerts: &mut Alerts,
        now: Monotonic,
    ) {
        let mmsi = target.mmsi;
        if self.limits.guard_radius.is_none() {
            followed.area_clear = None;
            end(followed, AT_AREA, mmsi, alerts, now);
            return;
        }
        let areas = target.areas(now);
        let Some(own) = own else {
            followed.area_clear = None;
            cannot_tell(followed, AT_AREA, mmsi, alerts, now);
            return;
        };
        let details = Details {
            position: Some(own.position),
            ..Details::default()
        };
        if let Some(area) = areas.iter().find(|area| inside(area, own.position)) {
            followed.held = Some(area.part);
            followed.area_clear = None;
            raise(followed, AT_AREA, mmsi, details, alerts, now);
            return;
        }
        if !followed.raised.get(AT_AREA).copied().unwrap_or(false) {
            return;
        }
        // Only an area that can still be built says that the boat has left it: parts run out one
        // by one. After a restart it is not known which, until all have had time to be heard.
        let built = |held: Option<AidAreaPart>| {
            areas
                .iter()
                .any(|area| watched(area) && held.is_none_or(|part| area.part == part))
        };
        let waiting = followed.held.is_none()
            && alerts.restored(&of_target(AT_AREA, mmsi))
            && now.since(alerts.restored_at()) < EXTENT_KEPT_FOR;
        if waiting || !built(followed.held) {
            followed.area_clear = None;
            cannot_tell(followed, AT_AREA, mmsi, alerts, now);
            return;
        }
        let since = *followed.area_clear.get_or_insert(now);
        if now.since(since) >= CLEAR_AFTER {
            followed.held = None;
            end(followed, AT_AREA, mmsi, alerts, now);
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
        if followed.heard != Some(target.last_heard) {
            let restored = alerts.restored(&of_target(AT_LOST, target.mmsi));
            if followed.heard.is_some() || restored {
                end(followed, AT_LOST, target.mmsi, alerts, now);
            }
            followed.heard = Some(target.last_heard);
        }
        if now.since(target.last_heard) < LOST_AFTER {
            // Each motion is judged once, while it is fresh: where it was and how fast, from where
            // we then were. What says nothing of its motion changes nothing.
            let received = target.motion.as_ref().map(|motion| motion.received);
            if followed.judged == received {
                return;
            }
            let judged = own.zip(fresh(target, now)).and_then(|(own, motion)| {
                let position = motion.position?;
                let under_way = motion.speed? >= UNDER_WAY && is_vessel(target.kind);
                let still = Velocity::default();
                let range = cpa::approach(own.position, still, position, still, 0.0)?.range;
                Some((under_way && range <= self.limits.lost_range).then_some(position))
            });
            if let Some(judged) = judged {
                followed.judged = received;
                followed.missed = judged;
            }
        } else if let Some(position) = followed.missed {
            let details = Details {
                position: Some(position),
                ..Details::default()
            };
            // Refused for lack of room, it is tried again.
            if raise(followed, AT_LOST, target.mmsi, details, alerts, now) {
                followed.missed = None;
            }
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
                if (at == AT_GUARD || at == AT_AREA) && self.limits.guard_radius.is_none() {
                    end(followed, at, mmsi, alerts, now);
                    continue;
                }
                let wanted = of_target(at, mmsi);
                // Restored and not heard since: there is as long to hear it as a target gets
                // before it is lost.
                if alerts.restored(&wanted) && now.since(alerts.restored_at()) < LOST_AFTER {
                    continue;
                }
                let live = listed
                    .iter()
                    .find(|a| a.identity == wanted && a.condition != Condition::Ended);
                match live {
                    Some(alert) if alert.acknowledged.is_none() => {
                        if at != AT_LOST {
                            cannot_tell(followed, at, mmsi, alerts, now);
                        }
                    }
                    _ => end(followed, at, mmsi, alerts, now),
                }
            }
            if followed.raised == [false; 4] {
                self.followed.remove(&mmsi);
            }
        }
    }

    /// Says when collision is not being assessed.
    fn watching(&mut self, blind: bool, any: bool, way: bool, alerts: &mut Alerts, now: Monotonic) {
        let wanted = identity(NOT_WATCHING, Subject::OwnVessel);
        if !blind {
            self.blind_since = None;
            // What is over when there is nothing to watch, or it can be watched.
            // Restored, it is over only once our own way is known.
            if self.blind && (way || !alerts.restored(&wanted)) {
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

/// Whether the position is inside a closed area that an aid marks; its structure, the circle it
/// swings in and open lines are not such areas (SPEC-0348).
fn inside(area: &AidArea, at: Position) -> bool {
    if !watched(area) {
        return false;
    }
    match &area.shape {
        AidShape::Circle { centre, radius } => {
            geodesic::inverse(*centre, at).distance.metres() <= *radius
        }
        AidShape::Sector {
            centre,
            radius,
            from,
            to,
        } => {
            let line = geodesic::inverse(*centre, at);
            let tau = std::f64::consts::TAU;
            let along = (line.initial_azimuth.radians() - from.radians()).rem_euclid(tau);
            line.distance.metres() <= *radius
                && along <= (to.radians() - from.radians()).rem_euclid(tau)
        }
        AidShape::Ring { points } => {
            // The corners on a flat plane with the position at its middle: how many sides a line
            // from there to the east crosses.
            let corners: Vec<(f64, f64)> = points
                .iter()
                .map(|&point| {
                    let line = geodesic::inverse(at, point);
                    let (east, north) = line.initial_azimuth.radians().sin_cos();
                    let metres = line.distance.metres();
                    (metres * east, metres * north)
                })
                .collect();
            let next = corners.iter().cycle().skip(1);
            let crossed = corners
                .iter()
                .zip(next)
                .filter(|&(&(x1, y1), &(x2, y2))| {
                    (y1 > 0.0) != (y2 > 0.0) && x1 - y1 * (x2 - x1) / (y2 - y1) > 0.0
                })
                .count();
            crossed % 2 == 1
        }
        AidShape::Line { .. } => false,
    }
}

/// Whether this is a closed area that an aid marks.
fn watched(area: &AidArea) -> bool {
    !matches!(area.part, AidAreaPart::Structure | AidAreaPart::SwingCircle)
        && !matches!(area.shape, AidShape::Line { .. })
}

/// Raises an alert, or tells a live one's values anew when that is due. Whether it is there.
fn raise(
    followed: &mut Followed,
    at: usize,
    mmsi: u32,
    details: Details,
    alerts: &mut Alerts,
    now: Monotonic,
) -> bool {
    let told = followed.told.get(at).copied().flatten();
    if told.is_some_and(|told| now.since(told) < VALUES_EVERY) {
        return true;
    }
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
    if raised && let Some(told) = followed.told.get_mut(at) {
        *told = Some(now);
    }
    raised
}

/// The values of an alert that stays for a while after its danger.
fn follow(
    followed: &mut Followed,
    at: usize,
    mmsi: u32,
    details: Details,
    alerts: &mut Alerts,
    now: Monotonic,
) {
    // Restored and found clear, it is not said again: it ends after the time it takes.
    if followed.raised.get(at).copied().unwrap_or(false) && !alerts.restored(&of_target(at, mmsi)) {
        raise(followed, at, mmsi, details, alerts, now);
    }
}

fn end(followed: &mut Followed, at: usize, mmsi: u32, alerts: &mut Alerts, now: Monotonic) {
    if let Some(told) = followed.told.get_mut(at) {
        *told = None;
    }
    if let Some(flag) = followed.raised.get_mut(at)
        && std::mem::take(flag)
    {
        alerts.end(&of_target(at, mmsi), now);
    }
}

fn cannot_tell(followed: &mut Followed, at: usize, mmsi: u32, alerts: &mut Alerts, now: Monotonic) {
    if followed.raised.get(at).copied().unwrap_or(false) {
        // When it can tell again, it says so at once.
        if let Some(told) = followed.told.get_mut(at) {
            *told = None;
        }
        alerts.unknown(&of_target(at, mmsi), now);
    }
}

#[cfg(test)]
mod tests;
