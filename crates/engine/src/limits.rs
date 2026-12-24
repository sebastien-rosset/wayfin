//! Limit documents (SPEC-0110): one file for each limit in `limits/` of the data directory. Pure but
//! for what [`crate::inputs::documents`] reads.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use config::document::DocumentType;
use config::{Kind as Holds, Literal};
use engine_api::{Key, Priority};
use navcore::limits::{Bound, Limit};

use crate::inputs::documents::{MAX_DOCUMENTS, Reading, Settled, field, label, or, required, text};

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
