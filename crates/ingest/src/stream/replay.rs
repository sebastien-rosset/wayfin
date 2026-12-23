//! Plain-text logs and a scheduler that releases their lines at a speed ratio (SPEC-0020 criteria 24 to 30).

use std::time::Duration;

use crate::n2k::candump::{self, CandumpLine, parse_candump};
use crate::n2k::gateway::{
    IkonvertLine, parse_actisense_ascii, parse_ikonvert, parse_yacht_devices_raw,
};
use crate::nmea0183::tag::{self, TagTime};

/// The gap between lines that carry no time (SPEC-0020, Decision 8).
pub const DEFAULT_GAP: Duration = Duration::from_millis(100);

/// The longest step of a gateway's clock that is a pause; a longer one is a change of the clock
/// (SPEC-0067).
const MAX_STEP: Duration = Duration::from_secs(60);

/// After how long a gateway's time of day, and an iKonvert's timer, start again at zero.
const DAY: Duration = Duration::from_secs(86_400);
const TIMER_PERIOD: Duration = Duration::from_secs(100_000);
/// A `candump` time does not wrap, but the clock that wrote it may be set, so it is placed by the same
/// rule as a gateway's (SPEC-0087, Decision 4). Longer than any time that is read.
const NEVER_WRAPS: Duration = Duration::from_secs(1 << 40);

/// What the times of the lines are being measured from.
#[derive(Debug, Clone, Copy)]
enum Anchor {
    /// Tag-block times, which are absolute: the first one and its offset.
    Tag { first: Duration, offset: Duration },
    /// A gateway's clock, which wraps after `period`: its last time, and how far it has run since
    /// `offset`.
    Cycle {
        period: Duration,
        last: Duration,
        elapsed: Duration,
        offset: Duration,
    },
}

/// The time a line carries.
#[derive(Debug, Clone, Copy)]
enum LineTime {
    Tag(Duration),
    Cycle { time: Duration, period: Duration },
}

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
    anchor: Option<Anchor>,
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
        let base = self
            .previous
            .map_or(Duration::ZERO, |p| p.saturating_add(self.default_gap));
        let at = match line_time(line) {
            None => base,
            Some(time) => {
                self.stats.timed += 1;
                let (computed, backwards) = self.measure(time, base);
                let held = self.previous.map_or(computed, |p| computed.max(p));
                if backwards || held > computed && matches!(time, LineTime::Tag(_)) {
                    self.stats.time_regressions += 1;
                }
                held
            }
        };
        self.previous = Some(at);
        at
    }

    /// Where a timed line falls, from the anchor or from a new one at `base`, and whether its clock
    /// stepped back.
    fn measure(&mut self, time: LineTime, base: Duration) -> (Duration, bool) {
        match (time, &mut self.anchor) {
            (LineTime::Tag(time), Some(Anchor::Tag { first, offset })) => {
                (offset.saturating_add(time.saturating_sub(*first)), false)
            }
            (LineTime::Tag(time), anchor) => {
                *anchor = Some(Anchor::Tag {
                    first: time,
                    offset: base,
                });
                (base, false)
            }
            (
                LineTime::Cycle { time, period },
                Some(Anchor::Cycle {
                    period: anchored,
                    last,
                    elapsed,
                    offset,
                }),
            ) if *anchored == period => {
                // Both times are below the period.
                let forward = if time >= *last {
                    time - *last
                } else {
                    period - *last + time
                };
                if forward <= MAX_STEP {
                    *elapsed = elapsed.saturating_add(forward);
                    *last = time;
                    (offset.saturating_add(*elapsed), false)
                } else if period - forward <= MAX_STEP {
                    // A late line: the clock stays where it was.
                    (self.previous.unwrap_or(base), true)
                } else {
                    (*last, *elapsed, *offset) = (time, Duration::ZERO, base);
                    (base, false)
                }
            }
            (LineTime::Cycle { time, period }, anchor) => {
                *anchor = Some(Anchor::Cycle {
                    period,
                    last: time,
                    elapsed: Duration::ZERO,
                    offset: base,
                });
                (base, false)
            }
        }
    }

    /// What has been found so far.
    pub fn stats(&self) -> LogStats {
        self.stats
    }
}

/// The wall time at which a record at offset `at` is due.
pub fn due(speed: Speed, at: Duration) -> Duration {
    match speed {
        Speed::Unpaced => Duration::ZERO,
        Speed::Ratio(1.0) => at,
        Speed::Ratio(ratio) => {
            Duration::try_from_secs_f64(at.as_secs_f64() / ratio).unwrap_or(Duration::MAX)
        }
    }
}

impl Speed {
    /// The speed, if it is one a replay accepts.
    pub fn check(self) -> Result<Self, ReplayError> {
        if let Speed::Ratio(ratio) = self
            && !(ratio.is_finite() && ratio > 0.0 && ratio <= MAX_RATIO)
        {
            return Err(ReplayError::InvalidSpeed);
        }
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
    let mut timeline = Timeline::new(default_gap);
    for line in data.split(|b| matches!(b, b'\r' | b'\n')) {
        if line.is_empty() {
            continue;
        }
        records.push(Record {
            at: timeline.place(line),
            bytes: line.to_vec(),
        });
    }
    (records, timeline.stats())
}

/// The time of a line: of its tag block, or of the gateway that wrote it.
fn line_time(line: &[u8]) -> Option<LineTime> {
    if let Some(time) = tag_time(line) {
        return Some(LineTime::Tag(time));
    }
    let text = std::str::from_utf8(line).ok()?;
    let of_day = |time| LineTime::Cycle { time, period: DAY };
    if let Ok(raw) = parse_yacht_devices_raw(text) {
        return Some(of_day(raw.time));
    }
    if let Ok(message) = parse_actisense_ascii(text) {
        return message.time.map(of_day);
    }
    if let Ok(IkonvertLine::Message(message)) = parse_ikonvert(text) {
        return message.time.map(|time| LineTime::Cycle {
            time,
            period: TIMER_PERIOD,
        });
    }
    let time = match parse_candump(text) {
        Ok(CandumpLine::Frame(line)) => line.time,
        // A frame of another protocol on the same bus was still recorded then.
        Ok(CandumpLine::Other) => candump::line_time(text),
        Err(_) => None,
    };
    time.map(|time| LineTime::Cycle {
        time,
        period: NEVER_WRAPS,
    })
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
        Ok(Self {
            records,
            speed: speed.check()?,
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
    /// time (a reader with a buffer) uses this instead of [`Replay::poll`].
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
        due(self.speed, record.at)
    }
}

#[cfg(test)]
mod tests;
