//! The headless engine as a command-line tool: the connections saved in the data directory, and their
//! live values printed (SPEC-0051, SPEC-0077). A client of the engine like any other (SPEC-0086).

mod report;

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use engine_api::{Engine, Event};

use report::{write_received_course, write_targets, write_values};

/// How often the values are printed.
const PRINT_EVERY: Duration = Duration::from_secs(1);

/// How often the engine is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(50);

const USAGE: &str = "usage: engine [--data-dir PATH]";

fn main() -> ExitCode {
    let data = match given_directory(std::env::args_os().skip(1))
        .and_then(|given| given.map_or_else(users_directory, Ok))
    {
        Ok(data) => data,
        Err(error) => return fail(&error),
    };
    let engine = match engine::start(&data) {
        Ok(engine) => engine,
        Err(error) => return fail(&error),
    };
    let mut said = 0;
    let mut printed = Instant::now();
    loop {
        if engine.has_failed() {
            return fail("the engine stopped");
        }
        // Looked at before the notices: a finished engine has said all it will.
        let finished = engine.is_finished();
        for notice in engine.notices(said) {
            say(&words(&notice.event));
            said = notice.number;
        }
        if finished {
            break;
        }
        if printed.elapsed() >= PRINT_EVERY {
            // Nobody reads the output any more: there is nothing left to do.
            if print(&engine).is_err() {
                return ExitCode::SUCCESS;
            }
            printed = Instant::now();
        }
        std::thread::sleep(LOOK_EVERY);
    }
    // A closed output at the very end is no failure either.
    let _ = print(&engine);
    ExitCode::SUCCESS
}

/// A notice as the line that is printed for it.
fn words(event: &Event) -> String {
    match event {
        Event::Problem(text) => text.clone(),
        Event::NotRecording(why) => format!("nothing is recorded: {why}"),
        Event::Disconnected { connection, reason } => {
            format!("{connection}: disconnected: {reason:?}")
        }
        Event::OverStandardLength { connection } => {
            format!("{connection}: sends sentences longer than the standard")
        }
    }
}

/// The data directory of the one argument, `None` when it is not given. Everything that configures
/// the engine is in its files.
fn given_directory(
    mut arguments: impl Iterator<Item = OsString>,
) -> Result<Option<PathBuf>, String> {
    match arguments.next() {
        None => return Ok(None),
        Some(name) if name != "--data-dir" => {
            return Err(format!(
                "not an argument: {}\n{USAGE}",
                name.to_string_lossy()
            ));
        }
        Some(_) => {}
    }
    let path = arguments.next().ok_or("--data-dir needs a directory")?;
    if let Some(other) = arguments.next() {
        return Err(format!(
            "not an argument: {}\n{USAGE}",
            other.to_string_lossy()
        ));
    }
    Ok(Some(path.into()))
}

/// The platform's directory for this user, made if it is not there.
fn users_directory() -> Result<PathBuf, String> {
    let directory = engine::default_directory()
        .ok_or_else(|| format!("no directory for the data is known: give --data-dir\n{USAGE}"))?;
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("{}: {error}", directory.display()))?;
    say(&format!("data directory: {}", directory.display()));
    Ok(directory)
}

/// The values, the received course and the AIS targets as they are now.
fn print(engine: &impl Engine) -> io::Result<()> {
    let view = engine.read();
    let mut out = io::stdout().lock();
    write_values(&mut out, &view)?;
    write_received_course(&mut out, &view)?;
    write_targets(&mut out, &view)
}

/// Says why on the error output.
fn fail(why: &str) -> ExitCode {
    say(why);
    ExitCode::FAILURE
}

/// One line on the error output; there is nowhere to report that it is closed.
fn say(text: &str) {
    let _ = writeln!(io::stderr(), "{text}");
}
