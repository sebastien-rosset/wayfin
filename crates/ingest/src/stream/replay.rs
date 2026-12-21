//! Plain-text logs and a scheduler that releases their lines at a speed ratio (SPEC-0020 criteria 24 to 30).

use std::time::Duration;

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

/// Reads a log: one record per non-empty line.
pub fn read_log(data: &[u8], default_gap: Duration) -> (Vec<Record>, LogStats) {
    let _ = (data, default_gap);
    (Vec::new(), LogStats::default())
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

impl Replay {
    /// A replay of `records`, which must be in order of `at`.
    pub fn new(records: Vec<Record>, speed: Speed) -> Result<Self, ReplayError> {
        Ok(Self {
            records,
            speed,
            next: 0,
        })
    }

    /// Delivers every record due at wall time `now` (counted from the start of the replay), once.
    pub fn poll(&mut self, now: Duration, deliver: impl FnMut(&Record)) {
        let _ = (now, deliver, self.speed);
    }

    /// The wall time at which the next record is due; `None` when none is left.
    pub fn next_due(&self) -> Option<Duration> {
        self.records.get(self.next).map(|record| record.at)
    }

    /// Every record has been delivered.
    pub fn finished(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests;
