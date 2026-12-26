//! The GPX track of a track recording (SPEC-0105): its files read a line at a time, so that a
//! season takes no more memory than a day. Nothing is changed.

use std::fs::File;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use engine_api::{TrackError, TrackReport, TrackRequest, Tracks, utc_millis, utc_text};
use flate2::bufread::MultiGzDecoder;
use geodesy::Position;
use route::gpx::TrackWriter;

use crate::inputs::documents::read_folder;
use crate::recording::compress::GZ;
use crate::recording::documents::{self, DEFAULT_ID, Detail, connection_id};
use crate::recording::writer::{RECORDED, order};

/// The longest line that is read; a row is a few hundred bytes.
const MAX_LINE: u64 = 64 * 1024;

const LATITUDE: &str = "navigation.position.latitude";
const LONGITUDE: &str = "navigation.position.longitude";

/// The tracks of one data directory.
#[derive(Debug)]
pub struct Recorded {
    data: PathBuf,
}

impl Recorded {
    /// Of this data directory.
    pub fn new(data: &Path) -> Self {
        Self {
            data: data.to_owned(),
        }
    }
}

impl Tracks for Recorded {
    fn export_track(
        &self,
        request: &TrackRequest,
        out: &mut dyn Write,
    ) -> Result<TrackReport, TrackError> {
        export(&self.data, request, out)
    }
}

/// What the document of a recording says about its rows.
enum Said {
    /// A track at this interval.
    Track(Duration),
    /// A recording of everything.
    Full,
    /// There is no document.
    Nothing,
    /// What is wrong with it.
    Wrong(String),
}

fn said(data: &Path, id: &str) -> Said {
    let kept = |recording: documents::Recording| match recording.detail {
        Detail::Track { interval, .. } => Said::Track(interval),
        Detail::Candump | Detail::Nmea0183 => Said::Full,
    };
    let wrong = |why: String| Said::Wrong(format!("{}/{id}.toml: {why}", documents::DIRECTORY));
    let files = match read_folder(data, documents::DIRECTORY) {
        Ok(files) => files,
        Err(error) => return wrong(error.to_string()),
    };
    match files.get(id) {
        None if id == DEFAULT_ID => kept(documents::default_recording()),
        None => Said::Nothing,
        Some(Err(why)) => wrong(why.clone()),
        Some(Ok(text)) => match documents::read(id, text) {
            Ok(recording) => kept(recording),
            Err(problems) => wrong(problems.join(", ")),
        },
    }
}

/// The track files of a folder, oldest first, each once and without its `.gz`.
fn files(folder: &Path) -> io::Result<Vec<String>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        let plain = name.strip_suffix(GZ).unwrap_or(&name);
        if order(plain).is_some() && plain.ends_with(".csv") {
            found.push(plain.to_owned());
        }
    }
    found.sort_by_cached_key(|name| order(name));
    found.dedup();
    Ok(found)
}

/// The file as it is now: compressed if that is done, else plain. `None` when it is gone.
fn open(folder: &Path, name: &str) -> io::Result<Option<(String, Box<dyn BufRead>)>> {
    let packed = format!("{name}{GZ}");
    // The plain file is deleted only after the compressed one has its name, so one of them is there.
    for (name, gzip) in [(&packed, true), (&name.to_owned(), false), (&packed, true)] {
        match File::open(folder.join(name)) {
            Ok(file) => {
                let file = BufReader::new(file);
                let lines: Box<dyn BufRead> = if gzip {
                    Box::new(BufReader::new(MultiGzDecoder::new(file)))
                } else {
                    Box::new(file)
                };
                return Ok(Some((name.clone(), lines)));
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}

/// A complete line, `None` for one that is too long or not UTF-8.
enum Line {
    Text(String),
    Bad,
    /// No more complete lines.
    End,
}

fn line(from: &mut dyn BufRead) -> io::Result<Line> {
    let mut bytes = Vec::new();
    let mut long = false;
    loop {
        bytes.clear();
        let read = Read::take(&mut *from, MAX_LINE).read_until(b'\n', &mut bytes)?;
        if bytes.last() == Some(&b'\n') {
            break;
        }
        if read < usize::try_from(MAX_LINE).unwrap_or(usize::MAX) {
            // Still being written, or cut by a kill.
            return Ok(Line::End);
        }
        long = true;
    }
    bytes.pop();
    Ok(match String::from_utf8(bytes) {
        Ok(text) if !long => Line::Text(text),
        _ => Line::Bad,
    })
}

/// Where the columns of a file are.
struct Columns {
    count: usize,
    time: usize,
    position: Option<(usize, usize)>,
}

fn columns(header: &str) -> Option<Columns> {
    let names: Vec<&str> = header.split(',').collect();
    let at = |wanted: &str| names.iter().position(|&name| name == wanted);
    Some(Columns {
        count: names.len(),
        time: at("time")?,
        position: at(LATITUDE).zip(at(LONGITUDE)),
    })
}

/// A row: its time, and its position if that was live. `None` when it cannot be read.
fn row(columns: &Columns, text: &str) -> Option<(i64, Option<Position>)> {
    let cells: Vec<&str> = text.split(',').collect();
    if cells.len() != columns.count {
        return None;
    }
    let time = utc_millis(cells.get(columns.time)?)?;
    let (latitude, longitude) = columns.position?;
    let position = match (*cells.get(latitude)?, *cells.get(longitude)?) {
        ("", "") => None,
        (latitude, longitude) => {
            Some(Position::from_degrees(latitude.parse().ok()?, longitude.parse().ok()?).ok()?)
        }
    };
    Some((time, position))
}

/// The track that is being written.
struct Track<'a, W> {
    request: &'a TrackRequest,
    gap: i64,
    writer: TrackWriter<W>,
    /// The time of the last point.
    last: Option<i64>,
    /// A row since then had no position.
    broken: bool,
}

impl<W: Write> Track<'_, W> {
    fn take(&mut self, time: i64, position: Option<Position>) -> io::Result<()> {
        let Some(position) = position else {
            self.broken = true;
            return Ok(());
        };
        if self.request.from.is_some_and(|from| time < from)
            || self.request.to.is_some_and(|to| time > to)
        {
            return Ok(());
        }
        let new = self.broken
            || self
                .last
                .is_some_and(|last| time < last || time.saturating_sub(last) > self.gap);
        let text = utc_text(time).replace(".000Z", "Z");
        self.writer.point(position, &text, new)?;
        self.last = Some(time);
        self.broken = false;
        Ok(())
    }

    /// Takes the rows of one file and says what else it found. An error is the output's; the file's
    /// own is in what was found.
    fn file(&mut self, lines: &mut dyn BufRead) -> io::Result<FileRead> {
        let mut found = FileRead::default();
        let header = match line(lines) {
            Ok(Line::Text(header)) => header,
            // A file that has only begun.
            Ok(Line::End) => return Ok(found),
            Ok(Line::Bad) => {
                found.bad = 1;
                return Ok(found);
            }
            Err(error) => {
                found.failed = Some(error);
                return Ok(found);
            }
        };
        found.header = true;
        let Some(columns) = columns(&header) else {
            found.bad = 1;
            return Ok(found);
        };
        found.position = columns.position.is_some();
        loop {
            match line(lines) {
                // A row of a file without the columns is a row without a position.
                Ok(Line::Text(_) | Line::Bad) if !found.position => {
                    self.broken = true;
                    break;
                }
                Ok(Line::Text(text)) => match row(&columns, &text) {
                    Some((time, position)) => self.take(time, position)?,
                    None => found.bad += 1,
                },
                Ok(Line::Bad) => found.bad += 1,
                Ok(Line::End) => break,
                Err(error) => {
                    found.failed = Some(error);
                    break;
                }
            }
        }
        Ok(found)
    }
}

/// What reading one file gave besides its points.
#[derive(Default)]
struct FileRead {
    /// It has a complete first line.
    header: bool,
    position: bool,
    bad: u64,
    failed: Option<io::Error>,
}

impl FileRead {
    fn problem(&self, name: &str) -> Option<String> {
        match &self.failed {
            Some(error) => Some(format!("{name}: {error}")),
            None => (self.bad > 0).then(|| format!("{name}: {} lines cannot be read", self.bad)),
        }
    }
}

/// [`Tracks::export_track`] of a data directory.
fn export(
    data: &Path,
    request: &TrackRequest,
    out: &mut dyn Write,
) -> Result<TrackReport, TrackError> {
    let id = request.recording.as_str();
    // The id names a folder: nothing that leads elsewhere.
    if !connection_id(id) {
        return Err(TrackError::UnknownRecording);
    }
    let folder = data.join(RECORDED).join(id);
    let said = said(data, id);
    let names = match files(&folder) {
        Ok(names) => names,
        Err(error) if error.kind() == ErrorKind::NotFound && data.is_dir() => Vec::new(),
        Err(error) => return Err(TrackError::Failed(format!("{}: {error}", folder.display()))),
    };
    if names.is_empty() {
        return Err(match said {
            Said::Full => TrackError::NotATrack,
            Said::Nothing if !folder.is_dir() => TrackError::UnknownRecording,
            _ => TrackError::NoPosition(Vec::new()),
        });
    }
    let gap = match (request.gap, said) {
        (Some(gap), _) => gap,
        (None, Said::Track(interval)) => interval * 2,
        (None, Said::Wrong(why)) => return Err(TrackError::Document(why)),
        // The files are of a track that the document no longer describes.
        (None, Said::Full | Said::Nothing) => documents::default_interval() * 2,
    };
    let output = |error: io::Error| TrackError::Output(error.kind());
    let mut track = Track {
        request,
        gap: i64::try_from(gap.as_millis()).unwrap_or(i64::MAX),
        writer: TrackWriter::new(out, id),
        last: None,
        broken: false,
    };
    let mut problems = Vec::new();
    let (mut headers, mut columns) = (false, false);
    for name in names {
        match open(&folder, &name) {
            Ok(Some((name, mut lines))) => {
                let found = track.file(&mut *lines).map_err(output)?;
                headers |= found.header;
                columns |= found.position;
                problems.extend(found.problem(&name));
            }
            // Deleted since it was listed: the recording is at its limit.
            Ok(None) => {}
            Err(error) => problems.push(format!("{name}: {error}")),
        }
    }
    let points = track.writer.finish().map_err(output)?;
    match points {
        0 if headers && !columns && problems.is_empty() => Err(TrackError::NoPositionColumns),
        0 => Err(TrackError::NoPosition(problems)),
        _ => Ok(TrackReport { points, problems }),
    }
}

/// Reads bytes as a recorded file. For the fuzz target.
pub(crate) fn fuzz(bytes: &[u8]) {
    let request = TrackRequest::default();
    let mut track = Track {
        request: &request,
        gap: 20_000,
        writer: TrackWriter::new(io::sink(), "fuzz"),
        last: None,
        broken: false,
    };
    let header = format!("time,{LATITUDE},{LONGITUDE}\n");
    // Writing to nowhere does not fail.
    let _ = track.file(&mut &bytes[..]);
    let _ = track.file(&mut header.as_bytes().chain(bytes));
    crate::recording::redate::fuzz(bytes);
}

#[cfg(test)]
mod tests;
