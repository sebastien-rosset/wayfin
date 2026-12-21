//! Baud-rate detection from what is seen on the wire (SPEC-0020 criteria 11 to 18).

use std::time::Duration;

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
#[derive(Debug, Clone)]
pub struct BaudDetector {
    rates: Vec<u32>,
}

impl BaudDetector {
    /// A detector; the `hint` (the rate that worked last time) is tried first.
    pub fn new(config: BaudConfig, hint: Option<u32>) -> Self {
        let _ = (config, hint);
        Self { rates: Vec::new() }
    }

    /// The rate to read at now.
    pub fn current(&self) -> u32 {
        self.rates.first().copied().unwrap_or(0)
    }

    /// Bytes read at [`BaudDetector::current`] at time `now`.
    pub fn observe(&mut self, now: Duration, chunk: &[u8]) -> Verdict {
        let _ = (now, chunk);
        Verdict::NoSignal
    }

    /// Time passes with no bytes.
    pub fn tick(&mut self, now: Duration) -> Verdict {
        let _ = now;
        Verdict::NoSignal
    }

    /// Begins again, with a hint.
    pub fn restart(&mut self, hint: Option<u32>) {
        let _ = hint;
    }
}

#[cfg(test)]
mod tests;
