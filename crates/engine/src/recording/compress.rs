//! Compression of closed recording files (SPEC-0102, ADR-0031).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender};

/// Replaces the file `name` of `folder` with `name.gz`, and says how large that is.
///
/// # Errors
///
/// When it cannot be read or written; the plain file is then kept.
pub fn compress(_folder: &Path, _name: &str) -> io::Result<u64> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Removes what a kill during a compression left in `folder`.
///
/// # Errors
///
/// When the folder cannot be read or a file cannot be removed.
pub fn tidy(_folder: &Path) -> io::Result<()> {
    Ok(())
}

/// One file to compress.
#[derive(Debug)]
pub struct Job {
    /// The id of its recording.
    pub id: String,
    /// The folder of the recording.
    pub folder: PathBuf,
    /// The name of the plain file.
    pub name: String,
}

/// What became of a job.
#[derive(Debug)]
pub struct Done {
    /// The job.
    pub job: Job,
    /// The size of the compressed file.
    pub result: io::Result<u64>,
}

/// The thread that compresses, one file at a time.
#[derive(Debug)]
pub struct Compressor {
    /// To the thread.
    pub jobs: SyncSender<Job>,
    /// From the thread.
    pub done: Receiver<Done>,
}

#[cfg(test)]
mod tests;
