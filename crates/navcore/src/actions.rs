//! Which actions are due on alert changes (SPEC-0101). Pure: rules, transitions and a time go in,
//! and what is to be run comes out; running it is the engine's.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::alerts::{self, Raise};
use engine_api::Monotonic;
use engine_api::{
    Alert, AlertId, Change, Condition, Details, Identity, Origin, Priority, Subject, Transition,
};

/// The kind of the caution for a rule whose last run failed.
pub const ACTION_FAILED: &str = "action.failed";

/// The kind of the warning for an alarm that no rule can deliver.
pub const UNDELIVERED: &str = "alert.undelivered";

/// The id of the built-in rule for emergencies and alarms.
pub const DEFAULT_URGENT: &str = "default-urgent";

/// The id of the built-in rule for warnings.
pub const DEFAULT_WARNING: &str = "default-warning";

/// The producer of the alerts about actions.
const ACTIONS: Origin = Origin::Engine(Cow::Borrowed(alerts::ACTIONS));

/// What a rule does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Plays the tone of the alert's priority.
    Sound,
    /// Starts this program with these arguments.
    Command(Vec<String>),
}

/// What sort of thing an alert is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubjectKind {
    /// This vessel.
    OwnVessel,
    /// A source of data.
    Source,
    /// Another station.
    Target,
    /// A device or an engine instance.
    Instance,
    /// An output of the engine.
    Output,
}

impl SubjectKind {
    fn of(subject: &Subject) -> Self {
        match subject {
            Subject::OwnVessel => Self::OwnVessel,
            Subject::Source(_) => Self::Source,
            Subject::Target(_) => Self::Target,
            Subject::Instance(_) => Self::Instance,
            Subject::Output(_) => Self::Output,
        }
    }
}

/// Which alerts, and what to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    /// The name of its file.
    pub id: String,
    /// What the crew calls it.
    pub label: String,
    /// Whether it runs.
    pub enabled: bool,
    /// The priorities it takes; all when there is no list.
    pub priorities: Option<Vec<Priority>>,
    /// The kinds it takes, or their start up to a dot; all when there is no list.
    pub kinds: Option<Vec<String>>,
    /// The subjects it takes; all when there is no list.
    pub subjects: Option<Vec<SubjectKind>>,
    /// The transitions it runs on.
    pub on: Vec<Change>,
    /// What it does.
    pub action: Action,
    /// How often it runs again while the alert asks for attention.
    pub repeat: Option<Duration>,
}

impl Rule {
    fn matches(&self, alert: &Alert) -> bool {
        let kind: &str = &alert.identity.kind;
        self.enabled
            && self
                .priorities
                .as_ref()
                .is_none_or(|list| list.contains(&alert.priority))
            && self.kinds.as_ref().is_none_or(|list| {
                list.iter()
                    .any(|k| k == kind || (k.ends_with('.') && kind.starts_with(k.as_str())))
            })
            && self
                .subjects
                .as_ref()
                .is_none_or(|list| list.contains(&SubjectKind::of(&alert.identity.subject)))
            && !(kind == ACTION_FAILED
                && matches!(&alert.identity.subject, Subject::Output(id) if **id == *self.id))
    }
}

/// The transitions of a rule that names none.
pub fn default_on() -> Vec<Change> {
    vec![
        Change::Raised,
        Change::Returned,
        Change::Escalated,
        Change::SilenceEnded,
        Change::Worsened,
    ]
}

/// The rules that run when no file has their id.
pub fn default_rules() -> Vec<Rule> {
    let sound = |id: &str, priorities: Vec<Priority>, seconds| Rule {
        id: id.to_owned(),
        label: id.to_owned(),
        enabled: true,
        priorities: Some(priorities),
        kinds: None,
        subjects: None,
        on: default_on(),
        action: Action::Sound,
        repeat: Some(Duration::from_secs(seconds)),
    };
    vec![
        sound(
            DEFAULT_URGENT,
            vec![Priority::Emergency, Priority::Alarm],
            5,
        ),
        sound(DEFAULT_WARNING, vec![Priority::Warning], 60),
    ]
}

/// The alert that says a rule's last run failed.
pub fn failure(rule: &str) -> Raise {
    Raise {
        identity: Identity {
            kind: ACTION_FAILED.into(),
            subject: Subject::Output(rule.into()),
            origin: ACTIONS,
        },
        priority: Priority::Caution,
        details: Details::default(),
    }
}

/// The alert that says an alarm cannot be delivered.
pub fn undelivered_alert() -> Raise {
    Raise {
        identity: Identity {
            kind: UNDELIVERED.into(),
            subject: Subject::OwnVessel,
            origin: ACTIONS,
        },
        priority: Priority::Warning,
        details: Details::default(),
    }
}

/// One run that is due.
#[derive(Debug, Clone, PartialEq)]
pub struct Due {
    /// The rule's id.
    pub rule: String,
    /// What it does.
    pub action: Action,
    /// The transition that it runs for.
    pub change: Change,
    /// The alert as it was then.
    pub alert: Alert,
    /// Whether this is a repeat, and not news.
    pub repeat: bool,
}

impl Due {
    /// Whether the run asks for attention, so that it is pointless once the alert no longer does.
    pub fn calls(&self) -> bool {
        self.repeat
            || matches!(
                self.change,
                Change::Raised
                    | Change::Returned
                    | Change::Escalated
                    | Change::SilenceEnded
                    | Change::Worsened
                    | Change::Updated
                    | Change::Unknown
            )
    }
}

impl Due {
    fn new(rule: &Rule, change: Change, alert: &Alert) -> Self {
        Self {
            rule: rule.id.clone(),
            action: rule.action.clone(),
            change,
            alert: alert.clone(),
            repeat: false,
        }
    }
}

/// When a repeating rule runs again for one alert.
#[derive(Debug, Clone, Copy)]
struct Repeat {
    next: Monotonic,
    change: Change,
}

/// Whether an alert asks for attention: nobody took it, nothing quietens it and it is not over.
pub fn asks(alert: &Alert) -> bool {
    alert.acknowledged.is_none() && alert.silence.is_none() && alert.condition != Condition::Ended
}

/// The rules and what they are in the middle of.
#[derive(Debug, Default)]
pub struct Actions {
    rules: Vec<Rule>,
    repeats: BTreeMap<(String, AlertId), Repeat>,
    failed: BTreeSet<String>,
    /// The rules that have had a run since they were taken.
    ran: BTreeSet<String>,
}

impl Actions {
    /// Takes the rules that are in force. What is known of a rule that changed or went is forgotten.
    pub fn set_rules(&mut self, rules: Vec<Rule>) {
        let same: BTreeSet<&str> = rules
            .iter()
            .filter(|rule| rule.enabled && self.rules.contains(rule))
            .map(|rule| rule.id.as_str())
            .collect();
        self.repeats.retain(|(id, _), _| same.contains(id.as_str()));
        self.failed.retain(|id| same.contains(id.as_str()));
        self.ran.retain(|id| same.contains(id.as_str()));
        self.rules = rules;
    }

    /// What is due: for these transitions, and for the repeats whose time has come. `alerts` is the
    /// list as it is now.
    pub fn observe(
        &mut self,
        transitions: &[Transition],
        alerts: &[Alert],
        now: Monotonic,
    ) -> Vec<Due> {
        let mut due = Vec::new();
        for Transition { change, alert, .. } in transitions {
            let change = *change;
            if change == Change::SilenceEnded {
                for ((_, id), repeat) in &mut self.repeats {
                    if *id == alert.id {
                        repeat.next = now;
                    }
                }
            }
            for rule in &self.rules {
                if !rule.matches(alert) || !rule.on.contains(&change) {
                    continue;
                }
                due.push(Due::new(rule, change, alert));
                if let Some(every) = rule.repeat {
                    let next = now.plus(every);
                    self.repeats
                        .insert((rule.id.clone(), alert.id), Repeat { next, change });
                }
            }
        }
        // What is gone is not repeated.
        self.repeats
            .retain(|(_, id), _| alerts.iter().any(|a| a.id == *id));
        for rule in &self.rules {
            let Some(every) = rule.repeat else { continue };
            for alert in alerts {
                let key = (rule.id.clone(), alert.id);
                if !rule.matches(alert) {
                    self.repeats.remove(&key);
                    continue;
                }
                if !asks(alert) {
                    continue;
                }
                let next = now.plus(every);
                match self.repeats.get_mut(&key) {
                    Some(repeat) if now >= repeat.next => {
                        repeat.next = next;
                        due.push(Due {
                            repeat: true,
                            ..Due::new(rule, repeat.change, alert)
                        });
                    }
                    Some(_) => {}
                    None if rule.on.contains(&Change::Raised) => {
                        let change = Change::Raised;
                        self.repeats.insert(key, Repeat { next, change });
                        due.push(Due::new(rule, change, alert));
                    }
                    None => {}
                }
            }
        }
        due
    }

    /// Takes how a run of a rule went.
    pub fn result(&mut self, rule: &str, succeeded: bool) {
        self.ran.insert(rule.to_owned());
        if succeeded {
            self.failed.remove(rule);
        } else if self.rules.iter().any(|r| r.id == rule) {
            self.failed.insert(rule.to_owned());
        }
    }

    /// The rules whose last run failed.
    pub fn failed(&self) -> impl Iterator<Item = &str> {
        self.failed.iter().map(String::as_str)
    }

    /// What is due for the alerts that are there after a restart: each that asks is announced as a
    /// new one is (SPEC-0214).
    pub fn announce(&mut self, alerts: &[Alert], now: Monotonic) -> Vec<Due> {
        let mut due = Vec::new();
        for alert in alerts.iter().filter(|alert| asks(alert)) {
            let change = Change::Raised;
            for rule in &self.rules {
                if !rule.matches(alert) || !rule.on.contains(&change) {
                    continue;
                }
                due.push(Due::new(rule, change, alert));
                if let Some(every) = rule.repeat {
                    let next = now.plus(every);
                    self.repeats
                        .insert((rule.id.clone(), alert.id), Repeat { next, change });
                }
            }
        }
        due
    }

    /// Whether an enabled rule of this id has not run yet, so that nothing is known of whether it
    /// fails.
    pub fn untried(&self, rule: &str) -> bool {
        !self.ran.contains(rule) && self.rules.iter().any(|r| r.enabled && r.id == rule)
    }

    /// Whether an alert that is urgent and asks has a rule that has not run yet.
    pub fn undelivered_untold(&self, alerts: &[Alert]) -> bool {
        alerts.iter().any(|alert| {
            alert.priority <= Priority::Alarm
                && alert.identity.kind != UNDELIVERED
                && asks(alert)
                && self
                    .rules
                    .iter()
                    .any(|rule| rule.matches(alert) && self.untried(&rule.id))
        })
    }

    /// Whether an emergency or alarm asks for attention and no rule can give it.
    pub fn undelivered(&self, alerts: &[Alert]) -> bool {
        alerts.iter().any(|alert| {
            alert.priority <= Priority::Alarm
                && alert.identity.kind != UNDELIVERED
                && asks(alert)
                && !self.rules.iter().any(|rule| {
                    rule.matches(alert)
                        && rule.on.contains(&Change::Raised)
                        && !self.failed.contains(&rule.id)
                })
        })
    }
}

#[cfg(test)]
mod tests;
