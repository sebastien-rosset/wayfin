//! Correcting what a recording wrote before the date was known (SPEC-0156): what is kept about the
//! times written into a file, and the rewriting of it.

use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::path::Path;
use std::time::Duration;

use flate2::Compression;
use flate2::bufread::MultiGzDecoder;
use flate2::write::GzEncoder;
use ingest::record::retimed;

use crate::recording::compress::{GZ, PART, sync_folder};
use crate::recording::row;

/// A written time that is this close to the date is left (as SPEC-0153 takes a clock to be right).
const CLOSE: i64 = 2000;
/// A change of the computer's clock against the monotonic clock that is worth following.
const STEP: i64 = 1000;

fn millis(time: Duration) -> i64 {
    i64::try_from(time.as_millis()).unwrap_or(i64::MAX)
}

/// Lines of a file, one after the other, whose times are off by the same.
#[derive(Debug, Clone)]
struct Span {
    /// The number of its first line, from 0; a header is a line.
    first: u64,
    /// What the written time was ahead of the monotonic clock.
    offset: i64,
    /// The first time written, in milliseconds since 1970.
    start: u64,
}

impl Span {
    /// How far its lines are to be moved, when the date is `ahead` of the monotonic clock.
    fn shift(&self, ahead: i64) -> i64 {
        let shift = ahead.saturating_sub(self.offset);
        if shift.saturating_abs() > CLOSE {
            shift
        } else {
            0
        }
    }
}

/// The times that were written into a file.
#[derive(Debug, Clone, Default)]
pub struct Stamps {
    spans: Vec<Span>,
    /// A bit for each line: whether the time in it is a device's own.
    theirs: Vec<u64>,
}

impl Stamps {
    /// Takes that line `number` was written with the time `wall` since 1970, for what was received
    /// at `at` on the monotonic clock.
    pub fn note(&mut self, number: u64, wall: Duration, at: Duration) {
        let offset = millis(wall).saturating_sub(millis(at));
        let wall = u64::try_from(millis(wall)).unwrap_or_default();
        let same = self
            .spans
            .last()
            .is_some_and(|span| span.offset.abs_diff(offset) <= STEP.unsigned_abs());
        if !same {
            self.spans.push(Span {
                first: number,
                offset,
                start: wall,
            });
        }
    }

    /// Takes that line `number` has a time of its own, which is left.
    pub fn leave(&mut self, number: u64) {
        let Ok(word) = usize::try_from(number / 64) else {
            return;
        };
        if self.theirs.len() <= word {
            self.theirs.resize(word + 1, 0);
        }
        if let Some(bits) = self.theirs.get_mut(word) {
            *bits |= 1 << (number % 64);
        }
    }

    fn left(&self, number: u64) -> bool {
        usize::try_from(number / 64)
            .ok()
            .and_then(|word| self.theirs.get(word))
            .is_some_and(|bits| bits & (1 << (number % 64)) != 0)
    }

    /// Whether any line is to be moved.
    pub fn wrong(&self, ahead: i64) -> bool {
        self.spans.iter().any(|span| span.shift(ahead) != 0)
    }

    /// The right time of the first line, which names the file.
    pub fn start(&self, ahead: i64) -> Option<Duration> {
        let span = self.spans.first()?;
        let start = span.start.saturating_add_signed(span.shift(ahead));
        Some(Duration::from_millis(start))
    }

    /// Copies the lines of a file with the extension `extension`, each with its right time.
    fn copy(
        &self,
        ahead: i64,
        extension: &str,
        from: &mut dyn BufRead,
        to: &mut dyn Write,
    ) -> io::Result<()> {
        let mut spans = self.spans.iter().peekable();
        let mut current = None;
        let mut line = Vec::new();
        for number in 0.. {
            line.clear();
            if from.read_until(b'\n', &mut line)? == 0 {
                break;
            }
            while let Some(span) = spans.next_if(|span| span.first <= number) {
                current = Some(span);
            }
            let ended = line.pop_if(|&mut b| b == b'\n').is_some();
            let moved = current.and_then(|span| {
                let shift = span.shift(ahead);
                match extension {
                    _ if shift == 0 || self.left(number) => None,
                    "csv" => std::str::from_utf8(&line)
                        .ok()
                        .and_then(|text| row::retimed(text, shift))
                        .map(String::into_bytes),
                    _ => retimed(&line, shift),
                }
            });
            to.write_all(moved.as_deref().unwrap_or(&line))?;
            if ended {
                to.write_all(b"\n")?;
            }
        }
        Ok(())
    }

    /// Replaces the file `name` of `folder`, plain or compressed, with one that has the right
    /// times, and says how large that is. The text goes to a `.part` file, which is on the disk
    /// before it takes the place of the other.
    ///
    /// # Errors
    ///
    /// When it cannot be read or written; the file is then kept as it was.
    pub fn rewrite(&self, ahead: i64, folder: &Path, name: &str) -> io::Result<u64> {
        let path = folder.join(name);
        let part = folder.join(format!("{name}{PART}"));
        let size = self.write_part(ahead, &path, name, &part).and_then(|size| {
            std::fs::rename(&part, &path)?;
            Ok(size)
        });
        match size {
            Ok(_) => sync_folder(folder),
            // Nothing to add to the failure that is returned.
            Err(_) => {
                let _ = std::fs::remove_file(part);
            }
        }
        size
    }

    fn write_part(&self, ahead: i64, path: &Path, name: &str, part: &Path) -> io::Result<u64> {
        let plain = name.strip_suffix(GZ);
        let extension = plain.unwrap_or(name).rsplit('.').next().unwrap_or_default();
        let input = BufReader::new(File::open(path)?);
        let mut input: Box<dyn Read> = Box::new(input);
        if plain.is_some() {
            input = Box::new(MultiGzDecoder::new(BufReader::new(input)));
        }
        let mut input = BufReader::new(input);
        let output = BufWriter::new(File::create(part)?);
        let output = if plain.is_some() {
            let mut packed = GzEncoder::new(output, Compression::default());
            self.copy(ahead, extension, &mut input, &mut packed)?;
            packed.finish()?
        } else {
            let mut output = output;
            self.copy(ahead, extension, &mut input, &mut output)?;
            output
        };
        let file = output
            .into_inner()
            .map_err(io::IntoInnerError::into_error)?;
        file.sync_all()?;
        Ok(file.metadata()?.len())
    }
}

/// Corrects bytes as a recorded file of each form. For the fuzz target.
pub(crate) fn fuzz(bytes: &[u8]) {
    let mut stamps = Stamps::default();
    stamps.note(0, Duration::ZERO, Duration::ZERO);
    let ahead = bytes
        .first_chunk()
        .map_or(0, |&first| i64::from_le_bytes(first));
    for extension in ["csv", "log", "nmea"] {
        // Writing to nowhere does not fail.
        let _ = stamps.copy(ahead, extension, &mut &bytes[..], &mut io::sink());
    }
}
