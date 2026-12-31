//! Sending the engine's alerts to the boat's instruments (SPEC-0189): which are written where and
//! when, what comes back and is left out, and the caution when it cannot.
//! Pure: writing is the caller's.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::time::Duration;

use engine_api::{
    Alert, AlertId, Condition, Details, DeviceReport, DeviceSays, Identity, Monotonic, Origin,
    Priority, Subject,
};
use ingest::output::{
    AlertFormat, AlertLevel, AlertReport, Origin as ValueOrigin, OutputGuard, OutputPolicy,
    Protocol, carried_text,
};
use navcore::alerts::{Alerts, Raise};
use transport::ConnectionId;

use super::course_output::{OUTPUT_STOPPED, Ready};

/// The producer of the caution.
const ORIGIN: Origin = Origin::Engine(Cow::Borrowed("alerts"));

/// How long after a report the next one of a live alert is written. A little under the 10 s of the
/// spec, so that the time between two ticks does not take it over.
const REPEAT: Duration = Duration::from_millis(9_500);

/// How long after the end is written it is written again.
const END_AGAIN: Duration = Duration::from_secs(10);

/// How long writing has to be well before the caution ends: longer than [`REPEAT`].
const TROUBLE_HOLDS: Duration = Duration::from_secs(11);

/// The highest number an ALR has room for.
const HIGHEST_NUMBER: u16 = 999;

/// A connection that alerts are written to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub connection: ConnectionId,
    pub formats: Vec<AlertFormat>,
}

/// What a report says of an alert.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Said {
    level: AlertLevel,
    over: bool,
    acknowledged: bool,
    silenced: bool,
    text: String,
}

/// An alert that has been given a number.
#[derive(Debug)]
struct Tracked {
    number: u16,
    revision: u8,
    said: Said,
    /// `None`: to be written at the next step.
    written: Option<Monotonic>,
    /// How many more times its end is written.
    ends: u8,
}

/// The sending of alerts of an engine.
#[derive(Debug)]
pub struct AlertOutput {
    /// `None` only if the default policy were refused, and then nothing is ever sent.
    guard: Option<OutputGuard>,
    targets: Vec<Target>,
    tracked: BTreeMap<AlertId, Tracked>,
    /// A connection that is wanted is not there.
    orphaned: bool,
    /// When something was last wrong.
    trouble: Option<Monotonic>,
    cautioned: bool,
    ready: Vec<Ready>,
}

impl Default for AlertOutput {
    fn default() -> Self {
        Self {
            guard: OutputGuard::new(OutputPolicy::default()).ok(),
            targets: Vec::new(),
            tracked: BTreeMap::new(),
            orphaned: false,
            trouble: None,
            cautioned: false,
            ready: Vec::new(),
        }
    }
}

pub(super) fn identity() -> Identity {
    Identity {
        kind: OUTPUT_STOPPED.into(),
        subject: Subject::OwnVessel,
        origin: ORIGIN,
    }
}

/// How urgent what is sent is; `None` for an alert that is not sent: a caution, or a device's.
fn level(alert: &Alert) -> Option<AlertLevel> {
    if !matches!(alert.identity.origin, Origin::Engine(_)) {
        return None;
    }
    match alert.priority {
        Priority::Emergency => Some(AlertLevel::Emergency),
        Priority::Alarm => Some(AlertLevel::Alarm),
        Priority::Warning => Some(AlertLevel::Warning),
        Priority::Caution => None,
    }
}

/// A short English text from what the alert is about.
fn worded(identity: &Identity) -> String {
    let mut words = identity.kind.replace(['.', '_', '-'], " ");
    if let Some(first) = words.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    match &identity.subject {
        Subject::OwnVessel => words,
        Subject::Source(name) | Subject::Instance(name) | Subject::Output(name) => {
            format!("{words} {name}")
        }
        Subject::Target(mmsi) => format!("{words} {mmsi:09}"),
    }
}

impl AlertOutput {
    /// Chooses where alerts go. `orphaned` says that a wanted connection is not open.
    pub fn choose(&mut self, targets: Vec<Target>, orphaned: bool) {
        self.orphaned = orphaned;
        if self.targets == targets {
            return;
        }
        self.targets = targets;
        // Whatever is new has heard nothing yet.
        for tracked in self.tracked.values_mut() {
            tracked.written = None;
        }
        if self.targets.is_empty() {
            self.tracked.clear();
            self.ready.clear();
        }
    }

    /// Forgets a connection that is gone: its id may be given to another.
    pub fn removed(&mut self, connection: ConnectionId) {
        let wanted = self.targets.len();
        self.targets
            .retain(|target| target.connection != connection);
        self.orphaned |= self.targets.len() != wanted;
        self.ready.retain(|ready| ready.connection != connection);
    }

    /// The connections that are written to.
    pub fn connections(&self) -> impl Iterator<Item = ConnectionId> + '_ {
        self.targets.iter().map(|target| target.connection)
    }

    /// Writes what is due of the alerts in `list`, and raises or ends the caution. Nothing is written
    /// while a log is replayed.
    pub fn step(&mut self, replaying: bool, alerts: &mut Alerts, now: Monotonic) {
        if replaying {
            self.tracked.clear();
        } else if !self.targets.is_empty() {
            let list = alerts.cell().load();
            self.follow(&list);
            self.write(now);
        }
        self.judge(alerts, now);
    }

    /// Takes in what has happened to the alerts.
    fn follow(&mut self, list: &[Alert]) {
        for alert in list {
            let Some(level) = level(alert) else { continue };
            let over = alert.condition == Condition::Ended;
            let said = Said {
                level,
                over,
                acknowledged: alert.acknowledged.is_some(),
                silenced: alert.silence.is_some(),
                text: worded(&alert.identity),
            };
            match self.tracked.get_mut(&alert.id) {
                // Once over, only its return is news.
                Some(tracked) if tracked.said.over && over => {}
                Some(tracked) if tracked.said != said => {
                    tracked.ends = if over { 2 } else { 0 };
                    tracked.said = said;
                    tracked.revision = tracked.revision % 99 + 1;
                    tracked.written = None;
                }
                Some(_) => {}
                // What ended before it was ever written is not news.
                None if over => {}
                None => {
                    let taken = |n: &u16| self.tracked.values().any(|t| t.number == *n);
                    let Some(number) = (1..=HIGHEST_NUMBER).find(|n| !taken(n)) else {
                        continue;
                    };
                    let tracked = Tracked {
                        number,
                        revision: 1,
                        said,
                        written: None,
                        ends: 0,
                    };
                    self.tracked.insert(alert.id, tracked);
                }
            }
        }
        // One that is gone from the list, or is now a caution, has ended for the instruments.
        for (id, tracked) in &mut self.tracked {
            let kept = list.iter().any(|a| a.id == *id && level(a).is_some());
            if !kept && !tracked.said.over {
                tracked.said.over = true;
                tracked.ends = 2;
                tracked.written = None;
            }
        }
    }

    fn write(&mut self, now: Monotonic) {
        let Some(guard) = &self.guard else { return };
        let ready = &mut self.ready;
        let targets = &self.targets;
        self.tracked.retain(|_, tracked| {
            let wait = if tracked.said.over { END_AGAIN } else { REPEAT };
            if tracked.written.is_some_and(|at| now.since(at) < wait) {
                return true;
            }
            let report = AlertReport {
                number: tracked.number,
                level: tracked.said.level,
                over: tracked.said.over,
                acknowledged: tracked.said.acknowledged,
                silenced: tracked.said.silenced,
                revision: tracked.revision,
                text: &tracked.said.text,
            };
            for target in targets {
                for &format in &target.formats {
                    let outgoing = guard.submit_alert(format, ValueOrigin::Engine, &report);
                    ready.extend(
                        outgoing
                            .unwrap_or_default()
                            .into_iter()
                            .map(|outgoing| Ready {
                                connection: target.connection,
                                outgoing,
                            }),
                    );
                }
            }
            tracked.written = Some(now);
            if tracked.said.over {
                tracked.ends = tracked.ends.saturating_sub(1);
                return tracked.ends > 0;
            }
            true
        });
    }

    fn judge(&mut self, alerts: &mut Alerts, now: Monotonic) {
        if self.orphaned {
            self.trouble = Some(now);
        }
        let wrong = self.trouble.is_some_and(|at| now.since(at) < TROUBLE_HOLDS);
        if alerts.restored(&identity()) {
            // Judged once there has been time for the trouble to show again (SPEC-0214).
            if !wrong && now.since(alerts.restored_at()) < TROUBLE_HOLDS {
                return;
            }
            self.cautioned = !wrong;
        }
        if wrong == self.cautioned {
            return;
        }
        self.cautioned = wrong;
        if wrong {
            let raise = Raise {
                identity: identity(),
                priority: Priority::Caution,
                details: Details::default(),
            };
            alerts.raise(raise, now);
        } else {
            alerts.end(&identity(), now);
        }
    }

    /// What is to be written since the last call.
    pub fn take(&mut self) -> Vec<Ready> {
        std::mem::take(&mut self.ready)
    }

    /// Says that a report could not be handed to its connection or written.
    pub fn unsent(&mut self, now: Monotonic) {
        if !self.targets.is_empty() {
            self.trouble = Some(now);
        }
    }

    /// Whether what a device reports is what was written here, come back on any connection: all of
    /// NMEA 2000 may be one bus, and a multiplexer may give a sentence back anywhere.
    pub fn is_echo(&self, report: &DeviceReport) -> bool {
        // The talker of what is written, or the fields of the message, which gives no ISO NAME.
        let protocol = match report.about.as_str() {
            "alr" | "alf::" if report.device.ends_with(":EC") => Protocol::Nmea0183,
            "0/0/0/0/-" => Protocol::Nmea2000,
            _ => return false,
        };
        let written = self
            .targets
            .iter()
            .any(|target| target.formats.iter().any(|f| f.protocol() == protocol));
        // A text that is not ours is another device's alert with the same number.
        let text = match &report.says {
            DeviceSays::Active { text, .. } => text.as_deref(),
            DeviceSays::Text(text) => Some(text.as_str()),
            _ => None,
        };
        written
            && self.tracked.values().any(|tracked| {
                u32::from(tracked.number) == report.number
                    && text.is_none_or(|heard| carried_text(&tracked.said.text).starts_with(heard))
            })
    }
}

#[cfg(test)]
mod tests;
