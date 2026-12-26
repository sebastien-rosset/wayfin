//! The files of the recordings (SPEC-0095, criteria 7 to 10): `recorded/<id>/<UTC start>.<ext>`. A new
//! file after each segment, the oldest deleted at the limit, and nothing but its own files touched.
//! Closed files are compressed, one at a time, on another thread (SPEC-0102).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::TryRecvError;
use std::time::Duration;

use crate::recording::compress::{Compressor, GZ, Job, tidy};
use crate::recording::documents::{Detail, Recording};
use crate::recording::redate::Stamps;
use engine_api::utc_text;

/// The folder of what was recorded, in the data directory.
pub const RECORDED: &str = "recorded";

/// How long a recording that failed waits before it tries again.
const RETRY: Duration = Duration::from_secs(5);

/// One file is at most this part of the limit, so that deleting the oldest keeps most of it.
const PARTS: u64 = 8;

/// The file that is being written.
#[derive(Debug)]
struct Open {
    file: BufWriter<File>,
    name: String,
    /// When it was started, on the clock that never steps.
    started: Duration,
    size: u64,
    header: Option<String>,
    /// How many lines it has.
    lines: u64,
    /// The times written into it, while the date may show them to be wrong.
    stamps: Stamps,
    /// Lines written that the operating system does not have yet.
    held: u64,
}

/// The state of one recording.
#[derive(Debug)]
struct Track {
    folder: PathBuf,
    extension: &'static str,
    segment: Duration,
    limit: u64,
    open: Option<Open>,
    /// The closed files, oldest first, with their sizes; read from the folder when first needed.
    closed: Option<Vec<(String, u64)>>,
    /// Not before this, after a failure.
    retry: Option<Duration>,
    /// Whether the failure was said; until a flush succeeds.
    failing: bool,
    /// The time of the last line, on the clock that never steps.
    last: Duration,
    /// Whether closed files are compressed.
    compress: bool,
    /// The file that is being compressed.
    packing: Option<String>,
    /// A compression failed; until the next file closes.
    stopped: bool,
    /// The last file that could not be compressed; those after it go first, so that it holds up
    /// none. The failure is said once, until this file succeeds or is gone.
    bad: Option<String>,
    /// The files of this run that are closed, with the times in them, until they are corrected.
    run: Option<Vec<(String, Stamps)>>,
    /// Whether a failed correction was said.
    uncorrected: bool,
}

/// The time of a file's name and its number among those of the same second; `None` for a file that
/// this did not make.
pub(crate) fn order(name: &str) -> Option<(String, u32)> {
    let name = name.strip_suffix(GZ).unwrap_or(name);
    let (stem, extension) = name.rsplit_once('.')?;
    if !matches!(extension, "log" | "nmea" | "csv") {
        return None;
    }
    let (time, number) = match stem.split_once('-') {
        Some((time, number)) => (time, number.parse().ok()?),
        None => (stem, 1),
    };
    let shape = time.len() == 16
        && time.bytes().enumerate().all(|(at, b)| match at {
            8 => b == b'T',
            15 => b == b'Z',
            _ => b.is_ascii_digit(),
        });
    shape.then(|| (time.to_owned(), number))
}

/// `yyyymmddThhmmssZ`.
fn stamp(wall: Duration) -> String {
    let millis = i64::try_from(wall.as_secs())
        .ok()
        .and_then(|s| s.checked_mul(1000))
        .unwrap_or_default();
    let text = utc_text(millis).replace(['-', ':'], "");
    let whole = text.split('.').next().unwrap_or_default();
    format!("{whole}Z")
}

/// The files of the folder that this made, oldest first.
fn scan(folder: &Path) -> io::Result<Vec<(String, u64)>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if order(&name).is_some() && entry.file_type()?.is_file() {
            found.push((name, entry.metadata()?.len()));
        }
    }
    found.sort_by_cached_key(|(name, _)| order(name));
    Ok(found)
}

impl Track {
    /// Reads the closed files from the folder, if that is not done, and removes what a kill left.
    fn load(&mut self) -> io::Result<()> {
        if self.closed.is_none() {
            // What is being compressed now is not left over.
            if self.packing.is_none() {
                tidy(&self.folder)?;
            }
            self.closed = Some(scan(&self.folder)?);
        }
        Ok(())
    }

    fn start(&mut self, wall: Duration, at: Duration, header: Option<&str>) -> io::Result<Open> {
        std::fs::create_dir_all(&self.folder)?;
        self.load()?;
        // Files are ordered by name, so none is named earlier than the newest there is: a clock
        // that went back (no clock battery) would otherwise make the newest data the first to go.
        let newest = self
            .closed
            .as_ref()
            .and_then(|closed| order(&closed.last()?.0));
        let mut time = stamp(wall);
        let mut number = 1u32;
        if let Some((latest, taken)) = newest
            && time < latest
        {
            time = latest;
            number = taken.saturating_add(1);
        }
        let first = number;
        let (file, name) = loop {
            let name = match number {
                1 => format!("{time}.{}", self.extension),
                n => format!("{time}-{n}.{}", self.extension),
            };
            let path = self.folder.join(&name);
            // A compressed file has its name too.
            let created = if self.folder.join(format!("{name}{GZ}")).exists() {
                Err(ErrorKind::AlreadyExists.into())
            } else {
                OpenOptions::new().write(true).create_new(true).open(path)
            };
            match created {
                Ok(file) => break (file, name),
                Err(error) if error.kind() == ErrorKind::AlreadyExists && number - first < 1000 => {
                    number += 1;
                }
                Err(error) => return Err(error),
            }
        };
        let mut open = Open {
            file: BufWriter::new(file),
            name,
            started: at,
            size: 0,
            header: header.map(str::to_owned),
            lines: 0,
            stamps: Stamps::default(),
            held: 0,
        };
        if let Some(header) = header {
            writeln!(open.file, "{header}")?;
            open.size += header.len() as u64 + 1;
            open.lines += 1;
        }
        Ok(open)
    }

    fn close(&mut self) -> io::Result<()> {
        self.flush()?;
        let Some(open) = self.open.take() else {
            return Ok(());
        };
        if let Some(run) = &mut self.run {
            run.push((open.name.clone(), open.stamps));
        }
        if let Some(closed) = &mut self.closed {
            closed.push((open.name, open.size));
        }
        self.stopped = false;
        Ok(())
    }

    /// Hands what is held to the operating system.
    fn flush(&mut self) -> io::Result<()> {
        if let Some(open) = &mut self.open
            && open.held > 0
        {
            open.file.flush()?;
            open.held = 0;
            self.failing = false;
            self.retry = None;
        }
        Ok(())
    }

    fn write(
        &mut self,
        wall: Duration,
        at: Duration,
        line: &[u8],
        header: Option<&str>,
        theirs: bool,
    ) -> io::Result<()> {
        let part = self.limit / PARTS;
        let over = self.open.as_ref().is_some_and(|open| {
            at.saturating_sub(open.started) >= self.segment
                || open.size + line.len() as u64 >= part
                || open.header.as_deref() != header
        });
        if over {
            self.close()?;
        }
        let mut open = match self.open.take() {
            Some(open) => open,
            None => self.start(wall, at, header)?,
        };
        if let Err(error) = open
            .file
            .write_all(line)
            .and_then(|()| open.file.write_all(b"\n"))
        {
            // What did reach it is corrected with the rest.
            if let Some(run) = &mut self.run {
                run.push((open.name, open.stamps));
            }
            return Err(error);
        }
        if self.run.is_some() {
            open.stamps.note(open.lines, wall, at);
            if theirs {
                open.stamps.leave(open.lines);
            }
        }
        open.lines += 1;
        open.size += line.len() as u64 + 1;
        open.held += 1;
        let size = open.size;
        self.open = Some(open);
        self.trim(size)
    }

    /// Deletes the oldest closed files while all of them take more than the limit.
    fn trim(&mut self, current: u64) -> io::Result<()> {
        let Some(closed) = &mut self.closed else {
            return Ok(());
        };
        let mut total = closed.iter().map(|(_, size)| size).sum::<u64>() + current;
        while total > self.limit && !closed.is_empty() {
            let (name, size) = closed.remove(0);
            // Compressed already, and the result not yet taken: it counts at its new size.
            let packed = format!("{name}{GZ}");
            if !name.ends_with(GZ)
                && let Ok(found) = std::fs::metadata(self.folder.join(&packed))
                && found.is_file()
            {
                total = total - size + found.len();
                closed.insert(0, (packed, found.len()));
                continue;
            }
            match std::fs::remove_file(self.folder.join(name)) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
                _ => total -= size,
            }
        }
        Ok(())
    }

    /// Forgets the file after a failure; the next is a new one. Says how many held lines are lost.
    fn fail(&mut self, at: Duration) -> u64 {
        let held = self.open.take().map_or(0, |open| {
            if let Some(run) = &mut self.run {
                run.push((open.name, open.stamps));
            }
            // Without what it still holds, which would be written when it is dropped.
            let (file, _) = open.file.into_parts();
            drop(file);
            open.held
        });
        self.closed = None;
        self.retry = Some(at + RETRY);
        held
    }
}

impl Track {
    /// Gives each closed file of this run that has wrong times its right name, at once, and says
    /// which are to be rewritten.
    fn rename_wrong(&mut self, ahead: i64) -> (Vec<(String, Stamps)>, Option<io::Error>) {
        let run = self.run.take().unwrap_or_default();
        let (mut renamed, mut failed) = (Vec::new(), None);
        if !run.iter().any(|(_, stamps)| stamps.wrong(ahead)) {
            return (renamed, failed);
        }
        if let Err(error) = self.load() {
            return (renamed, Some(error));
        }
        let Some(closed) = &mut self.closed else {
            return (renamed, failed);
        };
        // No name goes before what an earlier run left: the oldest name is the first deleted.
        let floor = closed
            .iter()
            .filter(|(found, _)| {
                let plain = found.strip_suffix(GZ).unwrap_or(found);
                !run.iter().any(|(name, _)| name == plain)
            })
            .filter_map(|(found, _)| order(found))
            .max();
        for (name, stamps) in run {
            let packed = format!("{name}{GZ}");
            // Gone: the limit or the crew took it.
            let Some(at) = closed
                .iter()
                .position(|(found, _)| *found == name || *found == packed)
            else {
                continue;
            };
            let old = closed[at].0.clone();
            let new = stamps.start(ahead).and_then(|start| {
                let suffix = if old == packed { GZ } else { "" };
                let mut time = stamp(start);
                let mut first = 1;
                if let Some((latest, taken)) = &floor
                    && time <= *latest
                {
                    time.clone_from(latest);
                    first = taken.saturating_add(1);
                }
                // A name of the right time stays.
                if order(&old).is_some_and(|(held, number)| held == time && number >= first) {
                    return None;
                }
                free_name(&self.folder, &time, first, extension_of(&name), &old)
                    .map(|new| format!("{new}{suffix}"))
            });
            let new = match new {
                Some(new) => {
                    match std::fs::rename(self.folder.join(&old), self.folder.join(&new)) {
                        Ok(()) => new,
                        Err(error) => {
                            failed = Some(error);
                            old
                        }
                    }
                }
                None => old,
            };
            closed[at].0.clone_from(&new);
            if stamps.wrong(ahead) {
                renamed.push((new, stamps));
            }
        }
        closed.sort_by_cached_key(|(name, _)| order(name));
        (renamed, failed)
    }
}

impl Track {
    /// Takes what became of a correction, and says what is to be told.
    fn corrected(&mut self, job: &Job, result: io::Result<u64>) -> Option<String> {
        let found = self
            .closed
            .as_mut()
            .map(|closed| closed.iter_mut().find(|(name, _)| *name == job.name));
        match result {
            Ok(size) => match found {
                Some(Some(file)) => file.1 = size,
                // The limit took it meanwhile.
                Some(None) => {
                    let _ = std::fs::remove_file(job.folder.join(&job.name));
                }
                // Not read yet: the next reading finds it.
                None => {}
            },
            // Gone before it was read.
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) if !self.uncorrected => {
                self.uncorrected = true;
                return Some(format!("recording {}: not corrected: {error}", job.id));
            }
            Err(_) => {}
        }
        None
    }
}

/// The extension of a plain file name.
fn extension_of(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or_default()
}

/// The first name of this time, from the number `first`, that no file but `own` has, plain or
/// compressed.
fn free_name(folder: &Path, time: &str, first: u32, extension: &str, own: &str) -> Option<String> {
    (first..=first.saturating_add(1000))
        .map(|number| match number {
            1 => format!("{time}.{extension}"),
            n => format!("{time}-{n}.{extension}"),
        })
        .find(|name| {
            [name.clone(), format!("{name}{GZ}")]
                .iter()
                .all(|taken| taken == own || !folder.join(taken).exists())
        })
}

/// What is known about the date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Correction {
    /// Not known: what is written may turn out to be wrong.
    Unknown,
    /// The date is this far ahead of the monotonic clock, and the files are still to be looked at.
    Waiting(i64),
    /// They were.
    Done,
}

/// Writes the files of every recording.
#[derive(Debug)]
pub struct Writer {
    recorded: PathBuf,
    tracks: BTreeMap<String, Track>,
    lost: u64,
    problems: Vec<String>,
    compressor: Option<Compressor>,
    /// Whether it has a file.
    busy: bool,
    correction: Correction,
    /// Files to be rewritten with their right times.
    wrong: VecDeque<Job>,
    /// Whether the file it has is one of those.
    correcting: bool,
}

impl Writer {
    /// A writer for the data directory.
    pub fn new(data: &Path) -> Self {
        Self {
            recorded: data.join(RECORDED),
            tracks: BTreeMap::new(),
            lost: 0,
            problems: Vec::new(),
            compressor: None,
            busy: false,
            correction: Correction::Unknown,
            wrong: VecDeque::new(),
            correcting: false,
        }
    }

    /// Makes these the recordings. A file goes on while its recording keeps the same form.
    pub fn configure(&mut self, recordings: &[Recording]) {
        let wanted: BTreeSet<&str> = recordings
            .iter()
            .filter(|r| r.enabled)
            .map(|r| r.id.as_str())
            .collect();
        self.tracks.retain(|id, track| {
            let keep = wanted.contains(id.as_str());
            if !keep {
                let _ = track.close();
            }
            keep
        });
        for recording in recordings.iter().filter(|r| r.enabled) {
            let extension = match recording.detail {
                Detail::Candump => "log",
                Detail::Nmea0183 => "nmea",
                Detail::Track { .. } => "csv",
            };
            let track = self
                .tracks
                .entry(recording.id.clone())
                .or_insert_with(|| Track {
                    folder: self.recorded.join(&recording.id),
                    extension,
                    segment: recording.segment,
                    limit: recording.limit,
                    open: None,
                    closed: None,
                    retry: None,
                    failing: false,
                    last: Duration::ZERO,
                    compress: recording.compress,
                    packing: None,
                    stopped: false,
                    bad: None,
                    run: (self.correction != Correction::Done).then(Vec::new),
                    uncorrected: false,
                });
            if track.extension != extension {
                let _ = track.close();
                track.extension = extension;
            }
            track.segment = recording.segment;
            track.limit = recording.limit;
            track.compress = recording.compress;
        }
    }

    /// Writes one line of a recording, at `wall` since 1970 and `at` on a clock that never steps. A
    /// new file starts with `header`.
    pub fn write(
        &mut self,
        id: &str,
        wall: Duration,
        at: Duration,
        line: &[u8],
        header: Option<&str>,
    ) {
        self.put(id, wall, at, line, header, false);
    }

    /// Writes a line that says a time of its own (a tag block of a device), which is never
    /// corrected.
    pub fn write_theirs(&mut self, id: &str, wall: Duration, at: Duration, line: &[u8]) {
        self.put(id, wall, at, line, None, true);
    }

    fn put(
        &mut self,
        id: &str,
        wall: Duration,
        at: Duration,
        line: &[u8],
        header: Option<&str>,
        theirs: bool,
    ) {
        let Some(track) = self.tracks.get_mut(id) else {
            return;
        };
        track.last = at;
        if track.retry.is_some_and(|retry| at < retry) {
            self.lost += 1;
            return;
        }
        if let Err(error) = track.write(wall, at, line, header, theirs) {
            // The line itself, unless it is among those held.
            let held = track.open.as_ref().map_or(0, |open| open.held);
            self.lost += u64::from(held == 0);
            self.failed(id, &error, at);
        }
    }

    /// Takes that the date is `truth`, since 1970, at `at` on the clock that never steps. The first
    /// time, what this run wrote with another time is corrected (SPEC-0156).
    pub fn redate(&mut self, truth: Duration, at: Duration) {
        if self.correction != Correction::Unknown {
            return;
        }
        let millis = |time: Duration| i64::try_from(time.as_millis()).unwrap_or(i64::MAX);
        self.correction = Correction::Waiting(millis(truth).saturating_sub(millis(at)));
        self.tend();
    }

    /// Whether files are still to be corrected.
    pub fn redating(&self) -> bool {
        matches!(self.correction, Correction::Waiting(_))
            || !self.wrong.is_empty()
            || self.correcting
    }

    /// Closes the files, names those of this run that have wrong times rightly, and lines them up
    /// to be rewritten. Later lines go to new files.
    fn correct(&mut self, ahead: i64) {
        self.correction = Correction::Done;
        let ids: Vec<String> = self.tracks.keys().cloned().collect();
        for id in ids {
            let Some(track) = self.tracks.get_mut(&id) else {
                continue;
            };
            let wrong = track.open.as_ref().is_some_and(|o| o.stamps.wrong(ahead))
                || track
                    .run
                    .iter()
                    .flatten()
                    .any(|(_, stamps)| stamps.wrong(ahead));
            if !wrong {
                track.run = None;
                continue;
            }
            let last = track.last;
            if let Err(error) = track.close() {
                self.failed(&id, &error, last);
            }
            let Some(track) = self.tracks.get_mut(&id) else {
                continue;
            };
            let (renamed, failed) = track.rename_wrong(ahead);
            if let Some(error) = failed {
                track.uncorrected = true;
                self.problems
                    .push(format!("recording {id}: not corrected: {error}"));
            }
            self.wrong
                .extend(renamed.into_iter().map(|(name, stamps)| Job {
                    id: id.clone(),
                    folder: track.folder.clone(),
                    name,
                    correct: Some((stamps, ahead)),
                }));
        }
    }

    /// Gives the other thread a job; `false` if it cannot take it now.
    fn give(&mut self, job: Job) -> bool {
        if self.compressor.is_none() {
            // Without a thread the files stay as they are, and it is tried again.
            self.compressor = Compressor::start().ok();
        }
        let (id, name, correct) = (job.id.clone(), job.name.clone(), job.correct.is_some());
        let given = self
            .compressor
            .as_ref()
            .is_some_and(|c| c.jobs.try_send(job).is_ok());
        if given {
            if let Some(track) = self.tracks.get_mut(&id) {
                track.packing = Some(name);
            }
            self.busy = true;
            self.correcting = correct;
        }
        given
    }

    /// Hands what is held to the operating system.
    pub fn flush(&mut self) {
        let failed: Vec<(String, io::Error, Duration)> = self
            .tracks
            .iter_mut()
            .filter_map(|(id, track)| Some((id.clone(), track.flush().err()?, track.last)))
            .collect();
        for (id, error, at) in failed {
            self.failed(&id, &error, at);
        }
    }

    fn failed(&mut self, id: &str, error: &io::Error, at: Duration) {
        let Some(track) = self.tracks.get_mut(id) else {
            return;
        };
        if !track.failing {
            self.problems
                .push(format!("recording {id}: not written: {error}"));
            track.failing = true;
        }
        self.lost += track.fail(at);
    }

    /// Takes what was done and gives the other thread its next file: one to correct, else the
    /// oldest plain one of a recording that compresses. Never waits.
    pub fn tend(&mut self) {
        self.take_compressed();
        if self.compressing() {
            return;
        }
        if let Correction::Waiting(ahead) = self.correction {
            self.correct(ahead);
        }
        if let Some(job) = self.wrong.pop_front() {
            let again = Job {
                id: job.id.clone(),
                folder: job.folder.clone(),
                name: job.name.clone(),
                correct: job.correct.clone(),
            };
            // Also of a recording that was turned off since: what it wrote is still there.
            if !self.give(job) {
                self.wrong.push_front(again);
            }
            return;
        }
        let next = self.tracks.iter_mut().find_map(|(id, track)| {
            // A folder that cannot be read is said when a line is written to it.
            if track.retry.is_none() {
                let _ = track.load();
            }
            if !track.compress || track.stopped {
                return None;
            }
            let closed = track.closed.as_ref()?;
            if track
                .bad
                .as_ref()
                .is_some_and(|bad| !closed.iter().any(|(name, _)| name == bad))
            {
                track.bad = None;
            }
            let after = track.bad.as_deref().and_then(order);
            let mut plain = closed.iter().filter(|(name, _)| !name.ends_with(GZ));
            let (name, _) = plain
                .clone()
                .find(|(name, _)| order(name) > after)
                .or_else(|| plain.next())?;
            Some(Job {
                id: id.clone(),
                folder: track.folder.clone(),
                name: name.clone(),
                correct: None,
            })
        });
        if let Some(job) = next {
            self.give(job);
        }
    }

    fn take_compressed(&mut self) {
        let Some(compressor) = &self.compressor else {
            return;
        };
        let done = match compressor.done.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                self.compressor = None;
                self.busy = false;
                self.correcting = false;
                self.tracks.values_mut().for_each(|t| t.packing = None);
                return;
            }
        };
        self.busy = false;
        self.correcting = false;
        let Some(track) = self.tracks.get_mut(&done.job.id) else {
            return;
        };
        track.packing = None;
        if done.job.correct.is_some() {
            if let Some(problem) = track.corrected(&done.job, done.result) {
                self.problems.push(problem);
            }
            return;
        }
        match done.result {
            Ok(size) => {
                if track.bad.as_ref() == Some(&done.job.name) {
                    track.bad = None;
                }
                // Not read yet: the next reading finds it.
                let Some(closed) = &mut track.closed else {
                    return;
                };
                let packed = format!("{}{GZ}", done.job.name);
                if let Some(at) = closed.iter().position(|(name, _)| *name == done.job.name) {
                    closed[at] = (packed, size);
                } else if !closed.iter().any(|(name, _)| *name == packed) {
                    // The limit took it meanwhile.
                    let _ = std::fs::remove_file(done.job.folder.join(packed));
                }
            }
            // Gone before it was read: the crew or the limit took it.
            Err(error) if error.kind() == ErrorKind::NotFound => {
                if let Some(closed) = &mut track.closed {
                    closed.retain(|(name, _)| *name != done.job.name);
                }
            }
            Err(error) => {
                track.stopped = true;
                if track.bad.is_none() {
                    self.problems.push(format!(
                        "recording {}: not compressed: {error}",
                        done.job.id
                    ));
                }
                track.bad = Some(done.job.name);
            }
        }
    }

    /// Whether a file is being compressed.
    pub fn compressing(&self) -> bool {
        self.busy
    }

    /// Lines that could not be written.
    pub fn lost(&self) -> u64 {
        self.lost
    }

    /// What went wrong since the last call, each recording once until it writes again.
    pub fn take_problems(&mut self) -> Vec<String> {
        std::mem::take(&mut self.problems)
    }
}

#[cfg(test)]
mod tests;
