//! A running engine: its own thread, and the handle that a client reads it through (SPEC-0086).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use engine_api::{Connection, DownReason, Engine, Event, KEPT_NOTICES, LinkState, Notice, View};
use navcore::store::SnapshotCell;
use transport::{ConnectionId, Reason, State};

use crate::actions::{self, Service};
use crate::config;
use crate::copies::{self, Copies};
use crate::inputs::Inputs;
use crate::inputs::documents::{Files, read_directory, read_folder};
use crate::recording::{self, Recorder};

/// How often the documents are read.
const READ_EVERY: Duration = Duration::from_secs(1);

/// Starts an engine on a data directory: its saved settings, connections, recordings and actions,
/// which it follows as the files change. What cannot be read or opened is a notice, not a failure.
///
/// # Errors
///
/// The directory is not one, or the engine's thread could not be started.
pub fn start(data: &Path) -> Result<Handle, String> {
    let registry = config::registry().map_err(|_| "the settings of the app are badly defined")?;
    let saved = config::load(&registry, data)?;
    let mut said = Said::default();
    for problem in saved.problems.iter() {
        said.push(Event::Problem(problem.clone()));
    }
    let mut inputs = Inputs::start(&[]);
    inputs.set_own_mmsi(
        saved
            .text(navcore::settings::OWN_MMSI)
            .and_then(navcore::settings::mmsi),
    );
    match Recorder::start(data) {
        Ok(recorder) => inputs.record_with(recorder),
        Err(error) => said.push(Event::NotRecording(error.to_string())),
    }
    inputs.act_with(Service::new(data));
    let mut documents = Documents::new(data.to_owned());
    documents.look(&mut inputs, &mut said);

    let cell = inputs.pipeline().cell();
    let origin = inputs.origin();
    let shared = Arc::new(Mutex::new(Shared {
        said,
        connections: Vec::new(),
        finished: false,
    }));
    // Before the engine's thread: a start that fails leaves nothing running.
    let problems = Arc::clone(&shared);
    let copies = Copies::start(data.to_owned(), copies::EVERY, move |problem| {
        lock(&problems).said.push(Event::Problem(problem));
    })
    .map_err(|error| format!("the engine could not start: {error}"))?;
    let stop = Arc::new(AtomicBool::new(false));
    let mut running = Running {
        inputs,
        documents,
        states: BTreeMap::new(),
        long_said: BTreeSet::new(),
        shared: Arc::clone(&shared),
    };
    running.publish(Said::default());
    let stopped = Arc::clone(&stop);
    let thread = std::thread::Builder::new()
        .name("engine".to_owned())
        .spawn(move || running.run(&stopped))
        .map_err(|error| format!("the engine could not start: {error}"))?;
    Ok(Handle {
        copies: Some(copies),
        cell,
        origin,
        shared,
        stop,
        thread: Some(thread),
    })
}

/// A running engine. Dropping it stops the engine and every connection.
#[derive(Debug)]
pub struct Handle {
    cell: SnapshotCell,
    origin: Instant,
    shared: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    copies: Option<Copies>,
}

impl Engine for Handle {
    fn read(&self) -> View {
        // Loaded before the clock is read, so that no value is from after the time of the read.
        let data = self.cell.load();
        View::new(data, crate::inputs::monotonic(self.origin.elapsed()))
    }

    fn connections(&self) -> Vec<Connection> {
        // What an engine that stopped last saw is not how things are.
        if self.has_failed() {
            return Vec::new();
        }
        lock(&self.shared).connections.clone()
    }

    fn notices(&self, after: u64) -> Vec<Notice> {
        lock(&self.shared)
            .said
            .kept
            .iter()
            .filter(|notice| notice.number > after)
            .cloned()
            .collect()
    }

    fn is_finished(&self) -> bool {
        lock(&self.shared).finished
    }

    fn has_failed(&self) -> bool {
        // The thread ends only when the handle is dropped, so one that has ended has panicked.
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            // A panic of the engine's thread has been printed where it happened.
            let _ = thread.join();
        }
        // After the connections are closed: a copy that is being made is waited for.
        self.copies.take();
    }
}

/// What the engine's thread shares with the handle besides the snapshot.
#[derive(Debug)]
struct Shared {
    said: Said,
    connections: Vec<Connection>,
    finished: bool,
}

/// The notices that are kept.
#[derive(Debug, Default)]
struct Said {
    kept: VecDeque<Notice>,
    /// The number of the last one.
    last: u64,
}

impl Said {
    fn push(&mut self, event: Event) {
        self.last += 1;
        if self.kept.len() >= KEPT_NOTICES {
            self.kept.pop_front();
        }
        self.kept.push_back(Notice {
            number: self.last,
            event,
        });
    }
}

/// A lock that a panic elsewhere does not take away: what is behind it is replaced whole.
fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the engine's thread has.
struct Running {
    inputs: Inputs,
    documents: Documents,
    /// By id and name: a connection that is opened anew has another id, and is spoken of afresh.
    states: BTreeMap<(ConnectionId, String), Option<State>>,
    long_said: BTreeSet<(ConnectionId, String)>,
    shared: Arc<Mutex<Shared>>,
}

impl Running {
    fn run(&mut self, stop: &AtomicBool) {
        let mut looked = Instant::now();
        while !stop.load(Ordering::Acquire) {
            self.inputs.run_once();
            let mut said = Said::default();
            self.report_states(&mut said);
            self.report_long_sentences(&mut said);
            if looked.elapsed() >= READ_EVERY {
                self.documents.look(&mut self.inputs, &mut said);
                looked = Instant::now();
            }
            self.publish(said);
        }
    }

    /// Gives the handle the connections as they are and what was said since the last time, together,
    /// so that a client that sees the engine finished has all of it.
    fn publish(&mut self, said: Said) {
        let connections = self.connections();
        let mut shared = lock(&self.shared);
        for notice in said.kept {
            shared.said.push(notice.event);
        }
        shared.connections = connections;
        shared.finished = self.inputs.is_finished();
    }

    fn connections(&self) -> Vec<Connection> {
        let statuses = self.inputs.pipeline().statuses();
        self.inputs
            .connections()
            .into_iter()
            .map(|(id, name)| {
                let index = usize::from(id);
                let status = statuses.get(index).cloned().unwrap_or_default();
                Connection {
                    name,
                    state: status.state.map(link_state),
                    down: status.down.map(down_reason),
                    lines: status.lines,
                    used: status.used,
                    not_text: status.not_text,
                    invalid: status.invalid,
                    unsupported: status.unsupported,
                    no_values: status.no_values,
                    incomplete: status.incomplete,
                    dropped: self.inputs.dropped(index),
                    over_standard: self.inputs.over_standard(index),
                }
            })
            .collect()
    }

    /// Says when a connection goes down and why.
    fn report_states(&mut self, said: &mut Said) {
        let statuses = self.inputs.pipeline().statuses();
        let open = self.inputs.connections();
        self.states.retain(|key, _| open.contains(key));
        for key in open {
            let Some(status) = statuses.get(usize::from(key.0)) else {
                continue;
            };
            if self.states.get(&key).copied().flatten() != status.state {
                if let Some(State::Disconnected(reason)) = status.state {
                    said.push(Event::Disconnected {
                        connection: key.1.clone(),
                        reason: down_reason(reason),
                    });
                }
                self.states.insert(key, status.state);
            }
        }
    }

    /// Says once for each connection that its sender breaks the standard's length (SPEC-0029).
    fn report_long_sentences(&mut self, said: &mut Said) {
        let open = self.inputs.connections();
        self.long_said.retain(|key| open.contains(key));
        for key in open {
            if self.inputs.over_standard(usize::from(key.0)) > 0 && !self.long_said.contains(&key) {
                said.push(Event::OverStandardLength {
                    connection: key.1.clone(),
                });
                self.long_said.insert(key);
            }
        }
    }
}

fn link_state(state: State) -> LinkState {
    match state {
        State::Connecting => LinkState::Connecting,
        State::Connected => LinkState::Connected,
        State::Locked(speed) => LinkState::Locked(speed),
        State::NoSignal => LinkState::NoSignal,
        State::Disconnected(reason) => LinkState::Disconnected(down_reason(reason)),
        State::Ended => LinkState::Ended,
    }
}

fn down_reason(reason: Reason) -> DownReason {
    match reason {
        Reason::OpenFailed(kind) => DownReason::OpenFailed(kind),
        Reason::Closed => DownReason::Closed,
        Reason::ReadFailed(kind) => DownReason::ReadFailed(kind),
        Reason::Silent => DownReason::Silent,
    }
}

/// The connection documents of the data directory, and what was last said about them.
struct Documents {
    data: PathBuf,
    files: Files,
    recordings: recording::documents::Files,
    actions: actions::documents::Files,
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
            recordings: recording::documents::Files::default(),
            actions: actions::documents::Files::default(),
            no_actions: false,
            connections: Vec::new(),
            unreadable: false,
            failed: BTreeSet::new(),
        }
    }

    /// Reads the directory and makes the connections what it says. A directory that cannot be read
    /// leaves them as they are.
    fn look(&mut self, inputs: &mut Inputs, said: &mut Said) {
        let failed = match read_directory(&self.data) {
            Ok(reading) => {
                let update = self.files.update(reading);
                update
                    .problems
                    .iter()
                    .for_each(|problem| said.push(Event::Problem(problem.clone())));
                self.connections = update.connections.iter().map(|c| c.id.clone()).collect();
                inputs.apply(&update.connections)
            }
            Err(error) => vec![format!("{}: {error}", self.data.display())],
        };
        for new in failed.iter().filter(|f| !self.failed.contains(*f)) {
            said.push(Event::Problem(new.clone()));
        }
        self.failed = failed.into_iter().collect();
        self.look_at_recordings(inputs, said);
        self.look_at_actions(inputs, said);
    }

    /// Reads the rule documents and makes the actions what they say. A folder that cannot be read
    /// leaves them as they are; at the start those are the built-in rules.
    fn look_at_actions(&mut self, inputs: &mut Inputs, said: &mut Said) {
        let Some(service) = inputs.actions() else {
            return;
        };
        match read_folder(&self.data, actions::documents::DIRECTORY) {
            Ok(reading) => {
                let update = self.actions.update(reading);
                update
                    .problems
                    .iter()
                    .for_each(|problem| said.push(Event::Problem(problem.clone())));
                service.configure(update.rules);
                self.no_actions = false;
            }
            Err(error) => {
                if !self.no_actions {
                    said.push(Event::Problem(format!(
                        "{}: {error}",
                        actions::documents::DIRECTORY
                    )));
                    self.no_actions = true;
                    service.configure(
                        self.actions
                            .update(actions::documents::Reading::new())
                            .rules,
                    );
                }
            }
        }
        service
            .take_problems()
            .iter()
            .for_each(|problem| said.push(Event::Problem(problem.clone())));
    }

    /// Reads the recording documents and makes the recorder what they say. A folder that cannot be
    /// read leaves it as it is; at the start that is the default recording.
    fn look_at_recordings(&mut self, inputs: &mut Inputs, said: &mut Said) {
        let Some(recorder) = inputs.recorder() else {
            return;
        };
        match read_folder(&self.data, recording::documents::DIRECTORY) {
            Ok(reading) => {
                let update = self.recordings.update(reading, &self.connections);
                update
                    .problems
                    .iter()
                    .for_each(|problem| said.push(Event::Problem(problem.clone())));
                recorder.configure(&update.recordings);
                self.unreadable = false;
            }
            Err(error) => {
                if !self.unreadable {
                    said.push(Event::Problem(format!(
                        "{}: {error}",
                        recording::documents::DIRECTORY
                    )));
                    self.unreadable = true;
                }
                if !recorder.is_configured() {
                    recorder.configure(&[recording::documents::default_recording()]);
                }
            }
        }
        recorder
            .take_problems()
            .iter()
            .for_each(|problem| said.push(Event::Problem(problem.clone())));
    }
}

#[cfg(test)]
mod tests;
