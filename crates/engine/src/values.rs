//! The values kept with the track (SPEC-0167): what a moment holds, the thread that writes the
//! moments so that no input waits for the disk, re-dating, and the reads and exports.

use std::io::{self, BufWriter, Write};
use std::path::{Path as File, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use database::library::Library;
use database::values::{FILE, ValuesStore};
use engine_api::{
    Context, Exported, Freshness, Id, KeptValues, LibraryError, LibraryRead, Measured, Moment,
    Monotonic, Path, Quality, SourceHealth, Times, Value, ValuesError, ValuesPage, ValuesRequest,
    When, utc_text,
};
use navcore::store::Snapshot;
use route::vtk::{Attitude, Trackpoint};
use serde_json::{Map, Value as Json, json};

/// The path that is read from the received course, not from a path of the store.
const CROSS_TRACK: &str = "navigation.courseRhumbline.crossTrackError";

/// Moments that may wait for the disk; more are dropped and counted.
const QUEUE: usize = 64;

/// How long an end waits for the disk.
const END_WITHIN: Duration = Duration::from_secs(2);

/// A written time that is this close to the date is left (as SPEC-0153 takes a clock to be right).
const CLOSE: i64 = 2000;
/// A change of the computer's clock against the monotonic clock that is worth following.
const STEP: i64 = 1000;

/// Every live, good value of the own boat, from each source that has one (SPEC-0167, criteria 1
/// to 3).
pub fn collect(snapshot: &Snapshot, now: Monotonic) -> Vec<Measured> {
    let mut found = Vec::new();
    for key in engine_api::Snapshot::keys(snapshot) {
        if key.context != Context::SelfVessel {
            continue;
        }
        for source in snapshot.sources(&key, now) {
            if source.health != SourceHealth::Good {
                continue;
            }
            let Some(reading) = source.reading else {
                continue;
            };
            if reading.freshness != Freshness::Fresh || reading.quality != Quality::Good {
                continue;
            }
            found.push(Measured {
                path: key.path.clone(),
                source: source.source,
                value: reading.value,
                selected: source.selected,
            });
        }
    }
    if let Ok(path) = Path::new(CROSS_TRACK) {
        // The preferred sender first, which is the selected one.
        let errors = snapshot
            .received_courses(now)
            .into_iter()
            .filter_map(|course| course.cross_track_error)
            .filter_map(|part| Some((part.source.clone(), part.value.signed()?)));
        for (number, (source, metres)) in errors.enumerate() {
            found.push(Measured {
                path: path.clone(),
                source,
                value: Value::Number(metres),
                selected: number == 0,
            });
        }
    }
    found
}

/// How far the written times are ahead of the monotonic clock. It is one for points and moments,
/// so that those of one instant are moved by the same, and it follows only a step of the
/// computer's clock, not the milliseconds by which two clocks differ from reading to reading.
#[derive(Debug, Default)]
pub struct Offset(Option<i64>);

impl Offset {
    /// The offset of an instant `at`, in milliseconds on the monotonic clock, written as `time`.
    pub fn of(&mut self, time: i64, at: i64) -> i64 {
        let now = time.saturating_sub(at);
        match self.0 {
            Some(held) if held.abs_diff(now) <= STEP.unsigned_abs() => held,
            _ => {
                self.0 = Some(now);
                now
            }
        }
    }
}

/// What this run wrote, by row, with the offset of its times: what is needed to correct them once
/// the date is known (SPEC-0156). Rows are never used again.
#[derive(Debug, Default)]
pub struct Spans(Vec<(i64, i64, i64)>);

impl Spans {
    /// Takes that row `row` was written with a time of this offset.
    pub fn note(&mut self, row: i64, offset: i64) {
        match self.0.last_mut() {
            Some((_, last, held)) if *held == offset => *last = row,
            _ => self.0.push((row, row, offset)),
        }
    }

    /// The rows to move, as (first, last, by how much), when the date is `ahead` of the monotonic
    /// clock. What was noted is forgotten.
    pub fn shifts(&mut self, ahead: i64) -> Vec<(i64, i64, i64)> {
        std::mem::take(&mut self.0)
            .into_iter()
            .filter_map(|(first, last, offset)| {
                let shift = ahead.saturating_sub(offset);
                (shift.saturating_abs() > CLOSE).then_some((first, last, shift))
            })
            .collect()
    }
}

enum Message {
    Add {
        time: i64,
        offset: i64,
        values: Vec<Measured>,
    },
    /// The date is this far ahead of the monotonic clock.
    Dated(i64),
    End,
}

/// The engine's side of the writing of moments.
#[derive(Debug)]
pub struct ValuesLog {
    sender: SyncSender<Message>,
    thread: Option<JoinHandle<()>>,
    problems: Arc<Mutex<Vec<String>>>,
    dropped: bool,
    said_dropped: bool,
}

impl ValuesLog {
    /// Writes into the data directory, in no more than `limit` bytes.
    ///
    /// # Errors
    ///
    /// When the thread cannot be started.
    pub fn start(data: &File, limit: u64) -> io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel(QUEUE);
        let problems = Arc::new(Mutex::new(Vec::new()));
        let writer = Writer::new(data.to_owned(), limit, Arc::clone(&problems));
        let thread = std::thread::Builder::new()
            .name("values".to_owned())
            .spawn(move || writer.run(&receiver))?;
        Ok(Self {
            sender,
            thread: Some(thread),
            problems,
            dropped: false,
            said_dropped: false,
        })
    }

    /// Takes the values of one instant. Never waits.
    pub fn add(&mut self, time: i64, offset: i64, values: Vec<Measured>) {
        let message = Message::Add {
            time,
            offset,
            values,
        };
        if let Err(TrySendError::Full(_) | TrySendError::Disconnected(_)) =
            self.sender.try_send(message)
        {
            self.dropped = true;
        }
    }

    /// Takes that the date is `ahead` of the monotonic clock; `false` while the disk holds the
    /// thread up, when it is to be said again.
    pub fn dated(&mut self, ahead: i64) -> bool {
        self.sender.try_send(Message::Dated(ahead)).is_ok()
    }

    /// What the crew is to be told since the last call.
    pub fn take_problems(&mut self) -> Vec<String> {
        let mut problems =
            std::mem::take(&mut *self.problems.lock().unwrap_or_else(PoisonError::into_inner));
        if self.dropped && !self.said_dropped {
            problems.push("values: the disk is slow, and not everything is kept".to_owned());
            self.said_dropped = true;
        }
        problems
    }
}

impl Drop for ValuesLog {
    /// Writes what waits, unless the disk does not let it within [`END_WITHIN`].
    fn drop(&mut self) {
        let deadline = Instant::now() + END_WITHIN;
        let mut end = Message::End;
        while let Err(TrySendError::Full(back)) = self.sender.try_send(end) {
            if Instant::now() >= deadline {
                return;
            }
            end = back;
            std::thread::sleep(Duration::from_millis(10));
        }
        if let Some(thread) = self.thread.take() {
            while !thread.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
            if thread.is_finished() {
                let _ = thread.join();
            }
        }
    }
}

struct Writer {
    data: PathBuf,
    limit: u64,
    store: Option<ValuesStore>,
    /// What was written before the date was known; `None` once it is.
    run: Option<Spans>,
    /// What is still to be moved: tried again until it is done.
    unmoved: Vec<(i64, i64, i64)>,
    /// A failure was said; until a write succeeds.
    failing: bool,
    problems: Arc<Mutex<Vec<String>>>,
}

impl Writer {
    fn new(data: PathBuf, limit: u64, problems: Arc<Mutex<Vec<String>>>) -> Self {
        Self {
            data,
            limit,
            store: None,
            run: Some(Spans::default()),
            unmoved: Vec::new(),
            failing: false,
            problems,
        }
    }

    fn run(mut self, receiver: &Receiver<Message>) {
        // A lower limit than the last run's shrinks what is there at once.
        if self.data.join(FILE).exists() {
            let done = self.with(|store, limit| store.trim(limit));
            self.said(done);
        }
        while let Ok(message) = receiver.recv() {
            match message {
                Message::Add {
                    time,
                    offset,
                    values,
                } => {
                    self.correct();
                    let done = self.with(|store, limit| {
                        store.trim(limit)?;
                        let row = store.add(time, &values)?;
                        store.trim(limit)?;
                        Ok(row)
                    });
                    if let (Ok(row), Some(run)) = (&done, &mut self.run) {
                        run.note(*row, offset);
                    }
                    self.said(done.map(drop));
                }
                Message::Dated(ahead) => {
                    self.unmoved = self.run.take().unwrap_or_default().shifts(ahead);
                    self.correct();
                }
                Message::End => break,
            }
        }
    }

    /// Moves what is still to be moved; what fails stays for the next time.
    fn correct(&mut self) {
        for (first, last, shift) in std::mem::take(&mut self.unmoved) {
            let done = self.with(|store, _| store.retime(first, last, shift));
            if done.is_err() {
                self.unmoved.push((first, last, shift));
            }
            self.said(done);
        }
    }

    /// Does something with the store, which is opened when it is not.
    fn with<T>(
        &mut self,
        what: impl FnOnce(&mut ValuesStore, u64) -> Result<T, ValuesError>,
    ) -> Result<T, ValuesError> {
        let store = match self.store.take() {
            Some(store) => store,
            None => ValuesStore::open(&self.data)?,
        };
        let store = self.store.insert(store);
        what(store, self.limit)
    }

    fn said(&mut self, done: Result<(), ValuesError>) {
        match done {
            Ok(()) => self.failing = false,
            Err(error) => {
                if !std::mem::replace(&mut self.failing, true) {
                    self.problems
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(format!("values are not kept: {error}"));
                }
                self.store = None;
            }
        }
    }
}

/// The values of one data directory, read beside an engine that writes them or with none.
#[derive(Debug)]
pub struct Kept {
    data: PathBuf,
}

fn of_library(error: LibraryError) -> ValuesError {
    match error {
        LibraryError::NotFound(id) => ValuesError::UnknownTrack(id),
        LibraryError::Unreadable(why) => ValuesError::Unreadable(why),
        other => ValuesError::Failed(other.to_string()),
    }
}

fn output(error: io::Error) -> ValuesError {
    ValuesError::Output(error.kind())
}

impl Kept {
    pub fn new(data: &File) -> Self {
        Self {
            data: data.to_owned(),
        }
    }

    /// The values, if any were ever kept.
    fn store(&self) -> Result<Option<ValuesStore>, ValuesError> {
        self.data
            .join(FILE)
            .exists()
            .then(|| ValuesStore::open(&self.data))
            .transpose()
    }

    /// The times of a track that the boat made, within `times`.
    fn of_track(&self, id: &Id, times: Times) -> Result<Times, ValuesError> {
        let library = Library::open(&self.data).map_err(of_library)?;
        let tracks = library.tracks().map_err(of_library)?;
        let track = tracks
            .into_iter()
            .find(|track| &track.id == id)
            .ok_or_else(|| ValuesError::UnknownTrack(id.clone()))?;
        if !track.recorded {
            return Err(ValuesError::NotMadeByBoat(id.clone()));
        }
        // A track with no time holds none.
        let (Some(from), Some(to)) = (track.from, track.to) else {
            return Ok(Times {
                from: Some(i64::MAX),
                to: Some(i64::MIN),
            });
        };
        Ok(Times {
            from: Some(times.from.map_or(from, |t| t.max(from))),
            to: Some(times.to.map_or(to, |t| t.min(to))),
        })
    }
}

/// A value as Signal K has it; `None` for a number that is not finite.
fn json_of(value: &Value) -> Option<Json> {
    Some(match value {
        Value::Number(number) => Json::Number(serde_json::Number::from_f64(*number)?),
        Value::Position(position) => json!({
            "latitude": position.latitude_degrees(),
            "longitude": position.longitude_degrees(),
        }),
        Value::Code(code) => Json::from(code.as_ref()),
        Value::Time(millis) => Json::from(utc_text(*millis)),
    })
}

/// One Signal K delta of a moment, with an update for each source.
fn delta(moment: &Moment) -> Json {
    let time = utc_text(moment.time);
    let mut sources: Vec<&str> = moment.values.iter().map(|v| v.source.as_str()).collect();
    sources.sort_unstable();
    sources.dedup();
    let updates: Vec<Json> = sources
        .into_iter()
        .map(|source| {
            let values: Vec<Json> = moment
                .values
                .iter()
                .filter(|v| v.source.as_str() == source)
                .filter_map(|v| {
                    let mut one = Map::new();
                    one.insert("path".to_owned(), v.path.as_str().into());
                    one.insert("value".to_owned(), json_of(&v.value)?);
                    Some(Json::Object(one))
                })
                .collect();
            json!({ "$source": source, "timestamp": time, "values": values })
        })
        .collect();
    json!({ "context": "vessels.self", "updates": updates })
}

/// The number that a path had at a moment, from the selected source if it is there.
fn number(moment: &Moment, path: &str) -> Option<f64> {
    let mut found = moment.values.iter().filter(|v| v.path.as_str() == path);
    let value = found
        .clone()
        .find(|v| v.selected)
        .or_else(|| found.next())?;
    match value.value {
        Value::Number(number) => Some(number),
        _ => None,
    }
}

/// How the boat was turned at a moment, when heading, roll and pitch are all there.
fn attitude(moment: &Moment) -> Option<Attitude> {
    let heading = number(moment, "navigation.headingMagnetic").or_else(|| {
        let true_heading = number(moment, "navigation.headingTrue")?;
        Some(true_heading - number(moment, "navigation.magneticVariation")?)
    })?;
    Some(Attitude {
        heading,
        roll: number(moment, "navigation.attitude.roll")?,
        pitch: number(moment, "navigation.attitude.pitch")?,
    })
}

impl Kept {
    fn resolved(&self, times: &Times<When>) -> Result<Times, ValuesError> {
        times
            .clone()
            .try_map(crate::local_time::resolver(&self.data))
            .map_err(ValuesError::Time)
    }
}

impl KeptValues for Kept {
    fn values(&self, request: &ValuesRequest<When>) -> Result<ValuesPage, ValuesError> {
        let request = ValuesRequest {
            times: self.resolved(&request.times)?,
            paths: request.paths.clone(),
            after: request.after,
        };
        self.store()?
            .map_or_else(|| Ok(ValuesPage::default()), |store| store.page(&request))
    }

    fn export_deltas(
        &self,
        what: &Exported<When>,
        out: &mut dyn io::Write,
    ) -> Result<u64, ValuesError> {
        let times = match what {
            Exported::Times(times) => self.resolved(times)?,
            Exported::Track(id, times) => self.of_track(id, self.resolved(times)?)?,
        };
        let Some(store) = self.store()? else {
            return Ok(0);
        };
        let mut out = BufWriter::new(out);
        let mut lines = 0;
        store.each(times, &[], None, |_, moment| {
            serde_json::to_writer(&mut out, &delta(&moment))
                .map_err(|error| output(error.into()))?;
            out.write_all(b"\n").map_err(output)?;
            lines += 1;
            Ok(true)
        })?;
        out.flush().map_err(output)?;
        Ok(lines)
    }

    fn export_vtk(
        &self,
        track: &Id,
        times: Times<When>,
        out: &mut dyn io::Write,
    ) -> Result<u64, ValuesError> {
        let times = self.resolved(&times)?;
        let library = Library::open(&self.data).map_err(of_library)?;
        let points = library.track(track).map_err(of_library)?.data.segments;
        let Some(store) = self.store()? else {
            return Ok(0);
        };
        let mut out = BufWriter::new(out);
        let (mut written, mut record) = (0, Vec::new());
        for point in points.iter().flatten() {
            let Some(time) = point.time.filter(|&time| times.holds(time)) else {
                continue;
            };
            let at = Times {
                from: Some(time),
                to: Some(time),
            };
            let mut found = None;
            store.each(at, &[], None, |_, moment| {
                found = Some(moment);
                Ok(false)
            })?;
            let Some(moment) = found else {
                continue;
            };
            let (Some(speed), Some(course)) = (
                number(&moment, "navigation.speedOverGround"),
                number(&moment, "navigation.courseOverGroundTrue"),
            ) else {
                continue;
            };
            record.clear();
            let trackpoint = Trackpoint {
                millis: time,
                position: point.position,
                speed,
                course,
                attitude: attitude(&moment),
            };
            if route::vtk::write(&trackpoint, &mut record) {
                out.write_all(&record).map_err(output)?;
                written += 1;
            }
        }
        out.flush().map_err(output)?;
        Ok(written)
    }
}

#[cfg(test)]
mod tests;
