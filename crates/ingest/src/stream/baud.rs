//! Baud-rate detection from what is seen on the wire (SPEC-0020 criteria 11 to 18).

use std::time::Duration;

use super::frame::LineFramer;
use crate::nmea0183::validate;

/// The rates tried, in order (SPEC-0020, Decision 5).
pub const STANDARD_BAUDS: [u32; 6] = [4800, 38400, 9600, 19200, 57600, 115200];

/// How the detector decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaudConfig {
    /// The rates to try, in order; empty means [`STANDARD_BAUDS`].
    pub candidates: Vec<u32>,
    /// Sentences in a row that must pass `validate` (at least 1).
    pub lock_after: u32,
    /// How long each rate gets.
    pub window: Duration,
}

impl Default for BaudConfig {
    fn default() -> Self {
        Self {
            candidates: STANDARD_BAUDS.to_vec(),
            lock_after: 3,
            window: Duration::from_secs(3),
        }
    }
}

/// What the detector says after some input or some time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Still looking; read at this rate.
    Probing(u32),
    /// Found it.
    Locked(u32),
    /// Every rate was tried without a lock; the cycle begins again at the first.
    NoSignal,
}

/// Finds the rate of a serial port by looking for sentences.
///
/// The caller reads at [`BaudDetector::current`], passes what it read to [`BaudDetector::observe`] (or
/// calls [`BaudDetector::tick`] when nothing came) and reopens the port when the rate changes. A rate
/// gets a window; the first window starts at the first call and each next one at the call that switched
/// (SPEC-0020 criterion 14).
#[derive(Debug, Clone)]
pub struct BaudDetector {
    candidates: Vec<u32>,
    lock_after: u32,
    window: Duration,
    /// The rates in the order they are tried now (the hint first).
    order: Vec<u32>,
    index: usize,
    locked: bool,
    started: Option<Duration>,
    framer: LineFramer,
    run: u32,
}

impl BaudDetector {
    /// A detector; the `hint` (the rate that worked last time) is tried first.
    pub fn new(config: BaudConfig, hint: Option<u32>) -> Self {
        let mut candidates: Vec<u32> = config.candidates.into_iter().filter(|r| *r != 0).collect();
        if candidates.is_empty() {
            candidates = STANDARD_BAUDS.to_vec();
        }
        let mut detector = Self {
            candidates,
            lock_after: config.lock_after.max(1),
            window: config.window,
            order: Vec::new(),
            index: 0,
            locked: false,
            started: None,
            framer: LineFramer::new(),
            run: 0,
        };
        detector.restart(hint);
        detector
    }

    /// The rate to read at now.
    pub fn current(&self) -> u32 {
        self.order.get(self.index).copied().unwrap_or(0)
    }

    /// Bytes read at [`BaudDetector::current`] at time `now`.
    pub fn observe(&mut self, now: Duration, chunk: &[u8]) -> Verdict {
        if self.locked {
            return Verdict::Locked(self.current());
        }
        let started = *self.started.get_or_insert(now);
        let mut run = self.run;
        let lock_after = self.lock_after;
        let mut locked = false;
        self.framer.push(chunk, |line| {
            let valid = std::str::from_utf8(line).is_ok_and(|text| validate(text).is_ok());
            run = if valid { run + 1 } else { 0 };
            locked |= run >= lock_after;
        });
        self.run = run;
        if locked {
            self.locked = true;
            return Verdict::Locked(self.current());
        }
        if now.saturating_sub(started) >= self.window {
            return self.next_rate(now);
        }
        Verdict::Probing(self.current())
    }

    /// Time passes with no bytes.
    pub fn tick(&mut self, now: Duration) -> Verdict {
        self.observe(now, &[])
    }

    /// Begins again, with a hint.
    pub fn restart(&mut self, hint: Option<u32>) {
        let hint = hint.filter(|rate| *rate != 0);
        self.order = hint
            .into_iter()
            .chain(self.candidates.iter().copied().filter(|r| Some(*r) != hint))
            .collect();
        self.index = 0;
        self.locked = false;
        self.started = None;
        self.framer = LineFramer::new();
        self.run = 0;
    }

    /// Moves to the next rate, or wraps round and says there was no signal.
    fn next_rate(&mut self, now: Duration) -> Verdict {
        self.index += 1;
        self.started = Some(now);
        self.framer = LineFramer::new();
        self.run = 0;
        if self.index >= self.order.len() {
            self.index = 0;
            return Verdict::NoSignal;
        }
        Verdict::Probing(self.current())
    }
}

#[cfg(test)]
mod tests;
