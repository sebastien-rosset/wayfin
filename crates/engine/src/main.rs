//! The headless engine: the connections saved in the data directory, and their live values printed
//! (SPEC-0051, SPEC-0077).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use engine::actions::{Service, documents as actions};
use engine::config;
use engine::data_directory::{Platform, default_directory};
use engine::inputs::Inputs;
use engine::inputs::documents::{Files, read_directory, read_folder};
use engine::recording::{Recorder, documents as recordings};
use engine::report::{write_received_course, write_targets, write_values_with};
use transport::{ConnectionId, State};

/// How often the values are printed.
const PRINT_EVERY: Duration = Duration::from_secs(1);

/// How often the connection documents are read.
const READ_EVERY: Duration = Duration::from_secs(1);

const USAGE: &str = "usage: engine [--data-dir PATH]";

fn main() -> ExitCode {
    let data = match given_directory(std::env::args_os().skip(1))
        .and_then(|given| given.map_or_else(users_directory, Ok))
    {
        Ok(data) => data,
        Err(error) => return fail(&error),
    };
    let Ok(registry) = config::registry() else {
        return fail("the settings of the app are badly defined");
    };
    let saved = match config::load(&registry, &data) {
        Ok(saved) => saved,
        Err(error) => return fail(&error),
    };
    for problem in &saved.problems {
        say(problem);
    }
    let mut inputs = Inputs::start(&[]);
    inputs.set_own_mmsi(
        saved
            .text(navcore::settings::OWN_MMSI)
            .and_then(navcore::settings::mmsi),
    );
    match Recorder::start(&data) {
        Ok(recorder) => inputs.record_with(recorder),
        Err(error) => say(&format!("nothing is recorded: {error}")),
    }
    inputs.act_with(Service::new(&data));
    let mut documents = Documents::new(data);
    documents.look(&mut inputs);
    // By id and name: a connection that is opened anew has another id, and is spoken of afresh.
    let mut states: BTreeMap<(ConnectionId, String), Option<State>> = BTreeMap::new();
    let mut long_said = BTreeSet::new();
    let mut printed = Instant::now();
    let mut looked = Instant::now();
    while !inputs.is_finished() {
        inputs.run_once();
        report_states(&inputs, &mut states);
        report_long_sentences(&inputs, &mut long_said);
        if looked.elapsed() >= READ_EVERY {
            documents.look(&mut inputs);
            looked = Instant::now();
        }
        if printed.elapsed() >= PRINT_EVERY {
            // Nobody reads the output any more: there is nothing left to do.
            if print(&inputs).is_err() {
                return ExitCode::SUCCESS;
            }
            printed = Instant::now();
        }
    }
    // A closed output at the very end is no failure either.
    let _ = print(&inputs);
    ExitCode::SUCCESS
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
    let directory = default_directory(Platform::CURRENT, |name| std::env::var_os(name))
        .ok_or_else(|| format!("no directory for the data is known: give --data-dir\n{USAGE}"))?;
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("{}: {error}", directory.display()))?;
    say(&format!("data directory: {}", directory.display()));
    Ok(directory)
}

/// The connection documents of the data directory, and what was last said about them.
struct Documents {
    data: PathBuf,
    files: Files,
    recordings: recordings::Files,
    actions: actions::Files,
    /// Whether the action documents could not be read, which was said.
    no_actions: bool,
    /// The ids of the connections, which recordings name.
    connections: Vec<String>,
    /// Whether the recording documents could not be read, which was said.
    unreadable: bool,
    /// What could not be read or opened the last time, so that it is said once.
    failed: BTreeSet<String>,
}

impl Documents {
    fn new(data: PathBuf) -> Self {
        Self {
            data,
            files: Files::default(),
            recordings: recordings::Files::default(),
            actions: actions::Files::default(),
            no_actions: false,
            connections: Vec::new(),
            unreadable: false,
            failed: BTreeSet::new(),
        }
    }

    /// Reads the directory and makes the connections what it says. A directory that cannot be read
    /// leaves them as they are.
    fn look(&mut self, inputs: &mut Inputs) {
        let failed = match read_directory(&self.data) {
            Ok(reading) => {
                let update = self.files.update(reading);
                update.problems.iter().for_each(|problem| say(problem));
                self.connections = update.connections.iter().map(|c| c.id.clone()).collect();
                inputs.apply(&update.connections)
            }
            Err(error) => vec![format!("{}: {error}", self.data.display())],
        };
        for new in failed.iter().filter(|f| !self.failed.contains(*f)) {
            say(new);
        }
        self.failed = failed.into_iter().collect();
        self.look_at_recordings(inputs);
        self.look_at_actions(inputs);
    }

    /// Reads the rule documents and makes the actions what they say. A folder that cannot be read
    /// leaves them as they are; at the start those are the built-in rules.
    fn look_at_actions(&mut self, inputs: &mut Inputs) {
        let Some(service) = inputs.actions() else {
            return;
        };
        match read_folder(&self.data, actions::DIRECTORY) {
            Ok(reading) => {
                let update = self.actions.update(reading);
                update.problems.iter().for_each(|problem| say(problem));
                service.configure(update.rules);
                self.no_actions = false;
            }
            Err(error) => {
                if !self.no_actions {
                    say(&format!("{}: {error}", actions::DIRECTORY));
                    self.no_actions = true;
                    service.configure(self.actions.update(actions::Reading::new()).rules);
                }
            }
        }
        service
            .take_problems()
            .iter()
            .for_each(|problem| say(problem));
    }

    /// Reads the recording documents and makes the recorder what they say. A folder that cannot be
    /// read leaves it as it is; at the start that is the default recording.
    fn look_at_recordings(&mut self, inputs: &mut Inputs) {
        let Some(recorder) = inputs.recorder() else {
            return;
        };
        match read_folder(&self.data, recordings::DIRECTORY) {
            Ok(reading) => {
                let update = self.recordings.update(reading, &self.connections);
                update.problems.iter().for_each(|problem| say(problem));
                recorder.configure(&update.recordings);
                self.unreadable = false;
            }
            Err(error) => {
                if !self.unreadable {
                    say(&format!("{}: {error}", recordings::DIRECTORY));
                    self.unreadable = true;
                }
                if !recorder.is_configured() {
                    recorder.configure(&[recordings::default_recording()]);
                }
            }
        }
        recorder
            .take_problems()
            .iter()
            .for_each(|problem| say(problem));
    }
}

/// The values, the received course and the AIS targets as they are now.
fn print(inputs: &Inputs) -> io::Result<()> {
    let snapshot = inputs.pipeline().cell().load();
    let mut out = io::stdout().lock();
    write_values_with(&mut out, &snapshot, inputs.now(), inputs.assigned_paths())?;
    write_received_course(&mut out, &snapshot, inputs.now())?;
    write_targets(&mut out, &snapshot, inputs.now())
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

/// Says on the error output when a connection goes down and why.
fn report_states(inputs: &Inputs, states: &mut BTreeMap<(ConnectionId, String), Option<State>>) {
    let statuses = inputs.pipeline().statuses();
    let open = inputs.connections();
    states.retain(|key, _| open.contains(key));
    for key in open {
        let Some(status) = statuses.get(usize::from(key.0)) else {
            continue;
        };
        if states.get(&key).copied().flatten() != status.state {
            if let Some(State::Disconnected(reason)) = status.state {
                say(&format!("{}: disconnected: {reason:?}", key.1));
            }
            states.insert(key, status.state);
        }
    }
}

/// Says once for each connection that its sender breaks the standard's length (SPEC-0029).
fn report_long_sentences(inputs: &Inputs, said: &mut BTreeSet<(ConnectionId, String)>) {
    let open = inputs.connections();
    said.retain(|key| open.contains(key));
    for key in open {
        if inputs.over_standard(usize::from(key.0)) > 0 && !said.contains(&key) {
            say(&format!(
                "{}: sends sentences longer than the standard",
                key.1
            ));
            said.insert(key);
        }
    }
}
