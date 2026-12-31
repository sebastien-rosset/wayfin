//! Rule documents (SPEC-0101): one file for each rule in the data directory, and the built-in rules
//! that run without one. Pure but for what [`crate::inputs::documents`] reads.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use config::document::DocumentType;
use config::reference::Doc;
use config::{Kind as Holds, Literal};
use engine_api::{Change, Priority};
use navcore::actions::{Action, Rule, SubjectKind, default_on, default_rules};

pub use crate::inputs::documents::Reading;
use crate::inputs::documents::{MAX_DOCUMENTS, Settled, field, label, or, required, text};

/// The folder of the documents in the data directory.
pub const DIRECTORY: &str = "actions";

const PRIORITIES: [(&str, Priority); 4] = [
    ("emergency", Priority::Emergency),
    ("alarm", Priority::Alarm),
    ("warning", Priority::Warning),
    ("caution", Priority::Caution),
];

const SUBJECTS: [(&str, SubjectKind); 5] = [
    ("own-vessel", SubjectKind::OwnVessel),
    ("source", SubjectKind::Source),
    ("target", SubjectKind::Target),
    ("instance", SubjectKind::Instance),
    ("output", SubjectKind::Output),
];

const CHANGES: [(&str, Change); 11] = [
    ("raised", Change::Raised),
    ("updated", Change::Updated),
    ("silenced", Change::Silenced),
    ("silence ended", Change::SilenceEnded),
    ("escalated", Change::Escalated),
    ("acknowledged", Change::Acknowledged),
    ("unknown", Change::Unknown),
    ("ended", Change::Ended),
    ("returned", Change::Returned),
    ("worsened", Change::Worsened),
    ("removed", Change::Removed),
];

/// The name of a transition, as documents and programs have it.
pub fn change_name(change: Change) -> &'static str {
    CHANGES
        .iter()
        .find(|(_, c)| *c == change)
        .map_or("", |(name, _)| name)
}

fn named<T: Copy>(table: &[(&str, T)], name: &str) -> Option<T> {
    table.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
}

fn priority(text: &str) -> bool {
    named(&PRIORITIES, text).is_some()
}

fn subject(text: &str) -> bool {
    named(&SUBJECTS, text).is_some()
}

fn change(text: &str) -> bool {
    named(&CHANGES, text).is_some()
}

fn kind(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

/// A program or an argument: any text that a program can be given.
fn word(text: &str) -> bool {
    !text.contains('\0')
}

const fn list(pattern: &'static str, check: fn(&str) -> bool) -> Holds {
    Holds::List {
        pattern,
        check,
        max: 64,
    }
}

/// What a rule document is made of.
pub const DOCUMENT: DocumentType = DocumentType {
    title: "action",
    fields: &[
        field("name", text("^.{1,64}$", label), "What the crew calls it.", Doc::new("rule", "Shown for the rule; it changes nothing the rule does.").absent("the name of the file")),
        or(
            Literal::Bool(true),
            field("enabled", Holds::Bool, "Whether it runs.", Doc::new("rule", "A rule that is off takes no alert. It also replaces the built-in rule with the same file name.")),
        ),
        field(
            "priorities",
            list("^(emergency|alarm|warning|caution)$", priority),
            "The priorities it takes; all when absent.", Doc::new("alerts taken", "Limits the rule to alerts of these priorities.").absent("alerts of every priority").related(&["kinds", "subjects"])),
        field(
            "kinds",
            list("^[a-z0-9._-]+$", kind),
            "The kinds it takes, or their start up to a dot; all when absent.", Doc::new("alerts taken", "Limits the rule to these kinds of alert; a name that ends in a dot takes every kind that starts with it.").absent("every kind of alert").related(&["priorities", "subjects"])),
        field(
            "subjects",
            list("^(own-vessel|source|target|instance|output)$", subject),
            "What the alerts it takes are about; all when absent.", Doc::new("alerts taken", "Limits the rule to alerts about these things.").absent("alerts about anything").related(&["priorities", "kinds"])),
        field(
            "on",
            list(
                "^(raised|updated|silenced|silence ended|escalated|acknowledged|unknown|ended|returned|worsened|removed)$",
                change,
            ),
            "The transitions it runs on; raised, returned, escalated, worsened and silence ended when absent.", Doc::new("alerts taken", "Which changes of an alert run the rule.").absent("raised, returned, escalated, worsened and silence ended").related(&["repeat"])),
        required(
            "action",
            Holds::Choice(&["sound", "command"]),
            "What it does.", Doc::new("what it does", "Sound plays the tone of the alert's priority; command runs a program.").related(&["command"])),
        field(
            "command",
            list("^[^\\u0000]*$", word),
            "command: the program and its arguments.", Doc::new("what it does", "The program to run and its arguments. It is needed for the command action and refused for sound.").absent("nothing is run, which is right for sound").related(&["action"])),
        field(
            "repeat",
            Holds::Integer { min: 2, max: 3600 },
            "Seconds between runs while the alert asks for attention; once when absent.", Doc::new("what it does", "Runs the action again at this interval while the alert asks for attention. Shorter repeats more often.").absent("it runs once").related(&["on"])),
    ],
    tables: &[],
};

fn rule_id(text: &str) -> bool {
    (1..=32).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The rule that the document with this id describes, or everything that is wrong with it, each as
/// `field: why`.
pub fn read(id: &str, text: &str) -> Result<Rule, Vec<String>> {
    if !rule_id(id) {
        return Err(vec![
            "id: the name of the file is 1 to 32 ASCII letters, digits, - or _".to_owned(),
        ]);
    }
    let fields = DOCUMENT.parse(text)?.fields;
    let command = fields.list("command").map(<[String]>::to_vec);
    let action = match (fields.text("action"), command) {
        (Some("sound"), None) => Action::Sound,
        (Some("sound"), Some(_)) => {
            return Err(vec!["command: only for the command action".to_owned()]);
        }
        (_, Some(words)) if words.first().is_some_and(|program| !program.is_empty()) => {
            Action::Command(words)
        }
        _ => return Err(vec!["command: a program is needed".to_owned()]),
    };
    Ok(Rule {
        id: id.to_owned(),
        label: fields.text("name").unwrap_or(id).to_owned(),
        enabled: fields.yes("enabled").unwrap_or(true),
        priorities: fields
            .list("priorities")
            .map(|l| l.iter().filter_map(|n| named(&PRIORITIES, n)).collect()),
        kinds: fields.list("kinds").map(<[String]>::to_vec),
        subjects: fields
            .list("subjects")
            .map(|l| l.iter().filter_map(|n| named(&SUBJECTS, n)).collect()),
        on: fields.list("on").map_or_else(default_on, |l| {
            l.iter().filter_map(|n| named(&CHANGES, n)).collect()
        }),
        action,
        repeat: fields
            .integer("repeat")
            .map(|s| Duration::from_secs(s.unsigned_abs())),
    })
}

/// What is in force after a reading.
#[derive(Debug, Default, PartialEq)]
pub struct Update {
    /// The rules, by id, the built-in ones included unless a good file has their id.
    pub rules: Vec<Rule>,
    /// What is wrong now and was not said after the reading before.
    pub problems: Vec<String>,
}

/// The documents as the readings of the directory show them, settled as connection documents are.
#[derive(Debug, Default)]
pub struct Files {
    settled: Settled,
    /// The last good form of each rule.
    good: BTreeMap<String, Rule>,
    said: BTreeSet<String>,
}

impl Files {
    /// Takes the next reading.
    pub fn update(&mut self, reading: Reading) -> Update {
        self.settled.update(reading);
        let settled = self.settled.files();
        self.good.retain(|id, _| settled.contains_key(id));
        let mut problems = Vec::new();
        let mut problem = |id: &str, why: &str| {
            problems.push(format!("{DIRECTORY}/{id}.toml: {why}"));
        };
        for (number, (id, file)) in settled.iter().enumerate() {
            if number >= MAX_DOCUMENTS {
                problem(id, "not applied: there are more than 64 actions");
                self.good.remove(id);
                continue;
            }
            match file.as_ref().map(|text| read(id, text)) {
                Ok(Ok(rule)) => {
                    self.good.insert(id.clone(), rule);
                }
                Ok(Err(found)) => found.iter().for_each(|why| problem(id, why)),
                Err(why) => problem(id, why),
            }
        }
        let mut rules: Vec<Rule> = self.good.values().cloned().collect();
        rules.extend(
            default_rules()
                .into_iter()
                .filter(|rule| !self.good.contains_key(&rule.id)),
        );
        rules.sort_by(|a, b| a.id.cmp(&b.id));
        let new = problems
            .iter()
            .filter(|p| !self.said.contains(*p))
            .cloned()
            .collect();
        self.said = problems.into_iter().collect();
        Update {
            rules,
            problems: new,
        }
    }
}

#[cfg(test)]
mod tests;
