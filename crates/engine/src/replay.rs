//! A replay instance (SPEC-0238): an engine of its own on a working directory that holds only what
//! the boat's directory says about how to understand and show the data, and one connection, to the
//! log. It so has no output, and writes nothing to the boat's directory. The one thing it sends is
//! its values to the crew's watches, marked as replayed, when the boat sends them.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use transport::RunClock;

use crate::config;
use crate::handle::{self, Handle};
use crate::watches;

/// The settings that say how to understand and show the data. The others ask for something to be
/// done.
const SETTINGS: [&str; 4] = ["vessel", "navigation", "alarm", "display"];

/// The other files that are read: the time zones; the magnetic models are found by their names.
const ZONES: &str = "timezones.tzf";

/// The working directory of a replay, removed when it is dropped.
#[derive(Debug)]
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    fn new() -> io::Result<Self> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("replay-instance-{}-{count}", std::process::id()));
        // What a run that was killed left under this name.
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("connections"))?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // What cannot be removed is in the system's temporary directory.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Starts a replay of `log` for the boat whose data directory `boat` is.
///
/// # Errors
///
/// The directory is not one, the log is not a file, or the engine could not be started.
pub fn replay(boat: &Path, log: &Path) -> Result<Handle, String> {
    if !boat.is_dir() {
        return Err(format!("--data-dir {}: not a directory", boat.display()));
    }
    let said = |error: io::Error| format!("{}: {error}", log.display());
    let log = log.canonicalize().map_err(said)?;
    if !log.is_file() {
        return Err(format!("{}: not a file", log.display()));
    }
    let failed = |error: io::Error| format!("the replay could not start: {error}");
    let scratch = Scratch::new().map_err(failed)?;
    copy(boat, &scratch.0).map_err(failed)?;
    send_to_watches(boat, &scratch.0)?;
    let file = log
        .to_str()
        .ok_or_else(|| format!("{}: its name is not text", log.display()))?;
    let document = format!("schema = 1\nkind = \"log\"\nfile = {}\n", quoted(file));
    std::fs::write(scratch.0.join("connections").join("replay.toml"), document).map_err(failed)?;
    let clock = Arc::new(RunClock::new());
    Ok(handle::start_on(&scratch.0, Some(clock), None)?.replaying(scratch))
}

fn copy(boat: &Path, scratch: &Path) -> io::Result<()> {
    for entry in std::fs::read_dir(boat)? {
        let name = entry?.file_name();
        let Some(text) = name.to_str() else { continue };
        let settings = text
            .strip_suffix(".toml")
            .is_some_and(|section| SETTINGS.contains(&section));
        let model = text.starts_with("WMM") && text.ends_with(".COF");
        if (settings || model || text == ZONES) && boat.join(&name).is_file() {
            std::fs::copy(boat.join(&name), scratch.join(&name))?;
        }
    }
    Ok(())
}

/// Has the replay send its values to watches when the boat does (SPEC-0234). What the watches
/// report is kept by the live engine, so a replay never asks to receive.
fn send_to_watches(boat: &Path, scratch: &Path) -> Result<(), String> {
    let registry = config::registry().map_err(|_| "the settings of the app are badly defined")?;
    if !watches::asked(&config::load(&registry, boat)?).send {
        return Ok(());
    }
    std::fs::write(scratch.join("watch.toml"), "schema = 1\nsend = true\n")
        .map_err(|error| format!("the replay could not start: {error}"))
}

/// A TOML basic string.
fn quoted(text: &str) -> String {
    let mut quoted = String::from("\"");
    for character in text.chars() {
        match character {
            '"' | '\\' => quoted.extend(['\\', character]),
            c if c.is_control() => quoted.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests;
