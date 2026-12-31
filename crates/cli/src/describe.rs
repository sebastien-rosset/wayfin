//! `describe`: what a setting or a document field means (SPEC-0250). It needs no data directory.

use std::io::{self, Write};

use engine_api::{Entry, ReferenceRead};

/// What is asked about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// The kinds.
    Kinds,
    /// The names and summaries of a kind.
    Kind(String),
    /// One whole entry.
    Entry(String, String),
    /// The entries that say a word.
    Find(String),
}

/// The request of the words after `describe`.
pub fn request(words: &[std::ffi::OsString]) -> Option<Request> {
    let words: Vec<&str> = words.iter().map(|w| w.to_str()).collect::<Option<_>>()?;
    Some(match words.as_slice() {
        [] => Request::Kinds,
        ["find"] => return None,
        ["find", word] => Request::Find((*word).to_owned()),
        [kind] => Request::Kind((*kind).to_owned()),
        [kind, name] => Request::Entry((*kind).to_owned(), (*name).to_owned()),
        _ => return None,
    })
}

/// The lines that answer a request, or what is unknown in it.
fn answer(reference: &impl ReferenceRead, request: &Request) -> Result<Vec<String>, String> {
    let entries = |kind: &str| {
        reference
            .entries(kind)
            .ok_or_else(|| format!("no such kind: {kind}"))
    };
    Ok(match request {
        Request::Kinds => reference.kinds().into_iter().map(str::to_owned).collect(),
        Request::Kind(kind) => by_topic(&entries(kind)?),
        Request::Entry(kind, name) => {
            let entry = entries(kind)?
                .into_iter()
                .find(|entry| entry.name == *name)
                .ok_or_else(|| format!("no such name in {kind}: {name}"))?;
            let mut lines = vec![
                format!("{kind} {name}"),
                entry.summary.to_owned(),
                entry.details.to_owned(),
            ];
            lines.extend(entry.facts());
            lines
        }
        Request::Find(word) => {
            let word = word.to_lowercase();
            let mut lines = Vec::new();
            for kind in reference.kinds() {
                for entry in entries(kind)? {
                    let says = |text: &str| text.to_lowercase().contains(&word);
                    if says(&entry.name) || says(entry.summary) || says(entry.details) {
                        lines.push(format!("{kind} {}: {}", entry.name, entry.summary));
                    }
                }
            }
            lines
        }
    })
}

/// Each name and summary under its topic.
fn by_topic(entries: &[Entry]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut topic = "";
    for entry in entries {
        if entry.topic != topic {
            topic = entry.topic;
            lines.push(format!("{topic}:"));
        }
        lines.push(format!("  {}: {}", entry.name, entry.summary));
    }
    lines
}

/// Prints the answer.
pub fn run(request: &Request) -> Result<(), String> {
    let lines = answer(&engine::reference(), request)?;
    let mut out = io::stdout().lock();
    for line in lines {
        // A closed output ends the printing and is no failure.
        if writeln!(out, "{line}").is_err() {
            break;
        }
    }
    Ok(())
}
