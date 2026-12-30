//! The crew's watches (SPEC-0232): what they write over Bluetooth is added to a file of the session,
//! and confirmed. A record changes nothing else (ADR-0003): this has no way to the boat's data.

use std::io;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;

use engine_api::Event;
use transport::bluetooth::Heard;

/// The directory of the sessions' files within the data directory.
const DIRECTORY: &str = "watch-sessions";

/// The records of one run of the engine.
#[derive(Debug)]
struct Session {
    path: PathBuf,
}

impl Session {
    /// A session that started at this UTC second. Its file is made with the first record.
    fn new(data: &std::path::Path, started: u64) -> Self {
        Self {
            path: data.join(DIRECTORY).join(format!("{started}.wrist")),
        }
    }

    /// Adds what a watch wrote to the file, when it is a record not yet received. Gives the watch's
    /// number with its first record.
    fn take(&mut self, _bytes: &[u8]) -> io::Result<Option<u8>> {
        Ok(None)
    }

    /// The confirmations for the watches heard since the last call, once the file is on the disk.
    fn confirmations(&mut self) -> io::Result<Vec<[u8; 3]>> {
        Ok(Vec::new())
    }
}

/// Takes what is heard until `stop`.
fn serve(
    _session: Session,
    _heard: &Receiver<Heard>,
    _notify: impl FnMut(Vec<u8>),
    _say: impl FnMut(Event),
    _stop: &AtomicBool,
) {
}

#[cfg(test)]
mod tests;
