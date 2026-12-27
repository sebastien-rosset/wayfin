//! The last hour of positions and own values, and the positions expected from the latest motion
//! (SPEC-0161). Kept in memory, on the monotonic clock. Only what the store took gets here, and a
//! prediction is worked out when asked and never kept.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use engine_api::{Known, Monotonic, Path, Predicted, Sample, TrackPoint, Tracked};
use geodesy::geodesic::direct;
use geodesy::{Angle, Distance, Position};

/// How long a point or sample is kept.
pub const KEPT_FOR: Duration = Duration::from_secs(3600);
/// The least time between two kept points of a target.
pub const TARGET_STEP: Duration = Duration::from_secs(10);
/// The least time between two kept samples of the own vessel.
pub const OWN_STEP: Duration = Duration::from_secs(1);
/// The most points in the track of one target: an hour at [`TARGET_STEP`].
pub const MAX_TARGET_POINTS: usize = 360;
/// The most points of all targets together.
pub const MAX_ALL_TARGET_POINTS: usize = 100_000;
/// The most points of the own track, and samples of one path: an hour at [`OWN_STEP`].
pub const MAX_OWN_POINTS: usize = 3600;
/// The most samples of all paths together.
pub const MAX_ALL_SAMPLES: usize = 200_000;
/// How far after its report a position is predicted.
pub const HORIZON: Duration = Duration::from_secs(3600);
/// Under this speed, in metres per second, a vessel with no course is taken to stay where it is.
pub const STILL: f64 = 0.1;

/// A report, and until when it was fresh.
#[derive(Debug, Clone)]
pub(crate) struct Point {
    pub(crate) point: TrackPoint,
    pub(crate) until: Monotonic,
}

/// The track of one subject.
#[derive(Debug)]
struct Track {
    points: VecDeque<Point>,
    /// The latest report, kept or not: what a prediction starts from.
    latest: Option<Point>,
    /// When the latest report of it arrived, with a position or not.
    heard: Option<Monotonic>,
    /// The own vessel only: the last look that found a fresh position.
    seen: Monotonic,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            points: VecDeque::new(),
            latest: None,
            heard: None,
            seen: Monotonic::ZERO,
        }
    }
}

impl Track {
    /// Takes a report. Returns how many points were added less how many were dropped.
    fn take(&mut self, at: Monotonic, report: Option<Point>, step: Duration, most: usize) -> isize {
        self.heard = Some(at);
        let Some(report) = report else {
            // What was said before no longer holds.
            self.latest = None;
            if let Some(last) = self.points.back_mut() {
                last.until = last.until.min(at);
            }
            return 0;
        };
        self.latest = Some(report.clone());
        if self
            .points
            .back()
            .is_some_and(|last| report.point.at < last.point.at.plus(step))
        {
            return 0;
        }
        self.points.push_back(report);
        if self.points.len() > most {
            self.points.pop_front();
            return 0;
        }
        1
    }

    /// Drops what is too old at `now`. Returns how many points went.
    fn expire(&mut self, now: Monotonic) -> usize {
        let old = |point: &Point| now.since(point.point.at) > KEPT_FOR;
        if self.latest.as_ref().is_some_and(old) {
            self.latest = None;
        }
        let before = self.points.len();
        while self.points.front().is_some_and(old) {
            self.points.pop_front();
        }
        before - self.points.len()
    }

    fn between(&self, from: Monotonic, to: Monotonic) -> Vec<TrackPoint> {
        self.points
            .iter()
            .map(|point| &point.point)
            .filter(|point| from <= point.at && point.at <= to)
            .cloned()
            .collect()
    }

    fn known(&self, at: Monotonic, now: Monotonic) -> Known {
        if at > now {
            return self
                .latest
                .as_ref()
                .filter(|latest| now <= latest.until)
                .and_then(|latest| predict(&latest.point, at))
                .map_or(Known::Nothing, Known::Predicted);
        }
        // The latest report may be newer than the last point that was kept.
        self.latest
            .iter()
            .chain(self.points.iter().rev())
            .find(|point| point.point.at <= at)
            .filter(|point| at <= point.until)
            .map_or(Known::Nothing, |point| Known::Recorded(point.point.clone()))
    }
}

/// How long a reported turn is taken to go on. Held longer, it would draw circles.
pub const TURN_FOR: Duration = Duration::from_secs(60);
/// The longest piece of a turn that is drawn as a straight line.
const TURN_STEP: f64 = 5.0;

/// Where a vessel that turns at `rate` for [`TURN_FOR`] and then holds its course is, after
/// `seconds` at `speed`: the position and the time still to run straight, with the course for it.
fn turned(
    mut position: Position,
    mut course: Angle,
    rate: f64,
    speed: f64,
    seconds: f64,
) -> Option<(Position, Angle, f64)> {
    let turning = seconds.min(TURN_FOR.as_secs_f64());
    let steps = (turning / TURN_STEP).ceil();
    let mut done = 0.0;
    while done < steps {
        let step = turning / steps;
        // The course halfway through the piece.
        let halfway = Angle::from_radians(course.radians() + rate * step / 2.0);
        position = direct(position, halfway, Distance::from_metres(speed * step))
            .ok()?
            .end;
        course = Angle::from_radians(course.radians() + rate * step);
        done += 1.0;
    }
    Some((position, course, seconds - turning))
}

/// Where the vessel of a report is expected to be at `at`: along its course, at its speed, turning
/// as it was for a short time.
fn predict(from: &TrackPoint, at: Monotonic) -> Option<Predicted> {
    let after = at.since(from.at);
    let speed = from.speed.filter(|speed| speed.is_finite())?;
    if after > HORIZON {
        return None;
    }
    let position = match from.course {
        Some(course) => {
            let seconds = after.as_secs_f64();
            let (position, course, rest) = match from.turn.filter(|rate| rate.is_finite()) {
                Some(rate) => turned(from.position, course, rate, speed, seconds)?,
                None => (from.position, course, seconds),
            };
            direct(position, course, Distance::from_metres(speed * rest))
                .ok()?
                .end
        }
        None if speed < STILL => from.position,
        None => return None,
    };
    Some(Predicted {
        at,
        position,
        from: from.clone(),
    })
}

/// What was, for one store.
#[derive(Debug, Default)]
pub struct History {
    own: Track,
    targets: BTreeMap<u32, Track>,
    /// The points of all targets together.
    target_points: usize,
    values: BTreeMap<Path, VecDeque<Sample>>,
    /// The samples of all paths together.
    samples: usize,
}

impl History {
    /// Takes a report of a target; `None` when it says the position is no longer known.
    pub(crate) fn target(&mut self, at: Monotonic, mmsi: u32, report: Option<Point>) {
        if report.is_none() && !self.targets.contains_key(&mmsi) {
            return;
        }
        let track = self.targets.entry(mmsi).or_default();
        let added = track.take(at, report, TARGET_STEP, MAX_TARGET_POINTS);
        self.target_points = self.target_points.saturating_add_signed(added);
        while self.target_points > MAX_ALL_TARGET_POINTS {
            let oldest = self.targets.iter().min_by_key(|(_, track)| track.heard);
            let Some(mmsi) = oldest.map(|(&mmsi, _)| mmsi) else {
                break;
            };
            if let Some(gone) = self.targets.remove(&mmsi) {
                self.target_points = self.target_points.saturating_sub(gone.points.len());
            }
        }
    }

    /// Takes the own position as it is now; `None` when there is no fresh one.
    pub(crate) fn own(&mut self, now: Monotonic, report: Option<Point>) {
        let Some(report) = report else {
            // What was there no longer holds: it held up to the last look that found it.
            self.own.latest = None;
            if let Some(last) = self.own.points.back_mut() {
                last.until = last.until.min(self.own.seen);
            }
            return;
        };
        self.own.seen = now;
        let at = report.point.at;
        // The same report is seen at every look until the next one comes.
        if self.own.heard.is_some_and(|heard| at <= heard) {
            self.own.latest = Some(report);
            return;
        }
        self.own.take(at, Some(report), OWN_STEP, MAX_OWN_POINTS);
    }

    /// Takes the selected value of an own path.
    pub(crate) fn value(&mut self, path: &Path, sample: Sample) {
        if !self.values.contains_key(path) {
            self.values.insert(path.clone(), VecDeque::new());
        }
        let Some(series) = self.values.get_mut(path) else {
            return;
        };
        if series
            .back()
            .is_some_and(|last| sample.at < last.at.plus(OWN_STEP))
        {
            return;
        }
        series.push_back(sample);
        if series.len() > MAX_OWN_POINTS {
            series.pop_front();
            return;
        }
        self.samples += 1;
        if self.samples > MAX_ALL_SAMPLES {
            let longest = self.values.values_mut().max_by_key(|series| series.len());
            if longest.and_then(VecDeque::pop_front).is_some() {
                self.samples -= 1;
            }
        }
    }

    /// Drops what is older than [`KEPT_FOR`].
    pub(crate) fn expire(&mut self, now: Monotonic) {
        self.own.expire(now);
        let mut gone = 0;
        self.targets.retain(|_, track| {
            gone += track.expire(now);
            !track.points.is_empty() || track.latest.is_some()
        });
        self.target_points = self.target_points.saturating_sub(gone);
        let mut gone = 0;
        self.values.retain(|_, series| {
            while series
                .front()
                .is_some_and(|sample| now.since(sample.at) > KEPT_FOR)
            {
                series.pop_front();
                gone += 1;
            }
            !series.is_empty()
        });
        self.samples = self.samples.saturating_sub(gone);
    }

    fn of(&self, of: Tracked) -> Option<&Track> {
        match of {
            Tracked::OwnVessel => Some(&self.own),
            Tracked::Target(mmsi) => self.targets.get(&mmsi),
        }
    }

    /// The recorded positions from `from` to `to`, oldest first.
    pub fn track(&self, of: Tracked, from: Monotonic, to: Monotonic) -> Vec<TrackPoint> {
        self.of(of)
            .map_or_else(Vec::new, |track| track.between(from, to))
    }

    /// The recorded samples of an own path from `from` to `to`, oldest first.
    pub fn values(&self, path: &Path, from: Monotonic, to: Monotonic) -> Vec<Sample> {
        self.values.get(path).map_or_else(Vec::new, |series| {
            series
                .iter()
                .filter(|sample| from <= sample.at && sample.at <= to)
                .cloned()
                .collect()
        })
    }

    /// What is known at `now` about where a subject is at `at`.
    pub fn known(&self, of: Tracked, at: Monotonic, now: Monotonic) -> Known {
        self.of(of)
            .map_or(Known::Nothing, |track| track.known(at, now))
    }
}

#[cfg(test)]
mod tests;
