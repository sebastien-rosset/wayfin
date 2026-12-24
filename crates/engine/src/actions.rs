//! Runs the actions on alert changes (SPEC-0101). A program that is started runs beside the engine,
//! which only looks whether it has ended, so a slow one delays nothing.

pub mod documents;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use navcore::actions::{
    ACTION_FAILED, Action, Actions, Due, Rule, UNDELIVERED, failure, undelivered_alert,
};
use navcore::alerts::{Alert, Change, Condition, Priority, Subject};
use navcore::store::Monotonic;

use crate::inputs::Pipeline;

/// How long a run may take.
const LIMIT: Duration = Duration::from_secs(30);

/// The folder of the tones in the data directory.
const SOUNDS: &str = "sounds";

/// Samples of a tone in a second.
const RATE: u32 = 8000;

/// The program that plays a file, and its arguments before the file.
#[cfg(target_os = "linux")]
const PLAYER: Option<(&str, &[&str])> = Some(("aplay", &["-q"]));
#[cfg(target_os = "macos")]
const PLAYER: Option<(&str, &[&str])> = Some(("afplay", &[]));
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
const PLAYER: Option<(&str, &[&str])> = None;

/// The actions of an engine: the rules, what is running, and the alerts about both.
#[derive(Debug)]
pub struct Service {
    actions: Actions,
    runner: Runner,
    /// The rules whose failure was said.
    said: BTreeSet<String>,
    problems: Vec<String>,
}

impl Service {
    /// Actions for the engine of this data directory, with no rules yet.
    pub fn new(data: &Path) -> Self {
        Self::with_limit(data, LIMIT)
    }

    /// [`Service::new`] with another limit on the time of a run.
    pub fn with_limit(data: &Path, limit: Duration) -> Self {
        let sounds = data.join(SOUNDS);
        let problems = write_tones(&sounds)
            .err()
            .map(|error| format!("{}: {error}", sounds.display()))
            .into_iter()
            .collect();
        Self {
            actions: Actions::default(),
            runner: Runner {
                sounds,
                limit,
                slots: BTreeMap::new(),
                ended: Vec::new(),
            },
            said: BTreeSet::new(),
            problems,
        }
    }

    /// Takes the rules that are in force.
    pub fn configure(&mut self, rules: Vec<Rule>) {
        self.actions.set_rules(rules);
    }

    /// Looks at what ended, raises and ends the alerts about actions, and starts what is due.
    pub fn step(&mut self, pipeline: &mut Pipeline, now: Monotonic) {
        for (rule, result) in self.runner.poll() {
            self.actions.result(&rule, result.is_ok());
            match result {
                Ok(()) => {
                    self.said.remove(&rule);
                }
                Err(why) => {
                    if self.said.insert(rule.clone()) {
                        self.problems.push(format!("action {rule}: {why}"));
                    }
                }
            }
        }
        self.tell(pipeline, now);
        let transitions = pipeline.drain_alert_transitions();
        let alerts = pipeline.alerts().load();
        for due in self.actions.observe(&transitions, &alerts, now) {
            self.runner.run(due);
        }
    }

    /// Makes the alerts about actions what is so.
    fn tell(&mut self, pipeline: &mut Pipeline, now: Monotonic) {
        let alerts = pipeline.alerts().load();
        let failed: BTreeSet<&str> = self.actions.failed().collect();
        for alert in alerts.iter().filter(|a| a.condition != Condition::Ended) {
            if alert.identity.kind == ACTION_FAILED
                && matches!(&alert.identity.subject, Subject::Output(id) if !failed.contains(&**id))
            {
                pipeline.end(&alert.identity, now);
            }
        }
        for rule in failed {
            pipeline.raise(failure(rule), now);
        }
        if self.actions.undelivered(&pipeline.alerts().load()) {
            pipeline.raise(undelivered_alert(), now);
        } else if alerts.iter().any(|a| a.identity.kind == UNDELIVERED) {
            pipeline.end(&undelivered_alert().identity, now);
        }
    }

    /// What is to be told to the crew since the last call.
    pub fn take_problems(&mut self) -> Vec<String> {
        std::mem::take(&mut self.problems)
    }
}

/// What one rule is running, and what waits for it.
#[derive(Debug)]
struct Slot {
    child: Child,
    started: Instant,
    /// The newest run that was due meanwhile.
    next: Option<Due>,
}

/// Starts programs, one at a time for each rule.
#[derive(Debug)]
struct Runner {
    sounds: PathBuf,
    limit: Duration,
    slots: BTreeMap<String, Slot>,
    /// Runs that could not be started.
    ended: Vec<(String, Result<(), String>)>,
}

impl Runner {
    fn run(&mut self, due: Due) {
        if let Some(slot) = self.slots.get_mut(&due.rule) {
            slot.next = Some(due);
            return;
        }
        match self.start(&due) {
            Ok(child) => {
                let slot = Slot {
                    child,
                    started: Instant::now(),
                    next: None,
                };
                self.slots.insert(due.rule, slot);
            }
            Err(why) => self.ended.push((due.rule, Err(why))),
        }
    }

    fn start(&self, due: &Due) -> Result<Child, String> {
        let mut command = match &due.action {
            Action::Sound => {
                let (player, arguments) = PLAYER.ok_or("no sound player on this system")?;
                let mut command = Command::new(player);
                command
                    .args(arguments)
                    .arg(tone_file(&self.sounds, due.alert.priority));
                command
            }
            Action::Command(words) => {
                let (program, arguments) = words.split_first().ok_or("no program")?;
                let mut command = Command::new(program);
                command.args(arguments);
                command
            }
        };
        tell_program(&mut command, &due.alert, due.change);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| error.to_string())
    }

    /// The runs that ended since the last call, each by its rule.
    fn poll(&mut self) -> Vec<(String, Result<(), String>)> {
        let mut ended = std::mem::take(&mut self.ended);
        let mut over = Vec::new();
        for (rule, slot) in &mut self.slots {
            let result = match slot.child.try_wait() {
                Ok(Some(status)) if status.success() => Ok(()),
                Ok(Some(status)) => Err(status.to_string()),
                Ok(None) if slot.started.elapsed() < self.limit => continue,
                Ok(None) => {
                    // It may have ended just now, so that there is nothing to kill.
                    let _ = slot.child.kill();
                    let _ = slot.child.wait();
                    Err("stopped: it took too long".to_owned())
                }
                Err(error) => Err(error.to_string()),
            };
            over.push((rule.clone(), result));
        }
        for (rule, result) in over {
            let next = self.slots.remove(&rule).and_then(|slot| slot.next);
            ended.push((rule, result));
            if let Some(due) = next {
                self.run(due);
            }
        }
        ended
    }
}

/// The alert, in the environment of the program. A sender's text is never an argument.
fn tell_program(command: &mut Command, alert: &Alert, change: Change) {
    let subject = match &alert.identity.subject {
        Subject::OwnVessel => "own-vessel".to_owned(),
        Subject::Source(name) => format!("source:{name}"),
        Subject::Target(mmsi) => format!("target:{mmsi}"),
        Subject::Instance(name) => format!("instance:{name}"),
        Subject::Output(name) => format!("output:{name}"),
    };
    let condition = match alert.condition {
        Condition::Active => "active",
        Condition::Ended => "ended",
        Condition::Unknown => "unknown",
    };
    command
        .env("ALERT_ID", alert.id.0.to_string())
        .env("ALERT_KIND", alert.identity.kind)
        // A name that holds a NUL cannot be in an environment; the run then fails and is told.
        .env("ALERT_SUBJECT", subject)
        .env("ALERT_PRIORITY", priority_name(alert.priority))
        .env("ALERT_CONDITION", condition)
        .env("ALERT_TRANSITION", documents::change_name(change));
}

fn priority_name(priority: Priority) -> &'static str {
    match priority {
        Priority::Emergency => "emergency",
        Priority::Alarm => "alarm",
        Priority::Warning => "warning",
        Priority::Caution => "caution",
    }
}

fn tone_file(sounds: &Path, priority: Priority) -> PathBuf {
    sounds.join(format!("{}.wav", priority_name(priority)))
}

/// Writes the tone of each priority.
fn write_tones(sounds: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(sounds)?;
    for (priority, beeps, pitch) in [
        (Priority::Emergency, 4, 1200),
        (Priority::Alarm, 3, 900),
        (Priority::Warning, 2, 700),
        (Priority::Caution, 1, 500),
    ] {
        std::fs::write(tone_file(sounds, priority), tone(beeps, pitch))?;
    }
    Ok(())
}

/// A WAV file, 16 bits and one channel, of this many square beeps of this pitch.
fn tone(beeps: u32, pitch: u32) -> Vec<u8> {
    // A fifth of a second of sound, then a tenth of silence.
    let (on, period) = (RATE / 5, RATE * 3 / 10);
    let samples = beeps * period;
    let size = samples * 2;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + size).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes()); // PCM
    bytes.extend(1u16.to_le_bytes()); // one channel
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * 2).to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(size.to_le_bytes());
    for n in 0..samples {
        let level: i16 = match (n % period < on, (n * pitch * 2 / RATE) % 2) {
            (false, _) => 0,
            (true, 0) => 12_000,
            (true, _) => -12_000,
        };
        bytes.extend(level.to_le_bytes());
    }
    bytes
}
