//! The files of the recordings (SPEC-0095, criteria 7 to 10): `recorded/<id>/<UTC start>.<ext>`. A new
//! file after each segment, the oldest deleted at the limit, and nothing but its own files touched.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::recording::compress::Compressor;
use crate::recording::documents::{Detail, Recording};
use crate::report::date_and_time;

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
}

/// The time of a file's name and its number among those of the same second; `None` for a file that
/// this did not make.
fn order(name: &str) -> Option<(String, u32)> {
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
    let text = date_and_time(millis).replace(['-', ':'], "");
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
    fn start(&mut self, wall: Duration, at: Duration, header: Option<&str>) -> io::Result<Open> {
        std::fs::create_dir_all(&self.folder)?;
        if self.closed.is_none() {
            self.closed = Some(scan(&self.folder)?);
        }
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
            match OpenOptions::new().write(true).create_new(true).open(path) {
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
            held: 0,
        };
        if let Some(header) = header {
            writeln!(open.file, "{header}")?;
            open.size += header.len() as u64 + 1;
        }
        Ok(open)
    }

    fn close(&mut self) -> io::Result<()> {
        self.flush()?;
        let Some(open) = self.open.take() else {
            return Ok(());
        };
        if let Some(closed) = &mut self.closed {
            closed.push((open.name, open.size));
        }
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
        open.file.write_all(line)?;
        open.file.write_all(b"\n")?;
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

/// Writes the files of every recording.
#[derive(Debug)]
pub struct Writer {
    recorded: PathBuf,
    tracks: BTreeMap<String, Track>,
    lost: u64,
    problems: Vec<String>,
    compressor: Option<Compressor>,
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
                Detail::Summary { .. } => "csv",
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
                });
            if track.extension != extension {
                let _ = track.close();
                track.extension = extension;
            }
            track.segment = recording.segment;
            track.limit = recording.limit;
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
        let Some(track) = self.tracks.get_mut(id) else {
            return;
        };
        track.last = at;
        if track.retry.is_some_and(|retry| at < retry) {
            self.lost += 1;
            return;
        }
        if let Err(error) = track.write(wall, at, line, header) {
            // The line itself, unless it is among those held.
            let held = track.open.as_ref().map_or(0, |open| open.held);
            self.lost += u64::from(held == 0);
            self.failed(id, &error, at);
        }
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

    /// Takes what was compressed and gives the compressor its next file.
    pub fn tend(&mut self) {}

    /// Whether a file is being compressed.
    pub fn compressing(&self) -> bool {
        false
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
