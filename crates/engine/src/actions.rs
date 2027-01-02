//! Runs the actions on alert changes (SPEC-0101). A program that is started runs beside the engine,
//! which only looks whether it has ended, so a slow one delays nothing.

pub mod documents;

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

use engine_api::Monotonic;
use engine_api::{Alert, AlertId, Change, Condition, Priority, Subject, Transition};
use navcore::actions::{
    ACTION_FAILED, Action, Actions, Due, Rule, UNDELIVERED, asks, failure, undelivered_alert,
};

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

/// An application's player of a tone, given the alert's priority and the tone's file. It starts
/// the sound and returns (SPEC-0345).
pub type SoundPlayer = Arc<dyn Fn(Priority, &Path) -> Result<(), String> + Send + Sync>;

/// The actions of an engine: the rules, what is running, and the alerts about both.
#[derive(Debug)]
pub struct Service {
    actions: Actions,
    rules: Vec<Rule>,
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
            rules: Vec::new(),
            runner: Runner {
                player: Player::default(),
                sounds,
                limit,
                slots: BTreeMap::new(),
                ended: Vec::new(),
                stopped: Vec::new(),
                arrivals: 0,
                skipped: 0,
            },
            said: BTreeSet::new(),
            problems,
        }
    }

    /// Takes the rules that are in force.
    pub fn configure(&mut self, rules: Vec<Rule>) {
        // What an old form of a rule runs is stopped, and its failure is not the new one's.
        let changed: Vec<String> = self
            .rules
            .iter()
            .filter(|old| !rules.contains(old))
            .map(|old| old.id.clone())
            .collect();
        self.runner.cancel(&changed);
        for rule in &changed {
            self.said.remove(rule);
        }
        self.rules.clone_from(&rules);
        self.actions.set_rules(rules);
    }

    /// Plays the sounds with the application's player.
    pub fn play_with(&mut self, player: SoundPlayer) {
        self.runner.player = Player(Some(player));
    }

    /// Runs that were due and never started.
    #[cfg_attr(
        not(all(test, unix)),
        expect(dead_code, reason = "read by the Unix tests; no client operation yet")
    )]
    pub fn skipped(&self) -> u64 {
        self.runner.skipped
    }

    /// Looks at what ended, raises and ends the alerts about actions, and starts what is due.
    pub fn step(&mut self, pipeline: &mut Pipeline, now: Monotonic) -> Vec<Transition> {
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
        let mut dues = match pipeline.take_restored() {
            Some(restored) => self.actions.announce(&restored, now),
            None => Vec::new(),
        };
        dues.extend(self.actions.observe(&transitions, &alerts, now));
        for due in dues {
            self.runner.run(due);
        }
        self.runner.forget(&alerts);
        self.runner.start_waiting();
        transitions
    }

    /// Makes the alerts about actions what is so.
    fn tell(&mut self, pipeline: &mut Pipeline, now: Monotonic) {
        let alerts = pipeline.alerts().load();
        let failed: BTreeSet<&str> = self.actions.failed().collect();
        for alert in alerts.iter().filter(|a| a.condition != Condition::Ended) {
            if alert.identity.kind == ACTION_FAILED
                && matches!(&alert.identity.subject, Subject::Output(id) if !failed.contains(&**id)
                    // Restored, it is over only once the rule has been tried again (SPEC-0214).
                    && !(pipeline.alert_restored(&alert.identity) && self.actions.untried(id)))
            {
                pipeline.end(&alert.identity, now);
            }
        }
        for rule in failed {
            pipeline.raise(failure(rule), now);
        }
        if self.actions.undelivered(&pipeline.alerts().load()) {
            pipeline.raise(undelivered_alert(), now);
        } else if alerts.iter().any(|a| a.identity.kind == UNDELIVERED)
            && !(pipeline.alert_restored(&undelivered_alert().identity)
                && self.actions.undelivered_untold(&pipeline.alerts().load()))
        {
            pipeline.end(&undelivered_alert().identity, now);
        }
    }

    /// What is to be told to the crew since the last call.
    pub fn take_problems(&mut self) -> Vec<String> {
        std::mem::take(&mut self.problems)
    }
}

/// A run that goes on.
#[derive(Debug)]
struct Run {
    child: Child,
    started: Instant,
}

/// The runs of one rule: at most one goes on, and one waits for each alert.
#[derive(Debug, Default)]
struct Slot {
    run: Option<Run>,
    /// By alert, each with its place in the order of arrival.
    waiting: BTreeMap<AlertId, (u64, Due)>,
}

/// The application's player, if it gave one.
#[derive(Default)]
pub(crate) struct Player(pub(crate) Option<SoundPlayer>);

impl std::fmt::Debug for Player {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() { "given" } else { "none" })
    }
}

/// Starts programs, one at a time for each rule.
#[derive(Debug)]
struct Runner {
    /// The application's player, which comes before the system's.
    player: Player,
    sounds: PathBuf,
    limit: Duration,
    slots: BTreeMap<String, Slot>,
    /// Runs that could not be started.
    ended: Vec<(String, Result<(), String>)>,
    /// Programs that were stopped and have not ended yet.
    stopped: Vec<Child>,
    arrivals: u64,
    /// Runs that were due and were never started, because a newer one took their place or because
    /// their alert no longer asked.
    skipped: u64,
}

impl Runner {
    fn run(&mut self, due: Due) {
        self.arrivals = self.arrivals.saturating_add(1);
        let slot = self.slots.entry(due.rule.clone()).or_default();
        match slot.waiting.entry(due.alert.id) {
            Entry::Vacant(place) => {
                place.insert((self.arrivals, due));
            }
            Entry::Occupied(mut place) => {
                self.skipped = self.skipped.saturating_add(1);
                // It keeps its place in the order. A repeat does not take the place of news.
                if !due.repeat || place.get().1.repeat {
                    place.get_mut().1 = due;
                }
            }
        }
    }

    /// Drops the waiting runs that call for alerts that no longer ask.
    fn forget(&mut self, alerts: &[Alert]) {
        for slot in self.slots.values_mut() {
            let before = slot.waiting.len();
            slot.waiting.retain(|id, (_, due)| {
                !due.calls() || alerts.iter().any(|a| a.id == *id && asks(a))
            });
            let dropped = u64::try_from(before - slot.waiting.len()).unwrap_or(u64::MAX);
            self.skipped = self.skipped.saturating_add(dropped);
        }
    }

    /// Stops what these rules run and drops what waits for them.
    fn cancel(&mut self, rules: &[String]) {
        for rule in rules {
            if let Some(run) = self.slots.remove(rule).and_then(|slot| slot.run) {
                self.stop(run.child);
            }
            self.ended.retain(|(ended, _)| ended != rule);
        }
    }

    /// Stops a program and all that it started. It is reaped later, so that one that is slow to
    /// die delays nothing.
    fn stop(&mut self, mut child: Child) {
        kill(&mut child);
        self.stopped.push(child);
    }

    /// Starts the most urgent waiting run of each rule that runs nothing.
    fn start_waiting(&mut self) {
        let free: Vec<String> = self
            .slots
            .iter()
            .filter(|(_, slot)| slot.run.is_none())
            .map(|(rule, _)| rule.clone())
            .collect();
        for rule in free {
            let next = self.slots.get_mut(&rule).and_then(|slot| {
                let id = slot
                    .waiting
                    .iter()
                    .min_by_key(|(_, (arrival, due))| (due.alert.priority, *arrival))
                    .map(|(id, _)| *id)?;
                slot.waiting.remove(&id)
            });
            let Some((_, due)) = next else {
                self.slots.remove(&rule);
                continue;
            };
            match self.start(&due) {
                Ok(None) => self.ended.push((rule, Ok(()))),
                Ok(Some(child)) => {
                    if let Some(slot) = self.slots.get_mut(&rule) {
                        let started = Instant::now();
                        slot.run = Some(Run { child, started });
                    }
                }
                Err(why) => self.ended.push((rule, Err(why))),
            }
        }
    }

    /// Starts what a run asks for; `None` when it is done at once.
    fn start(&self, due: &Due) -> Result<Option<Child>, String> {
        if let (Action::Sound, Some(player)) = (&due.action, &self.player.0) {
            let tone = tone_file(&self.sounds, due.alert.priority);
            return player(due.alert.priority, &tone).map(|()| None);
        }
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
                tell_program(&mut command, &due.alert, due.change);
                command
            }
        };
        // A group of its own, so that what it starts can be stopped with it.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(Some)
            .map_err(|error| error.to_string())
    }

    /// The runs that ended since the last call, each by its rule.
    fn poll(&mut self) -> Vec<(String, Result<(), String>)> {
        self.stopped
            .retain_mut(|child| matches!(child.try_wait(), Ok(None)));
        let mut ended = std::mem::take(&mut self.ended);
        let mut late = Vec::new();
        for (rule, slot) in &mut self.slots {
            let Some(run) = &mut slot.run else { continue };
            let result = match run.child.try_wait() {
                Ok(Some(status)) if status.success() => Ok(()),
                Ok(Some(status)) => Err(status.to_string()),
                Ok(None) if run.started.elapsed() < self.limit => continue,
                Ok(None) => {
                    late.extend(slot.run.take().map(|run| run.child));
                    ended.push((rule.clone(), Err("stopped: it took too long".to_owned())));
                    continue;
                }
                Err(error) => Err(error.to_string()),
            };
            slot.run = None;
            ended.push((rule.clone(), result));
        }
        for child in late {
            self.stop(child);
        }
        ended
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        for run in self.slots.values_mut().filter_map(|slot| slot.run.as_mut()) {
            kill(&mut run.child);
        }
    }
}

/// Kills a program and, where there are process groups, all that it started.
fn kill(child: &mut Child) {
    // The system's `kill` reaches a group without unsafe code.
    #[cfg(unix)]
    if matches!(child.try_wait(), Ok(None)) {
        let group = format!("-{}", child.id());
        let _ = Command::new("kill")
            .args(["-s", "KILL", "--", &group])
            .stderr(Stdio::null())
            .status();
    }
    // It may have ended just now, so that there is nothing to kill.
    let _ = child.kill();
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
        .env("ALERT_KIND", &*alert.identity.kind)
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

#[cfg(test)]
mod run_tests;
#[cfg(test)]
mod tests;
