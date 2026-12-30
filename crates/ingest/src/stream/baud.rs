//! Baud-rate detection from what is seen on the wire (SPEC-0020 criteria 11 to 18).

use std::time::Duration;

use super::frame::{Framing, LineFramer};
use crate::n2k::candump::parse_candump;
use crate::n2k::gateway::{
    parse_actisense_ascii, parse_actisense_binary, parse_ikonvert, parse_yacht_devices_raw,
};
use crate::n2k::stream::GatewayFormat;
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
    /// The format of the gateway on the port; `None` for NMEA 0183 sentences (SPEC-0025).
    pub expects: Option<GatewayFormat>,
}

impl Default for BaudConfig {
    fn default() -> Self {
        Self {
            candidates: STANDARD_BAUDS.to_vec(),
            lock_after: 3,
            window: Duration::from_secs(3),
            expects: None,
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
    /// The bytes as they are, and with the top bit cleared (SPEC-0020 criterion 33).
    readings: [Reading; 2],
    high_bit_is_parity: bool,
    expects: Option<GatewayFormat>,
}

/// One way of reading the bytes: its lines, and how many in a row were sentences.
#[derive(Debug, Clone)]
struct Reading {
    framer: LineFramer,
    run: u32,
}

/// Whether a line, or a binary frame, is one of what is looked for.
fn is_one(expects: Option<GatewayFormat>, line: &[u8]) -> bool {
    if expects == Some(GatewayFormat::ActisenseBinary) {
        return parse_actisense_binary(line).is_ok();
    }
    std::str::from_utf8(line).is_ok_and(|text| match expects {
        None => validate(text).is_ok(),
        Some(GatewayFormat::YachtDevicesRaw) => parse_yacht_devices_raw(text).is_ok(),
        Some(GatewayFormat::ActisenseAscii) => parse_actisense_ascii(text).is_ok(),
        Some(GatewayFormat::Ikonvert) => parse_ikonvert(text).is_ok(),
        Some(GatewayFormat::Candump) => parse_candump(text).is_ok(),
        Some(GatewayFormat::ActisenseBinary) => false,
    })
}

impl Reading {
    /// A reading that frames the bytes as what is looked for comes.
    fn new(expects: Option<GatewayFormat>) -> Self {
        let framing = match expects {
            None => Framing::Nmea0183,
            Some(GatewayFormat::ActisenseBinary) => Framing::ActisenseBinary,
            Some(_) => Framing::Text,
        };
        Self {
            framer: LineFramer::with_framing(framing),
            run: 0,
        }
    }

    /// Whether these bytes complete `wanted` sentences in a row.
    fn push(&mut self, chunk: &[u8], wanted: u32, expects: Option<GatewayFormat>) -> bool {
        let mut run = self.run;
        let mut locked = false;
        self.framer.push(chunk, |line| {
            run = if is_one(expects, line) { run + 1 } else { 0 };
            locked |= run >= wanted;
        });
        self.run = run;
        locked
    }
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
            readings: [Reading::new(config.expects), Reading::new(config.expects)],
            high_bit_is_parity: false,
            expects: config.expects,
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
        let [plain, masked] = &mut self.readings;
        let as_sent = plain.push(chunk, self.lock_after, self.expects);
        let mut without_parity = false;
        // A gateway sends 8 data bits: its top bit is data.
        let parity = self.expects.is_none();
        for part in chunk.chunks(64).filter(|_| parity) {
            let mut cleared = [0u8; 64];
            for (to, from) in cleared.iter_mut().zip(part) {
                *to = from & 0x7F;
            }
            without_parity |= masked.push(&cleared[..part.len()], self.lock_after, None);
        }
        if as_sent || without_parity {
            self.locked = true;
            self.high_bit_is_parity = !as_sent;
            return Verdict::Locked(self.current());
        }
        if now.saturating_sub(started) >= self.window {
            return self.next_rate(now);
        }
        Verdict::Probing(self.current())
    }

    /// Whether the port that was locked on sends 7 data bits and a parity bit, which the caller clears
    /// from each byte (SPEC-0020 criterion 33).
    pub fn high_bit_is_parity(&self) -> bool {
        self.high_bit_is_parity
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
        self.readings = [Reading::new(self.expects), Reading::new(self.expects)];
        self.high_bit_is_parity = false;
    }

    /// Moves to the next rate, or wraps round and says there was no signal.
    fn next_rate(&mut self, now: Duration) -> Verdict {
        self.index += 1;
        self.started = Some(now);
        self.readings = [Reading::new(self.expects), Reading::new(self.expects)];
        if self.index >= self.order.len() {
            self.index = 0;
            return Verdict::NoSignal;
        }
        Verdict::Probing(self.current())
    }
}

#[cfg(test)]
mod tests;
