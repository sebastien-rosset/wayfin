//! A log file endpoint: replay at a speed ratio, read as it is replayed (SPEC-0021 criteria 9 and 16).
//! A gzip log is read as its plain text (SPEC-0102).

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Chain, Cursor, Read};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use flate2::bufread::MultiGzDecoder;
use ingest::stream::replay::{BinaryLog, Pacer, Speed, Timeline, due};

use crate::clock::{RunClock, Time};
use crate::connection::{Endpoint, Kind, READ_TIMEOUT};

/// What follows each line, so that the framer sees it as a port would have given it.
const LINE_END: &[u8] = b"\r\n";

/// The read buffer (SPEC-0021, Decision 10).
const BUFFER_LEN: usize = 8 * 1024;

/// The bytes of a line held to place it, and so the most of it that is looked at for a time; the rest of
/// a longer line is passed on as it is read (SPEC-0021, Decision 10).
const HEAD_LEN: usize = 1024;

/// The first two bytes of a gzip file.
const GZIP: [u8; 2] = [0x1f, 0x8b];

/// The bytes of a log: what was read to tell its form, then the rest.
type Whole<R> = Chain<Cursor<Vec<u8>>, R>;

/// The text of a log, which may be gzip.
#[derive(Debug)]
pub enum Text<R: Read> {
    /// As it is.
    Plain(Whole<R>),
    /// Unpacked as it is read; several members are one text.
    Gzip(Box<MultiGzDecoder<BufReader<Whole<R>>>>),
}

impl<R: Read> Text<R> {
    /// The text in `input`, known to be gzip by its first two bytes.
    fn of(mut input: R) -> io::Result<Self> {
        let mut head = Vec::new();
        input
            .by_ref()
            .take(GZIP.len() as u64)
            .read_to_end(&mut head)?;
        let gzip = head == GZIP;
        let whole = Cursor::new(head).chain(input);
        Ok(if gzip {
            Self::Gzip(Box::new(MultiGzDecoder::new(BufReader::new(whole))))
        } else {
            Self::Plain(whole)
        })
    }
}

impl<R: Read> Read for Text<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(input) => input.read(buf),
            Self::Gzip(input) => input.read(buf),
        }
    }
}

/// Replays the log at `path`.
#[derive(Debug, Clone)]
pub struct LogFile {
    path: PathBuf,
    speed: Speed,
    default_gap: Duration,
    /// The file holds binary frames and not lines (SPEC-0116).
    binary: bool,
    /// The clock the lines are due by; real time from the opening without one.
    clock: Option<Arc<RunClock>>,
}

impl LogFile {
    /// A replay of `path` at `speed`; lines with no time are `default_gap` apart.
    pub fn new(path: impl Into<PathBuf>, speed: Speed, default_gap: Duration) -> Self {
        Self {
            path: path.into(),
            speed,
            default_gap,
            binary: false,
            clock: None,
        }
    }

    /// The same replay of a file of Actisense binary frames or `.ebl` records: the bytes are handed
    /// out unchanged, each frame when its time is due (SPEC-0116).
    #[must_use]
    pub fn binary(mut self) -> Self {
        self.binary = true;
        self
    }

    /// The same replay with lines due by `clock`, and none read while it stands (SPEC-0238).
    #[must_use]
    pub fn on(mut self, clock: Arc<RunClock>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// The replay of `input`, which stands for the content of the file.
    ///
    /// # Errors
    ///
    /// When the speed is none, or the start of `input` cannot be read.
    pub fn reader<R: Read>(&self, input: R) -> io::Result<LogReader<Text<R>>> {
        let speed = self
            .speed
            .check()
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, format!("{error:?}")))?;
        let text = Text::of(input)?;
        let mut reader = LogReader::new(text, self.default_gap, speed);
        reader.binary = self.binary.then(BinaryLog::new);
        if let Some(clock) = &self.clock {
            reader.started = clock.elapsed();
            reader.time = Time::Run(Arc::clone(clock));
        }
        Ok(reader)
    }
}

/// How far a piece of a line went.
enum Piece {
    /// The line goes on: the room or the buffer ran out first.
    More,
    /// The line ended at a `CR` or `LF`, which is consumed.
    Ended,
    /// There is nothing more to read.
    Eof,
}

/// The start of a line, held until it is due.
#[derive(Debug)]
struct Held {
    bytes: Vec<u8>,
    /// These are a line, which gets its end back; a piece of a binary log is passed on as it is.
    line: bool,
    /// The line ended within these bytes (or at the end of the file).
    ended: bool,
    /// When it is due, counted from the start of the replay.
    due: Duration,
}

/// The lines of a log, released when they are due. Only the buffer and the start of one line are held.
#[derive(Debug)]
pub struct LogReader<R: Read = Text<File>> {
    input: BufReader<R>,
    /// Places the frames of a binary log.
    timeline: Timeline,
    /// Places the lines of a log of lines.
    pacer: Pacer,
    /// Lines the pacer has placed that are not yet read.
    placed: VecDeque<(Duration, Vec<u8>)>,
    /// The pacer has been told that no more lines come.
    finished: bool,
    /// The last line given to the pacer is the start of a longer one, the rest of it unread.
    long: bool,
    speed: Speed,
    /// What lines are due by, and what it showed when the replay started.
    time: Time,
    started: Duration,
    /// The line that was read and is not yet due.
    held: Option<Held>,
    /// Bytes ready to hand out, with the line end that follows them.
    pending: VecDeque<u8>,
    /// A line was started and its end has not been reached: the next bytes are its continuation.
    inside_line: bool,
    /// The end of the file was reached.
    done: bool,
    /// Cuts a binary log after each frame; a log of lines has none.
    binary: Option<BinaryLog>,
}

impl<R: Read> LogReader<R> {
    /// A reader of the log in `input`, whose lines with no time are `default_gap` apart and due as
    /// `speed` says.
    fn new(input: R, default_gap: Duration, speed: Speed) -> Self {
        Self {
            input: BufReader::with_capacity(BUFFER_LEN, input),
            timeline: Timeline::new(default_gap),
            pacer: Pacer::new(default_gap),
            placed: VecDeque::new(),
            finished: false,
            long: false,
            speed,
            time: Time::Since(Instant::now()),
            started: Duration::ZERO,
            held: None,
            pending: VecDeque::new(),
            inside_line: false,
            done: false,
            binary: None,
        }
    }

    /// Adds to `out` what is in the buffer up to a line end, to the end of the buffer, or until `out` holds
    /// `max` bytes, and consumes it.
    fn piece(&mut self, out: &mut Vec<u8>, max: usize) -> io::Result<Piece> {
        let buf = loop {
            match self.input.fill_buf() {
                Ok(buf) => break buf,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        };
        if buf.is_empty() {
            return Ok(Piece::Eof);
        }
        let window = &buf[..buf.len().min(max - out.len())];
        match window.iter().position(|b| matches!(b, b'\r' | b'\n')) {
            Some(end) => {
                out.extend_from_slice(&window[..end]);
                self.input.consume(end + 1);
                Ok(Piece::Ended)
            }
            None => {
                out.extend_from_slice(window);
                let taken = window.len();
                self.input.consume(taken);
                Ok(Piece::More)
            }
        }
    }

    /// The start of the next non-empty line, and whether the line ended in it; `None` at the end.
    fn next_head(&mut self) -> io::Result<Option<(Vec<u8>, bool)>> {
        let mut line = Vec::new();
        loop {
            match self.piece(&mut line, HEAD_LEN)? {
                Piece::Eof => return Ok((!line.is_empty()).then_some((line, true))),
                Piece::Ended if !line.is_empty() => return Ok(Some((line, true))),
                Piece::More if line.len() >= HEAD_LEN => return Ok(Some((line, false))),
                Piece::Ended | Piece::More => {}
            }
        }
    }

    /// The next piece of a binary log, placed; `None` at the end.
    fn next_piece(&mut self, log: &mut BinaryLog) -> io::Result<Option<Held>> {
        let piece = loop {
            let buf = match self.input.fill_buf() {
                Ok(buf) => buf,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            if buf.is_empty() {
                break log.finish();
            }
            let mut taken = 0;
            let piece = buf.iter().find_map(|&byte| {
                taken += 1;
                log.push(byte)
            });
            self.input.consume(taken);
            if piece.is_some() {
                break piece;
            }
        };
        Ok(piece.map(|piece| Held {
            due: due(self.speed, self.timeline.place_frame(piece.time)),
            bytes: piece.bytes,
            line: false,
            ended: true,
        }))
    }

    /// The next line, placed; `None` at the end. Reads ahead where the pacer waits for a later time.
    fn next_line(&mut self) -> io::Result<Option<Held>> {
        loop {
            if let Some((at, bytes)) = self.placed.pop_front() {
                // Only the line pushed last can be long, and it is placed at once.
                let last = self.long && self.placed.is_empty();
                self.long &= !last;
                return Ok(Some(Held {
                    due: due(self.speed, at),
                    bytes,
                    line: true,
                    ended: !last,
                }));
            }
            if self.finished {
                return Ok(None);
            }
            match self.next_head()? {
                Some((bytes, true)) => self.pacer.push(bytes),
                Some((bytes, false)) => {
                    self.long = true;
                    self.pacer.push_now(bytes);
                }
                None => {
                    self.pacer.finish();
                    self.finished = true;
                }
            }
            self.placed.append(&mut self.pacer.take());
        }
    }

    fn elapsed(&self) -> Duration {
        self.time.elapsed().saturating_sub(self.started)
    }

    fn stands(&self) -> bool {
        matches!(&self.time, Time::Run(clock) if clock.paused())
    }

    /// Moves what is due into `pending`; says when the next line is due if it is not yet.
    fn fill(&mut self) -> io::Result<Option<Duration>> {
        if self.inside_line {
            // The rest of a long line: it is part of a line that was due, so it is passed on.
            let mut rest = Vec::new();
            match self.piece(&mut rest, BUFFER_LEN)? {
                Piece::More => {}
                Piece::Ended | Piece::Eof => {
                    rest.extend_from_slice(LINE_END);
                    self.inside_line = false;
                }
            }
            self.pending.extend(rest);
            return Ok(None);
        }
        if self.held.is_none() {
            let next = match self.binary.take() {
                Some(mut log) => {
                    let next = self.next_piece(&mut log);
                    self.binary = Some(log);
                    next?
                }
                None => self.next_line()?,
            };
            let Some(next) = next else {
                self.done = true;
                return Ok(None);
            };
            self.held = Some(next);
        }
        let elapsed = self.elapsed();
        let stands = self.stands();
        if let Some(held) = self.held.take_if(|held| !stands && held.due <= elapsed) {
            self.pending.extend(held.bytes);
            if held.line {
                if held.ended {
                    self.pending.extend(LINE_END);
                } else {
                    self.inside_line = true;
                }
            }
            return Ok(None);
        }
        Ok(self.held.as_ref().map(|held| held.due))
    }
}

/// How long to wait in real time for what is `left` on a clock at `speed`: never longer than
/// [`READ_TIMEOUT`], and that long while the clock stands.
fn wait_for(left: Duration, speed: f64, stands: bool) -> Duration {
    if stands {
        return READ_TIMEOUT;
    }
    Duration::try_from_secs_f64(left.as_secs_f64() / speed)
        .unwrap_or(READ_TIMEOUT)
        .min(READ_TIMEOUT)
}

impl<R: Read> Read for LogReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.pending.is_empty() {
            if self.done {
                return Ok(0);
            }
            if let Some(due) = self.fill()? {
                let speed = match &self.time {
                    Time::Since(_) => 1.0,
                    Time::Run(clock) => clock.speed(),
                };
                let left = due.saturating_sub(self.elapsed());
                std::thread::sleep(wait_for(left, speed, self.stands()));
                return Err(io::ErrorKind::TimedOut.into());
            }
        }
        let n = buf.len().min(self.pending.len());
        for (slot, byte) in buf.iter_mut().zip(self.pending.drain(..n)) {
            *slot = byte;
        }
        Ok(n)
    }
}

impl Endpoint for LogFile {
    type Reader = LogReader;

    fn open(&mut self, baud: Option<u32>) -> io::Result<LogReader> {
        let _ = baud;
        // Asked before the open: a directory opens on some systems and fails at the first read, and
        // on others the open fails with an error of its own.
        if self.path.is_dir() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        self.reader(File::open(&self.path)?)
    }

    fn kind(&self) -> Kind {
        Kind::Finite
    }
}

#[cfg(test)]
mod tests;
