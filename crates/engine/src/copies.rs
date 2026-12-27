//! The daily copy of the stores of a data directory (SPEC-0103, criterion 13), on a thread of its
//! own so that no input waits for it.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender, TryRecvError};
use std::thread::JoinHandle;
use std::time::Duration;

use database::library::{BACKUP, FILE, Library};

/// The time from one copy to the next.
pub const EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// Copies the stores at once and then each time the given time has passed, until it is dropped.
#[derive(Debug)]
pub struct Copies {
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Copies {
    /// Starts copying; `say` is given each problem.
    ///
    /// # Errors
    ///
    /// When the thread cannot be started.
    pub fn start(
        data: PathBuf,
        every: Duration,
        mut say: impl FnMut(String) + Send + 'static,
    ) -> io::Result<Self> {
        let (stop, stopped) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("copies".to_owned())
            .spawn(move || {
                loop {
                    // Nothing is ever sent: the sender going is what says to stop.
                    let mut go_on = || stopped.try_recv() != Err(TryRecvError::Disconnected);
                    if let Some(problem) = copy(&data, &mut go_on) {
                        say(problem);
                    }
                    // Anything but a time that ran out means that the sender is gone.
                    if stopped.recv_timeout(every) != Err(RecvTimeoutError::Timeout) {
                        break;
                    }
                }
            })?;
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

impl Drop for Copies {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(thread) = self.thread.take() {
            // A panic of the thread has been printed where it happened.
            let _ = thread.join();
        }
    }
}

/// Checks the library, tidies it and copies it if it changed; gives what went wrong. A directory with no
/// library gets none.
fn copy(data: &Path, go_on: &mut dyn FnMut() -> bool) -> Option<String> {
    if !data.join(FILE).exists() && !data.join(BACKUP).exists() {
        return None;
    }
    Library::open(data)
        .and_then(|mut library| {
            // What a process that ended left of a long track; the copy is made either way.
            let tidied = library.tidy_while(go_on);
            library.backup().and(tidied)
        })
        .err()
        .map(|error| error.to_string())
}

#[cfg(test)]
mod tests;
