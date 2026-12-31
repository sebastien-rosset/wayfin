//! The reference of every setting and document field (SPEC-0250): the words live in the
//! declaration, and an entry is made from the same declaration that reading uses. Pure: no I/O.

use crate::document::{DocumentType, Field};
use crate::{Applies, Definition, Kind, Literal, quoted};

/// The longest summary.
const SUMMARY: usize = 100;

/// The kind of the registry's entries.
pub const SETTINGS: &str = "settings";

/// Which way a setting is safer (ADR-0017). The limit on the unsafe side is its floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Safer {
    /// More of it is safer, as of a clearance.
    Larger,
    /// Less of it is safer, as of the most wind.
    Smaller,
    /// Neither way is safer.
    Neither,
}

/// What a declaration says of itself, beside its name, kind, default and one-line summary.
#[derive(Debug, Clone, Copy)]
pub struct Doc {
    /// What it is listed under.
    pub topic: &'static str,
    /// What it changes, when, and what a larger or smaller value does.
    pub details: &'static str,
    /// Which way is safer.
    pub safer: Safer,
    /// Its value in Standard, where that is not what reading takes when nothing is stated.
    pub usual: Option<Literal>,
    /// What it means that nothing is stated, for one with no default.
    pub absent: &'static str,
    /// Names of other entries of the same kind.
    pub related: &'static [&'static str],
}

impl Doc {
    /// The topic and the details, with no safer side, no words for absence and no related entry.
    #[must_use]
    pub const fn new(topic: &'static str, details: &'static str) -> Self {
        Self {
            topic,
            details,
            safer: Safer::Neither,
            usual: None,
            absent: "",
            related: &[],
        }
    }

    /// With its safer side.
    #[must_use]
    pub const fn safer(self, safer: Safer) -> Self {
        Self { safer, ..self }
    }

    /// With the value of Standard there.
    #[must_use]
    pub const fn usual(self, value: Literal) -> Self {
        Self {
            usual: Some(value),
            ..self
        }
    }

    /// With what it means that nothing is stated.
    #[must_use]
    pub const fn absent(self, words: &'static str) -> Self {
        Self {
            absent: words,
            ..self
        }
    }

    /// With related entries.
    #[must_use]
    pub const fn related(self, names: &'static [&'static str]) -> Self {
        Self {
            related: names,
            ..self
        }
    }

    /// Its parts of a property of a JSON Schema, beside `description`.
    pub(crate) fn schema(&self) -> Vec<String> {
        let mut parts = vec![
            format!("\"x-topic\": {}", quoted(self.topic)),
            format!("\"x-details\": {}", quoted(self.details)),
        ];
        match self.safer {
            Safer::Larger => parts.push("\"x-safer\": \"larger\"".to_owned()),
            Safer::Smaller => parts.push("\"x-safer\": \"smaller\"".to_owned()),
            Safer::Neither => {}
        }
        if let Some(usual) = self.usual {
            parts.push(format!("\"x-usual\": {}", usual.json()));
        }
        if !self.absent.is_empty() {
            parts.push(format!("\"x-absent\": {}", quoted(self.absent)));
        }
        if !self.related.is_empty() {
            let names: Vec<String> = self.related.iter().map(|name| quoted(name)).collect();
            parts.push(format!("\"x-related\": [{}]", names.join(", ")));
        }
        parts
    }
}

/// The whole reference of one setting or field.
#[derive(Debug, Clone)]
pub struct Entry {
    /// `settings`, or the kind of document.
    pub kind: &'static str,
    /// The key, or the field with its table (`night.land`).
    pub name: String,
    /// What it is listed under.
    pub topic: &'static str,
    /// One line.
    pub summary: &'static str,
    /// What it changes, when, and what a larger or smaller value does.
    pub details: &'static str,
    /// Its type, unit and limits.
    pub value: Kind,
    /// Whether a document must state it.
    pub required: bool,
    /// What it is when nothing is stated; in a table of a profile, Standard's value there.
    pub default: Option<Literal>,
    /// What it means that nothing is stated, for one with no default.
    pub absent: &'static str,
    /// Which way is safer.
    pub safer: Safer,
    /// When a change takes effect; only of a setting of the registry.
    pub applies: Option<Applies>,
    /// Names of other entries of the same kind.
    pub related: &'static [&'static str],
}

fn entry(kind: &'static str, name: String, summary: &'static str, value: Kind, doc: Doc) -> Entry {
    Entry {
        kind,
        name,
        topic: doc.topic,
        summary,
        details: doc.details,
        value,
        required: false,
        default: doc.usual,
        absent: doc.absent,
        safer: doc.safer,
        applies: None,
        related: doc.related,
    }
}

/// The entries of the registry's definitions, by topic and then as declared.
#[must_use]
pub fn settings(definitions: &[Definition]) -> Vec<Entry> {
    let mut entries: Vec<Entry> = definitions
        .iter()
        .map(|d| {
            let made = entry(SETTINGS, d.key.to_owned(), d.description, d.kind, d.doc);
            Entry {
                default: d.doc.usual.or(d.default),
                applies: Some(d.applies),
                ..made
            }
        })
        .collect();
    entries.sort_by_key(|entry| entry.topic);
    entries
}

/// The entries of a kind of document, by topic and then as declared.
#[must_use]
pub fn document(kind: &'static str, of: &DocumentType) -> Vec<Entry> {
    let field = |table: &str, f: &Field| {
        let name = match table {
            "" => f.name.to_owned(),
            table => format!("{table}.{}", f.name),
        };
        let made = entry(kind, name, f.description, f.kind, f.doc);
        Entry {
            default: f.doc.usual.or(f.default),
            required: f.required,
            ..made
        }
    };
    let tables = of
        .tables
        .iter()
        .flat_map(|table| table.fields.iter().map(move |f| field(table.name, f)));
    let mut entries: Vec<Entry> = of
        .fields
        .iter()
        .map(|f| field("", f))
        .chain(tables)
        .collect();
    entries.sort_by_key(|entry| entry.topic);
    entries
}

/// What is wrong with the entries of one kind, each as `kind name: why`.
#[must_use]
pub fn check(entries: &[Entry]) -> Vec<String> {
    let mut problems = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        let mut wrong = |why: &str| {
            problems.push(format!("{} {}: {why}", entry.kind, entry.name));
        };
        if entry.topic.is_empty() {
            wrong("no topic");
        }
        if entry.summary.is_empty() {
            wrong("no summary");
        }
        if entry.summary.chars().count() > SUMMARY || entry.summary.contains('\n') {
            wrong("the summary is not one line of at most 100 characters");
        }
        if entry.details.is_empty() {
            wrong("no details");
        }
        if entry.default.is_none() && !entry.required && entry.absent.is_empty() {
            wrong("no default, and nothing says what that means");
        }
        if entries[..index]
            .iter()
            .any(|other| other.name == entry.name)
        {
            wrong("twice");
        }
        for related in entry.related {
            if !entries.iter().any(|other| other.name == *related) {
                wrong(&format!("related `{related}` is no entry of its kind"));
            }
        }
    }
    problems
}

/// A number as the reference writes it; the very large in powers of ten.
fn number(value: f64) -> String {
    if value.abs() >= 1e12 {
        format!("{value:e}")
    } else {
        value.to_string()
    }
}

impl Entry {
    /// Its type, with its unit and limits.
    fn kind_words(&self) -> String {
        match self.value {
            Kind::Bool => "true or false".to_owned(),
            Kind::Integer { min, max } => format!("whole number, {min} to {max}"),
            Kind::Number { unit, min, max } => {
                let (min, max) = (number(min), number(max));
                format!("number, {min} to {max} {unit}")
                    .trim_end()
                    .to_owned()
            }
            Kind::Text { pattern, .. } => format!("text matching `{pattern}`"),
            Kind::Choice(words) => format!("one of {}", words.join(", ")),
            Kind::List { pattern, max, .. } => {
                format!("at most {max} texts, each matching `{pattern}`")
            }
        }
    }

    /// Everything but the name, the summary and the details, one fact to a line.
    #[must_use]
    pub fn facts(&self) -> Vec<String> {
        let mut facts = vec![format!("Type: {}", self.kind_words())];
        if self.required {
            facts.push("Required".to_owned());
        }
        // Where words say what absence means, a value beside them is Standard's and no default.
        let label = if self.absent.is_empty() {
            "Default"
        } else {
            "In Standard"
        };
        match self.default {
            Some(Literal::Bool(value)) => facts.push(format!("{label}: {value}")),
            Some(Literal::Integer(value)) => facts.push(format!("{label}: {value}")),
            Some(Literal::Number(value)) => facts.push(format!("{label}: {}", number(value))),
            Some(Literal::Text(value)) => facts.push(format!("{label}: {value}")),
            None => {}
        }
        if !self.absent.is_empty() {
            facts.push(format!("Not stated: {}", self.absent));
        }
        match self.safer {
            Safer::Larger => facts.push("Safer: larger".to_owned()),
            Safer::Smaller => facts.push("Safer: smaller".to_owned()),
            Safer::Neither => {}
        }
        match self.applies {
            Some(Applies::AtOnce) => facts.push("A change applies: at once".to_owned()),
            Some(Applies::AfterRestart) => {
                facts.push("A change applies: after a restart".to_owned());
            }
            None => {}
        }
        if !self.related.is_empty() {
            facts.push(format!("Related: {}", self.related.join(", ")));
        }
        facts
    }
}

/// The page of one kind, as `docs/reference/` keeps it.
#[must_use]
pub fn markdown(kind: &str, entries: &[Entry]) -> String {
    let mut text = format!(
        "# {kind}\n\n<!-- Generated from the declarations (SPEC-0250). Change them, not this file. -->\n"
    );
    let mut topic = "";
    for entry in entries {
        if entry.topic != topic {
            topic = entry.topic;
            text.push_str(&format!("\n## {topic}\n"));
        }
        text.push_str(&format!(
            "\n### `{}`\n\n{}\n\n{}\n\n",
            entry.name, entry.summary, entry.details
        ));
        for fact in entry.facts() {
            text.push_str(&format!("- {fact}\n"));
        }
    }
    text
}

#[cfg(test)]
mod tests;
