//! Limit documents (SPEC-0110): one file for each limit in `limits/` of the data directory. Pure but
//! for what [`crate::inputs::documents`] reads.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use config::document::DocumentType;
use config::{Kind as Holds, Literal};
use engine_api::{Key, LimitBound, LimitRefused, LimitSetting, Priority};
use navcore::limits::{Bound, Limit};

use crate::inputs::documents::{
    MAX_DOCUMENTS, Reading, Settled, field, label, or, read_folder, replace, required, text,
};

/// The folder of the documents in the data directory.
pub const DIRECTORY: &str = "limits";

/// The largest number a limit or a margin can be.
const HUGE: f64 = 1e15;

fn path(text: &str) -> bool {
    Key::own(text).is_ok()
}

const fn number(min: f64) -> Holds {
    Holds::Number {
        unit: "SI",
        min,
        max: HUGE,
    }
}

/// What a limit document is made of.
pub const DOCUMENT: DocumentType = DocumentType {
    title: "limit",
    fields: &[
        required(
            "path",
            text("^[a-zA-Z0-9.]+$", path),
            "A number of the own vessel, such as environment.depth.belowKeel.",
        ),
        field(
            "below",
            number(-HUGE),
            "Less than this is past the limit, in SI units.",
        ),
        field(
            "above",
            number(-HUGE),
            "More than this is past the limit, in SI units.",
        ),
        or(
            Literal::Text("alarm"),
            field(
                "priority",
                Holds::Choice(&["alarm", "warning", "caution"]),
                "How urgent the alert is.",
            ),
        ),
        or(
            Literal::Integer(5),
            field(
                "delay",
                Holds::Integer { min: 0, max: 600 },
                "Seconds past the limit before the alert.",
            ),
        ),
        or(
            Literal::Integer(0),
            field(
                "margin",
                number(0.0),
                "How far back over the limit ends the alert.",
            ),
        ),
        or(
            Literal::Bool(false),
            field(
                "magnitude",
                Holds::Bool,
                "Whether the absolute value is compared.",
            ),
        ),
    ],
    tables: &[],
};

/// The limit that the document of this name describes, or everything that is wrong with it, each as
/// `field: why`.
pub fn read(name: &str, text: &str) -> Result<Limit, Vec<String>> {
    if !label(name) {
        return Err(vec![
            "the name of the file is 1 to 64 characters".to_owned(),
        ]);
    }
    let fields = DOCUMENT.parse(text)?.fields;
    let bound = match (fields.number("below"), fields.number("above")) {
        (Some(below), None) => Bound::Below(below),
        (None, Some(above)) => Bound::Above(above),
        _ => return Err(vec!["below, above: exactly one is needed".to_owned()]),
    };
    let priority = match fields.text("priority") {
        Some("warning") => Priority::Warning,
        Some("caution") => Priority::Caution,
        _ => Priority::Alarm,
    };
    Ok(Limit {
        name: name.to_owned(),
        path: fields.text("path").unwrap_or_default().to_owned(),
        bound,
        priority,
        delay: Duration::from_secs(fields.integer("delay").unwrap_or(5).unsigned_abs()),
        margin: fields.number("margin").unwrap_or(0.0),
        magnitude: fields.yes("magnitude").unwrap_or(false),
    })
}

/// A limit as a client reads it.
pub fn setting(limit: &Limit) -> LimitSetting {
    LimitSetting {
        name: limit.name.clone(),
        path: limit.path.clone(),
        bound: match limit.bound {
            Bound::Below(number) => LimitBound::Below(number),
            Bound::Above(number) => LimitBound::Above(number),
        },
        priority: limit.priority,
        delay: limit.delay,
        margin: limit.margin,
        magnitude: limit.magnitude,
    }
}

/// The field of the document that says which side is past, and its number.
fn bound(bound: LimitBound) -> (&'static str, f64) {
    match bound {
        LimitBound::Below(number) => ("below", number),
        LimitBound::Above(number) => ("above", number),
    }
}

/// The document that says `limit`.
fn document(limit: &LimitSetting) -> String {
    let (side, number) = bound(limit.bound);
    let priority = match limit.priority {
        Priority::Caution => "caution",
        Priority::Warning => "warning",
        Priority::Alarm => "alarm",
        // Not one a limit can have: the reading refuses it.
        Priority::Emergency => "emergency",
    };
    format!(
        "schema = 1\npath = {:?}\n{side} = {number:?}\npriority = \"{priority}\"\ndelay = {}\n\
         margin = {:?}\nmagnitude = {}\n",
        limit.path,
        limit.delay.as_secs(),
        limit.margin,
        limit.magnitude,
    )
}

/// The names of the documents in `data`, read or not.
fn names(data: &Path) -> Result<Vec<String>, LimitRefused> {
    let reading = read_folder(data, DIRECTORY)
        .map_err(|error| LimitRefused::NotWritten(error.to_string()))?;
    Ok(reading.into_keys().collect())
}

fn file(data: &Path, name: &str) -> PathBuf {
    data.join(DIRECTORY).join(format!("{name}.toml"))
}

/// Writes the document of `limit` in `data`, and gives its text.
pub fn write(data: &Path, limit: &LimitSetting) -> Result<String, LimitRefused> {
    let name = &limit.name;
    let names = names(data)?;
    let new = !names.contains(name);
    // What the reading of the document cannot name, or would not see.
    let mut wrong = Vec::new();
    // Only a plain word names a new file, so that nothing outside the folder is ever written. One
    // that differs only in case would be the same file on some disks.
    let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    if new && !(label(name) && name.bytes().all(plain)) {
        wrong.push("name: 1 to 64 ASCII letters, digits, - or _".to_owned());
    } else if new && names.iter().any(|known| known.eq_ignore_ascii_case(name)) {
        wrong.push("name: differs only in case from another limit".to_owned());
    }
    if !path(&limit.path) {
        wrong.push("path: not a path of the own vessel".to_owned());
    }
    let (side, number) = bound(limit.bound);
    if !number.is_finite() {
        wrong.push(format!("{side}: not a finite number"));
    }
    if !limit.margin.is_finite() {
        wrong.push("margin: not a finite number".to_owned());
    }
    if limit.delay.subsec_nanos() != 0 {
        wrong.push("delay: whole seconds".to_owned());
    }
    if !wrong.is_empty() {
        return Err(LimitRefused::Invalid(wrong));
    }
    let text = document(limit);
    read(name, &text).map_err(LimitRefused::Invalid)?;
    // Only the first documents by name run.
    let past = names.iter().position(|known| known == name);
    if (new && names.len() >= MAX_DOCUMENTS) || past.is_some_and(|at| at >= MAX_DOCUMENTS) {
        return Err(LimitRefused::TooMany);
    }
    let path = file(data, name);
    let written = std::fs::create_dir_all(data.join(DIRECTORY)).and_then(|()| {
        if new {
            create(&path, &text)
        } else {
            replace(&path, &text)
        }
    });
    written.map_err(|error| LimitRefused::NotWritten(error.to_string()))?;
    Ok(text)
}

/// Writes a new file in one step.
fn create(path: &Path, text: &str) -> io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    // Hidden, so that it is never read as a document.
    let part = path.with_file_name(format!(".{name}.part"));
    let written = File::create(&part).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    let renamed = written.and_then(|()| std::fs::rename(&part, path));
    if renamed.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    renamed
}

/// Deletes the document of the limit of this name in `data`.
pub fn remove(data: &Path, name: &str) -> Result<(), LimitRefused> {
    // Only a name that is in the folder, so that nothing outside it is ever deleted.
    if !names(data)?.iter().any(|known| known == name) {
        return Err(LimitRefused::NoLimit);
    }
    std::fs::remove_file(file(data, name))
        .map_err(|error| LimitRefused::NotWritten(error.to_string()))
}

/// What is in force after a reading.
#[derive(Debug, Default, PartialEq)]
pub struct Update {
    /// The limits, by name.
    pub limits: Vec<Limit>,
    /// The documents that no limit runs from, since none could be read.
    pub unread: Vec<String>,
    /// What is wrong now and was not said after the reading before.
    pub problems: Vec<String>,
}

/// The documents as the readings of the folder show them, settled as connection documents are.
#[derive(Debug, Default)]
pub struct Files {
    settled: Settled,
    /// The last good form of each limit.
    good: BTreeMap<String, Limit>,
    said: BTreeSet<String>,
}

impl Files {
    /// Takes the next reading.
    pub fn update(&mut self, reading: Reading) -> Update {
        self.settled.update(reading);
        self.judge()
    }

    /// Takes what the engine has written or deleted itself, which counts at once.
    pub fn put(&mut self, name: &str, text: Option<String>) -> Update {
        self.settled.put(name, text.map(Ok));
        self.judge()
    }

    fn judge(&mut self) -> Update {
        let settled = self.settled.files();
        self.good.retain(|name, _| settled.contains_key(name));
        let mut problems = Vec::new();
        let mut problem = |name: &str, why: &str| {
            problems.push(format!("{DIRECTORY}/{name}.toml: {why}"));
        };
        for (number, (name, file)) in settled.iter().enumerate() {
            if number >= MAX_DOCUMENTS {
                problem(name, "not applied: there are more than 64 limits");
                self.good.remove(name);
                continue;
            }
            match file.as_ref().map(|text| read(name, text)) {
                Ok(Ok(limit)) => {
                    self.good.insert(name.clone(), limit);
                }
                Ok(Err(found)) => found.iter().for_each(|why| problem(name, why)),
                Err(why) => problem(name, why),
            }
        }
        let unread = settled
            .keys()
            .take(MAX_DOCUMENTS)
            .filter(|name| !self.good.contains_key(*name))
            .cloned()
            .collect();
        let new = problems
            .iter()
            .filter(|p| !self.said.contains(*p))
            .cloned()
            .collect();
        self.said = problems.into_iter().collect();
        Update {
            limits: self.good.values().cloned().collect(),
            unread,
            problems: new,
        }
    }
}

#[cfg(test)]
mod tests;
