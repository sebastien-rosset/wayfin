//! A log file endpoint: replay at a speed ratio (SPEC-0021 criterion 9).

use std::collections::VecDeque;
use std::io::{self, Read};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ingest::stream::replay::{Replay, Speed, read_log};

use crate::connection::{Endpoint, Kind, READ_TIMEOUT};

/// What follows each record, so that the framer sees the line as a port would have given it.
const LINE_END: &[u8] = b"\r\n";

/// The largest log that is opened: 64 MiB, about 900 000 lines (SPEC-0021, Decision 10). The whole file
/// is read and its lines are copied into a list, so a log takes two to three times its size in memory.
pub const MAX_LOG_LEN: u64 = 64 * 1024 * 1024;

/// Replays the log at `path`.
#[derive(Debug, Clone)]
pub struct LogFile {
    path: PathBuf,
    speed: Speed,
    default_gap: Duration,
}

impl LogFile {
    /// A replay of `path` at `speed`; lines with no time are `default_gap` apart.
    pub fn new(path: impl Into<PathBuf>, speed: Speed, default_gap: Duration) -> Self {
        Self {
            path: path.into(),
            speed,
            default_gap,
        }
    }
}

/// The lines of a log, released when they are due.
#[derive(Debug)]
pub struct LogReader {
    replay: Replay,
    started: Instant,
    /// The rest of the record being handed out, with its line end.
    pending: VecDeque<u8>,
}

impl Read for LogReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.pending.is_empty() {
            let elapsed = self.started.elapsed();
            match self.replay.take_due(elapsed) {
                Some(record) => {
                    self.pending.extend(&record.bytes);
                    self.pending.extend(LINE_END);
                }
                None => {
                    let Some(due) = self.replay.next_due() else {
                        return Ok(0);
                    };
                    std::thread::sleep(due.saturating_sub(elapsed).min(READ_TIMEOUT));
                    return Err(io::ErrorKind::TimedOut.into());
                }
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
        let file = std::fs::File::open(&self.path)?;
        let meta = file.metadata()?;
        // Not a pipe or a device, which may never end, and not a file too large to hold.
        if !meta.is_file() || meta.len() > MAX_LOG_LEN {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut data = Vec::new();
        file.take(MAX_LOG_LEN + 1).read_to_end(&mut data)?;
        if data.len() as u64 > MAX_LOG_LEN {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let (records, _stats) = read_log(&data, self.default_gap);
        let replay = Replay::new(records, self.speed)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, format!("{error:?}")))?;
        Ok(LogReader {
            replay,
            started: Instant::now(),
            pending: VecDeque::new(),
        })
    }

    fn kind(&self) -> Kind {
        Kind::Finite
    }
}

#[cfg(test)]
mod tests;
