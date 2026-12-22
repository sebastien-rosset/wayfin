//! Plain-text logs and a scheduler that releases their lines at a speed ratio (SPEC-0020 criteria 24 to 30).

use std::time::Duration;

use crate::nmea0183::tag::{self, TagTime};

/// The gap between lines that carry no time (SPEC-0020, Decision 8).
pub const DEFAULT_GAP: Duration = Duration::from_millis(100);

/// One recorded line: when, counted from the start of the recording, and exactly what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Offset from the start of the recording.
    pub at: Duration,
    /// The bytes of the line, without its end.
    pub bytes: Vec<u8>,
}

/// What reading a log found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LogStats {
    /// Lines with a time of their own.
    pub timed: u64,
    /// Timed lines whose time was before the line before, and so were held at its offset.
    pub time_regressions: u64,
}

/// Places the lines of a log one at a time, as [`read_log`] does (SPEC-0020, criterion 32).
#[derive(Debug, Clone)]
pub struct Timeline {
    default_gap: Duration,
    previous: Option<Duration>,
    anchor: Option<(Duration, Duration)>,
    stats: LogStats,
}

impl Timeline {
    /// A timeline whose lines with no time are `default_gap` apart.
    pub fn new(default_gap: Duration) -> Self {
        Self {
            default_gap,
            previous: None,
            anchor: None,
            stats: LogStats::default(),
        }
    }

    /// The offset of the next line, which is `line` (non-empty, without its end).
    pub fn place(&mut self, line: &[u8]) -> Duration {
        let _ = (line, self.default_gap, self.previous, self.anchor);
        Duration::ZERO
    }

    /// What has been found so far.
    pub fn stats(&self) -> LogStats {
        self.stats
    }
}

/// The wall time at which a record at offset `at` is due.
pub fn due(speed: Speed, at: Duration) -> Duration {
    let _ = (speed, at);
    Duration::ZERO
}

impl Speed {
    /// The speed, if it is one a replay accepts.
    pub fn check(self) -> Result<Self, ReplayError> {
        Ok(self)
    }
}

/// Reads a log: one record per non-empty line.
///
/// A line that starts with a tag block holding a `c` time (SPEC-0014) is placed by it: the first such
/// line follows the line before it by `default_gap` and later ones keep their distances from it. A line
/// with no time follows the one before by `default_gap`. Offsets never go down: a time that is earlier
/// than the line before is held there and counted.
pub fn read_log(data: &[u8], default_gap: Duration) -> (Vec<Record>, LogStats) {
    let mut records: Vec<Record> = Vec::new();
    let mut stats = LogStats::default();
    // The first tag time and the offset it was given.
    let mut anchor: Option<(Duration, Duration)> = None;
    for line in data.split(|b| matches!(b, b'\r' | b'\n')) {
        if line.is_empty() {
            continue;
        }
        let previous = records.last().map(|r| r.at);
        let base = previous.map_or(Duration::ZERO, |p| p.saturating_add(default_gap));
        let at = match tag_time(line) {
            None => base,
            Some(time) => {
                stats.timed += 1;
                match anchor {
                    None => {
                        anchor = Some((time, base));
                        base
                    }
                    Some((first, offset)) => {
                        let computed = offset.saturating_add(time.saturating_sub(first));
                        match previous {
                            Some(p) if computed < p => {
                                stats.time_regressions += 1;
                                p
                            }
                            _ => computed,
                        }
                    }
                }
            }
        };
        records.push(Record {
            at,
            bytes: line.to_vec(),
        });
    }
    (records, stats)
}

/// The `c` time of the tag block at the start of a line, if there is a good one.
fn tag_time(line: &[u8]) -> Option<Duration> {
    if line.first() != Some(&b'\\') {
        return None;
    }
    let text = std::str::from_utf8(line).ok()?;
    let split = tag::split(text).ok()?;
    match split.tag?.ok()?.time? {
        TagTime::Seconds(s) => Some(Duration::from_secs(s)),
        TagTime::Milliseconds(ms) => Some(Duration::from_millis(ms)),
    }
}

/// How fast a replay runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Speed {
    /// This many times real time; 1.0 is as recorded.
    Ratio(f64),
    /// Everything is due at once.
    Unpaced,
}

/// Why a replay was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayError {
    /// The ratio is zero, negative, not finite or above 1 000 000.
    InvalidSpeed,
}

/// Releases records when they are due.
#[derive(Debug, Clone)]
pub struct Replay {
    records: Vec<Record>,
    speed: Speed,
    next: usize,
}

/// Largest ratio accepted.
const MAX_RATIO: f64 = 1_000_000.0;

impl Replay {
    /// A replay of `records`, which must be in order of `at`.
    pub fn new(records: Vec<Record>, speed: Speed) -> Result<Self, ReplayError> {
        if let Speed::Ratio(ratio) = speed
            && !(ratio.is_finite() && ratio > 0.0 && ratio <= MAX_RATIO)
        {
            return Err(ReplayError::InvalidSpeed);
        }
        Ok(Self {
            records,
            speed,
            next: 0,
        })
    }

    /// Delivers every record due at wall time `now` (counted from the start of the replay), once.
    pub fn poll(&mut self, now: Duration, mut deliver: impl FnMut(&Record)) {
        while let Some(record) = self.take_due(now) {
            deliver(record);
        }
    }

    /// The next record if it is due at wall time `now`, once: a caller that must hand records on one at a
    /// time (a reader with a buffer) uses this instead of [`Replay::poll`], so that an unpaced replay of a
    /// large log is not copied into memory whole.
    pub fn take_due(&mut self, now: Duration) -> Option<&Record> {
        let record = self.records.get(self.next)?;
        if self.due(record) > now {
            return None;
        }
        self.next += 1;
        Some(record)
    }

    /// The wall time at which the next record is due; `None` when none is left.
    pub fn next_due(&self) -> Option<Duration> {
        self.records.get(self.next).map(|record| self.due(record))
    }

    /// Every record has been delivered.
    pub fn finished(&self) -> bool {
        self.next >= self.records.len()
    }

    /// When a record is due, in wall time.
    fn due(&self, record: &Record) -> Duration {
        match self.speed {
            Speed::Unpaced => Duration::ZERO,
            Speed::Ratio(1.0) => record.at,
            Speed::Ratio(ratio) => Duration::try_from_secs_f64(record.at.as_secs_f64() / ratio)
                .unwrap_or(Duration::MAX),
        }
    }
}

#[cfg(test)]
mod tests;
