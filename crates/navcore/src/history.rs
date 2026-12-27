//! The recent positions and own values, a thinned older tier of them, and the positions expected
//! from the latest motion (SPEC-0161, SPEC-0166). Kept in memory, on the monotonic clock. Only what
//! the store took gets here, and a prediction is worked out when asked and never kept. Saving the
//! older tier is the caller's.

use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

use engine_api::{Known, Monotonic, Path, Predicted, Sample, Spread, TrackPoint, Tracked, Value};
use geodesy::geodesic::direct;
use geodesy::{Angle, Distance, Position};

use crate::contract::{self, Contract};

/// How long a point or sample is kept in the recent tier, unless a setting says otherwise.
pub const KEPT_FOR: Duration = Duration::from_secs(3600);
/// The least time between two older points or samples of one subject.
pub const COARSE_STEP: Duration = Duration::from_secs(60);
/// The most older points of all targets together.
pub const MAX_OLDER_POINTS: usize = 200_000;
/// The most older samples of all paths together.
pub const MAX_OLDER_SAMPLES: usize = 200_000;
/// The most that waits to be saved; over it, what waited longest goes.
pub const MAX_UNSAVED: usize = 200_000;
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
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    /// The report.
    pub point: TrackPoint,
    /// Until when what it says holds.
    pub until: Monotonic,
}

/// What enters the older tier, to be saved, or comes back to it.
#[derive(Debug, Clone, PartialEq)]
pub enum Kept {
    /// A point of a track.
    Point {
        /// Whose.
        of: Tracked,
        /// The point.
        point: Point,
    },
    /// A sample of an own path.
    Sample {
        /// The path.
        path: Path,
        /// The sample.
        sample: Sample,
    },
}

/// The track of one subject.
#[derive(Debug)]
struct Track {
    points: VecDeque<Point>,
    /// At most one point a minute, for longer than `points`.
    older: VecDeque<Point>,
    /// The latest report, kept or not: what a prediction starts from.
    latest: Option<Point>,
    /// When the latest report of it arrived, with a position or not.
    heard: Option<Monotonic>,
    /// The own vessel only: the last look that found a fresh position.
    seen: Monotonic,
    /// Whether there has been a gap since the last older point.
    broken: bool,
    /// Whether the last older point has not been given out to be saved.
    unsaved: bool,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            points: VecDeque::new(),
            older: VecDeque::new(),
            latest: None,
            heard: None,
            seen: Monotonic::ZERO,
            broken: false,
            unsaved: false,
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
            self.broken = true;
            if let Some(last) = self.points.back_mut() {
                last.until = last.until.min(at);
            }
            return 0;
        };
        if self
            .latest
            .as_ref()
            .is_some_and(|latest| latest.until < report.point.at)
        {
            self.broken = true;
        }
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

    /// Takes the latest report into the older tier if a minute has passed. Returns the point that
    /// is complete with it, and whether one was added.
    fn thin(&mut self) -> (Option<Point>, bool) {
        let Some(report) = &self.latest else {
            return (None, false);
        };
        let mut done = None;
        if let Some(last) = self.older.back_mut() {
            if report.point.at < last.point.at.plus(COARSE_STEP) {
                return (None, false);
            }
            // Reports that were fresh all the way: the older one holds until the newer.
            if !self.broken {
                last.until = last.until.max(report.point.at);
            }
            if self.unsaved {
                done = Some(last.clone());
            }
        }
        self.older.push_back(report.clone());
        self.broken = false;
        self.unsaved = true;
        (done, true)
    }

    /// The last older point, once, when nothing more can change it.
    fn settle(&mut self) -> Option<Point> {
        if !std::mem::take(&mut self.unsaved) {
            return None;
        }
        self.older.back().cloned()
    }

    /// Drops what is too old at `now`. Returns how many points went, of each tier.
    fn expire(&mut self, now: Monotonic, recent: Duration, older: Duration) -> (usize, usize) {
        if self
            .latest
            .as_ref()
            .is_some_and(|point| now.since(point.point.at) > recent)
        {
            self.latest = None;
            self.broken = true;
        }
        (
            drop_old(&mut self.points, now, recent),
            drop_old(&mut self.older, now, older),
        )
    }

    fn is_empty(&self) -> bool {
        self.points.is_empty() && self.older.is_empty() && self.latest.is_none()
    }

    fn between(&self, from: Monotonic, to: Monotonic) -> Vec<TrackPoint> {
        // The older tier answers where the recent one no longer reaches.
        let reach = self.points.front().map(|point| point.point.at);
        self.older
            .iter()
            .filter(|point| reach.is_none_or(|reach| point.point.at < reach))
            .chain(&self.points)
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
        let reach = self.points.front().map(|point| point.point.at);
        let found = self
            .latest
            .iter()
            .chain(self.points.iter().rev())
            .find(|point| point.point.at <= at)
            .filter(|point| at <= point.until);
        found
            .or_else(|| {
                self.older
                    .iter()
                    .rev()
                    .find(|point| point.point.at <= at)
                    .filter(|point| reach.is_none_or(|reach| at < reach) && at <= point.until)
            })
            .map_or(Known::Nothing, |point| Known::Recorded(point.point.clone()))
    }
}

fn drop_old(points: &mut VecDeque<Point>, now: Monotonic, keep: Duration) -> usize {
    let before = points.len();
    while points
        .front()
        .is_some_and(|point| now.since(point.point.at) > keep)
    {
        points.pop_front();
    }
    before - points.len()
}

/// The numbers of the minute that is being gathered.
#[derive(Debug)]
struct Minute {
    start: Monotonic,
    last: Sample,
    /// The least, the greatest, the sum and the count, of numbers that do not wrap around.
    numbers: Option<(f64, f64, f64, u32)>,
}

impl Minute {
    fn new(sample: Sample, wraps: bool) -> Self {
        let numbers = match sample.value {
            Value::Number(number) if !wraps => Some((number, number, number, 1)),
            _ => None,
        };
        Self {
            start: sample.at,
            last: sample,
            numbers,
        }
    }

    fn add(&mut self, sample: Sample) {
        if let (Some((min, max, sum, count)), Value::Number(number)) =
            (&mut self.numbers, &sample.value)
        {
            *min = min.min(*number);
            *max = max.max(*number);
            *sum += number;
            *count = count.saturating_add(1);
        }
        self.last = sample;
    }

    fn close(self) -> Sample {
        let spread = self.numbers.map(|(min, max, sum, count)| Spread {
            min,
            max,
            mean: sum / f64::from(count),
        });
        Sample {
            spread,
            ..self.last
        }
    }
}

/// Whether the numbers of a path are angles that wrap around, which have no mean of their own.
fn wraps(path: &Path) -> bool {
    let direction = Contract::Number(0.0, std::f64::consts::TAU);
    path.as_str().starts_with("environment.wind.angle")
        || contract::of(path.as_str()) == Some(direction)
}

/// The samples of one path.
#[derive(Debug, Default)]
struct Series {
    samples: VecDeque<Sample>,
    older: VecDeque<Sample>,
    minute: Option<Minute>,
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
#[derive(Debug)]
pub struct History {
    own: Track,
    targets: BTreeMap<u32, Track>,
    /// The points of all targets together.
    target_points: usize,
    older_points: usize,
    values: BTreeMap<Path, Series>,
    /// The samples of all paths together.
    samples: usize,
    older_samples: usize,
    /// How long each tier is kept.
    recent: Duration,
    older: Duration,
    /// What entered the older tier and has not been taken to be saved; `None` when nothing is saved.
    unsaved: Option<VecDeque<Kept>>,
}

impl Default for History {
    fn default() -> Self {
        Self {
            own: Track::default(),
            targets: BTreeMap::new(),
            target_points: 0,
            older_points: 0,
            values: BTreeMap::new(),
            samples: 0,
            older_samples: 0,
            recent: KEPT_FOR,
            older: Duration::ZERO,
            unsaved: None,
        }
    }
}

/// The most of one series in the recent tier: `an_hour` for each hour it is kept.
fn most(an_hour: usize, recent: Duration) -> usize {
    let hours = recent.as_secs().div_ceil(KEPT_FOR.as_secs()).max(1);
    an_hour.saturating_mul(usize::try_from(hours).unwrap_or(usize::MAX))
}

fn save(unsaved: &mut Option<VecDeque<Kept>>, kept: Kept) {
    if let Some(unsaved) = unsaved {
        if unsaved.len() >= MAX_UNSAVED {
            unsaved.pop_front();
        }
        unsaved.push_back(kept);
    }
}

impl History {
    /// Sets how long the recent and the older tier are kept; an older length of zero keeps none.
    pub fn set_lengths(&mut self, recent: Duration, older: Duration) {
        self.recent = recent;
        self.older = older;
    }

    /// From now on, what enters the older tier waits to be taken by [`History::take_unsaved`].
    pub fn save_older(&mut self) {
        self.unsaved.get_or_insert_default();
    }

    /// What has entered the older tier since the last time. With `all`, also what is still being
    /// gathered: for when the engine stops.
    pub fn take_unsaved(&mut self, all: bool) -> Vec<Kept> {
        if all {
            let own = std::iter::once((Tracked::OwnVessel, &mut self.own));
            let targets = self
                .targets
                .iter_mut()
                .map(|(&mmsi, track)| (Tracked::Target(mmsi), track));
            for (of, track) in own.chain(targets) {
                if let Some(point) = track.settle() {
                    save(&mut self.unsaved, Kept::Point { of, point });
                }
            }
            if self.older > Duration::ZERO {
                for (path, series) in &mut self.values {
                    if let Some(minute) = series.minute.take() {
                        let sample = minute.close();
                        series.older.push_back(sample.clone());
                        self.older_samples += 1;
                        let path = path.clone();
                        save(&mut self.unsaved, Kept::Sample { path, sample });
                    }
                }
            }
        }
        self.unsaved
            .as_mut()
            .map_or_else(Vec::new, |unsaved| unsaved.drain(..).collect())
    }

    /// Puts back what was saved, oldest first. It goes before what has been recorded since.
    pub fn restore(&mut self, kept: Vec<Kept>) {
        if self.older == Duration::ZERO {
            return;
        }
        for kept in kept.into_iter().rev() {
            match kept {
                Kept::Point { of, point } => {
                    let track = match of {
                        Tracked::OwnVessel => &mut self.own,
                        Tracked::Target(mmsi) => self.targets.entry(mmsi).or_default(),
                    };
                    if track
                        .older
                        .front()
                        .is_some_and(|first| first.point.at <= point.point.at)
                    {
                        continue;
                    }
                    if track.older.is_empty() {
                        // Nothing says that it held until what is heard now.
                        track.broken = true;
                    }
                    track.heard = track.heard.max(Some(point.point.at));
                    track.older.push_front(point);
                    if of != Tracked::OwnVessel {
                        self.older_points += 1;
                    }
                }
                Kept::Sample { path, sample } => {
                    let series = self.values.entry(path).or_default();
                    if series
                        .older
                        .front()
                        .is_some_and(|first| first.at <= sample.at)
                    {
                        continue;
                    }
                    series.older.push_front(sample);
                    self.older_samples += 1;
                }
            }
        }
        self.bound_older();
    }

    /// Takes a report of a target; `None` when it says the position is no longer known.
    pub(crate) fn target(&mut self, at: Monotonic, mmsi: u32, report: Option<Point>) {
        if report.is_none() && !self.targets.contains_key(&mmsi) {
            return;
        }
        let track = self.targets.entry(mmsi).or_default();
        let most = most(MAX_TARGET_POINTS, self.recent);
        let added = track.take(at, report, TARGET_STEP, most);
        self.target_points = self.target_points.saturating_add_signed(added);
        if self.older > Duration::ZERO {
            let (done, added) = track.thin();
            self.older_points += usize::from(added);
            if let Some(point) = done {
                let of = Tracked::Target(mmsi);
                save(&mut self.unsaved, Kept::Point { of, point });
            }
        }
        while self.target_points > MAX_ALL_TARGET_POINTS {
            let oldest = self
                .targets
                .iter_mut()
                .filter(|(_, track)| !track.points.is_empty())
                .min_by_key(|(_, track)| track.heard);
            let Some((&mmsi, track)) = oldest else {
                break;
            };
            self.target_points = self.target_points.saturating_sub(track.points.len());
            track.points.clear();
            track.latest = None;
            if track.older.is_empty() {
                self.targets.remove(&mmsi);
            }
        }
        self.bound_older();
    }

    fn bound_older(&mut self) {
        while self.older_points > MAX_OLDER_POINTS {
            let oldest = self
                .targets
                .values_mut()
                .filter(|track| !track.older.is_empty())
                .min_by_key(|track| track.heard);
            let Some(track) = oldest else {
                break;
            };
            self.older_points = self.older_points.saturating_sub(track.older.len());
            track.older.clear();
            track.unsaved = false;
        }
        while self.older_samples > MAX_OLDER_SAMPLES {
            let longest = self
                .values
                .values_mut()
                .max_by_key(|series| series.older.len());
            if longest
                .and_then(|series| series.older.pop_front())
                .is_none()
            {
                break;
            }
            self.older_samples -= 1;
        }
    }

    /// Takes the own position as it is now; `None` when there is no fresh one.
    pub(crate) fn own(&mut self, now: Monotonic, report: Option<Point>) {
        let Some(report) = report else {
            // What was there no longer holds: it held up to the last look that found it.
            self.own.latest = None;
            self.own.broken = true;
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
        let most = most(MAX_OWN_POINTS, self.recent);
        self.own.take(at, Some(report), OWN_STEP, most);
        if self.older > Duration::ZERO
            && let (Some(point), _) = self.own.thin()
        {
            let of = Tracked::OwnVessel;
            save(&mut self.unsaved, Kept::Point { of, point });
        }
    }

    /// Takes the selected value of an own path.
    pub(crate) fn value(&mut self, path: &Path, sample: Sample) {
        if !self.values.contains_key(path) {
            self.values.insert(path.clone(), Series::default());
        }
        let Some(series) = self.values.get_mut(path) else {
            return;
        };
        if series
            .samples
            .back()
            .is_some_and(|last| sample.at < last.at.plus(OWN_STEP))
        {
            return;
        }
        if self.older > Duration::ZERO {
            match &mut series.minute {
                Some(minute) if sample.at < minute.start.plus(COARSE_STEP) => {
                    minute.add(sample.clone());
                }
                minute => {
                    if let Some(done) = minute.replace(Minute::new(sample.clone(), wraps(path))) {
                        let done = done.close();
                        series.older.push_back(done.clone());
                        self.older_samples += 1;
                        let path = path.clone();
                        save(&mut self.unsaved, Kept::Sample { path, sample: done });
                    }
                }
            }
        }
        series.samples.push_back(sample);
        if series.samples.len() > most(MAX_OWN_POINTS, self.recent) {
            series.samples.pop_front();
        } else {
            self.samples += 1;
        }
        if self.samples > MAX_ALL_SAMPLES {
            let longest = self
                .values
                .values_mut()
                .max_by_key(|series| series.samples.len());
            if longest
                .and_then(|series| series.samples.pop_front())
                .is_some()
            {
                self.samples -= 1;
            }
        }
        self.bound_older();
    }

    /// Drops what is older than each tier keeps, and gives out what nothing more can change.
    pub(crate) fn expire(&mut self, now: Monotonic) {
        let (recent, older) = (self.recent, self.older);
        let settled = |track: &Track| {
            track.unsaved
                && track
                    .older
                    .back()
                    .is_some_and(|last| now.since(last.point.at) > 2 * COARSE_STEP)
        };
        if settled(&self.own)
            && let Some(point) = self.own.settle()
        {
            let of = Tracked::OwnVessel;
            save(&mut self.unsaved, Kept::Point { of, point });
        }
        self.own.expire(now, recent, older);
        let (mut gone, mut gone_older) = (0, 0);
        let unsaved = &mut self.unsaved;
        self.targets.retain(|&mmsi, track| {
            if settled(track)
                && let Some(point) = track.settle()
            {
                let of = Tracked::Target(mmsi);
                save(unsaved, Kept::Point { of, point });
            }
            let (points, old) = track.expire(now, recent, older);
            gone += points;
            gone_older += old;
            !track.is_empty()
        });
        self.target_points = self.target_points.saturating_sub(gone);
        self.older_points = self.older_points.saturating_sub(gone_older);
        let (mut gone, mut gone_older) = (0, 0);
        let older_samples = &mut self.older_samples;
        self.values.retain(|path, series| {
            // A minute that is over is complete whether or not another sample follows.
            if let Some(minute) = series
                .minute
                .take_if(|minute| now.since(minute.start) >= COARSE_STEP)
            {
                let sample = minute.close();
                series.older.push_back(sample.clone());
                *older_samples += 1;
                let path = path.clone();
                save(unsaved, Kept::Sample { path, sample });
            }
            while series
                .samples
                .front()
                .is_some_and(|sample| now.since(sample.at) > recent)
            {
                series.samples.pop_front();
                gone += 1;
            }
            while series
                .older
                .front()
                .is_some_and(|sample| now.since(sample.at) > older)
            {
                series.older.pop_front();
                gone_older += 1;
            }
            !series.samples.is_empty() || !series.older.is_empty() || series.minute.is_some()
        });
        self.samples = self.samples.saturating_sub(gone);
        self.older_samples = self.older_samples.saturating_sub(gone_older);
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
            let reach = series.samples.front().map(|sample| sample.at);
            series
                .older
                .iter()
                .filter(|sample| reach.is_none_or(|reach| sample.at < reach))
                .chain(&series.samples)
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
