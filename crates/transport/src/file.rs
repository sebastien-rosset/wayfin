//! A log file endpoint: replay at a speed ratio (SPEC-0021 criterion 9).

use std::io::{self, Read};
use std::path::PathBuf;
use std::time::Duration;

use ingest::stream::replay::Speed;

use crate::connection::{Endpoint, Kind};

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
pub struct LogReader;

impl Read for LogReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let _ = buf;
        Ok(0)
    }
}

impl Endpoint for LogFile {
    type Reader = LogReader;

    fn open(&mut self, baud: Option<u32>) -> io::Result<LogReader> {
        let _ = (baud, &self.path, self.speed, self.default_gap);
        Err(io::ErrorKind::Unsupported.into())
    }

    fn kind(&self) -> Kind {
        Kind::Finite
    }
}

#[cfg(test)]
mod tests;
