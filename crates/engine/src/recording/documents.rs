//! Recording documents (SPEC-0095): one file for each recording in the data directory. Pure but for what [`crate::inputs::documents`] reads.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use config::document::DocumentType;
use config::reference::Doc;
use config::{Kind as Holds, Literal};

pub use crate::inputs::documents::Reading;
use crate::inputs::documents::{MAX_DOCUMENTS, Settled, field, label, or, required, text};

/// The folder of the documents in the data directory.
pub const DIRECTORY: &str = "recordings";

/// The time in one file that says none.
const SEGMENT: i64 = 3600;
/// The bytes of a recording that says no limit.
const LIMIT: i64 = 1_000_000_000;

/// In which form a recording keeps what was received.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Every NMEA 2000 frame, as a `candump` log.
    Candump,
    /// Every sentence, behind a tag block.
    Nmea0183,
}

/// One recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recording {
    /// The name of its file.
    pub id: String,
    /// What the crew calls it.
    pub label: String,
    /// Whether it records.
    pub enabled: bool,
    /// The connections it records; all of them when there is no list.
    pub connections: Option<Vec<String>>,
    /// The time in one file.
    pub segment: Duration,
    /// The most bytes its files take.
    pub limit: u64,
    /// Whether its closed files are compressed.
    pub compress: bool,
    /// What it keeps.
    pub format: Format,
}

pub fn connection_id(text: &str) -> bool {
    (1..=32).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// What a recording document is made of.
pub const DOCUMENT: DocumentType = DocumentType {
    title: "recording",
    fields: &[
        field("name", text("^.{1,64}$", label), "What the crew calls it.", Doc::new("recording", "Shown for the recording; it changes nothing that is kept.").absent("the name of the file")),
        required(
            "format",
            Holds::Choice(&["candump", "nmea0183"]),
            "candump for NMEA 2000, nmea0183 for sentences.", Doc::new("what is kept", "Whether the recording keeps NMEA 2000 frames or sentences.")),
        or(
            Literal::Bool(true),
            field("enabled", Holds::Bool, "Whether it records.", Doc::new("recording", "A recording that is off writes nothing.")),
        ),
        field(
            "connections",
            Holds::List {
                pattern: "^[A-Za-z0-9_-]{1,32}$",
                check: connection_id,
                max: 64,
            },
            "The connections it records; all when absent.", Doc::new("what is kept", "Limits the recording to what arrives on these connections.").absent("all connections")),
        or(
            Literal::Integer(SEGMENT),
            field(
                "segment",
                Holds::Integer {
                    min: 60,
                    max: 86_400,
                },
                "Seconds in one file.", Doc::new("files", "A new file is started this often. Shorter makes more and smaller files.").related(&["limit"])),
        ),
        or(
            Literal::Integer(LIMIT),
            field(
                "limit",
                Holds::Integer {
                    min: 10_000_000,
                    max: 1_000_000_000_000,
                },
                "The most bytes its files take; the oldest goes first.", Doc::new("files", "When the files of the recording use more than this, the oldest is deleted. Larger keeps a longer history.").related(&["segment", "compress"])),
        ),
        field(
            "compress",
            Holds::Bool,
            "Whether closed files are gzip; yes when absent.", Doc::new("files", "Compresses a file with gzip once it is closed, which fits more history under limit.").usual(Literal::Bool(true)).related(&["limit"])),
    ],
    tables: &[],
};

/// The recording that the document with this id describes, or everything that is wrong with it, each
/// as `field: why`.
pub fn read(id: &str, text: &str) -> Result<Recording, Vec<String>> {
    if !connection_id(id) {
        return Err(vec![
            "id: the name of the file is 1 to 32 ASCII letters, digits, - or _".to_owned(),
        ]);
    }
    let document = DOCUMENT.parse(text)?;
    let fields = &document.fields;
    let format = match fields.text("format") {
        Some("candump") => Format::Candump,
        _ => Format::Nmea0183,
    };
    let segment = fields.integer("segment").unwrap_or(SEGMENT);
    Ok(Recording {
        id: id.to_owned(),
        label: fields.text("name").unwrap_or(id).to_owned(),
        enabled: fields.yes("enabled").unwrap_or(true),
        connections: fields.list("connections").map(<[String]>::to_vec),
        segment: Duration::from_secs(segment.unsigned_abs()),
        limit: fields.integer("limit").unwrap_or(LIMIT).unsigned_abs(),
        compress: fields.yes("compress").unwrap_or(true),
        format,
    })
}

/// What is in force after a reading.
#[derive(Debug, Default, PartialEq)]
pub struct Update {
    /// The recordings, by id.
    pub recordings: Vec<Recording>,
    /// What is wrong now and was not said after the reading before.
    pub problems: Vec<String>,
}

/// The documents as the readings of the directory show them, settled as connection documents are.
#[derive(Debug, Default)]
pub struct Files {
    settled: Settled,
    /// The last good form of each recording.
    good: BTreeMap<String, Recording>,
    said: BTreeSet<String>,
}

impl Files {
    /// Takes the next reading; `connections` are the ids that a recording may name.
    pub fn update(&mut self, reading: Reading, connections: &[String]) -> Update {
        self.settled.update(reading);
        let settled = self.settled.files();
        self.good.retain(|id, _| settled.contains_key(id));
        let mut problems = Vec::new();
        let mut problem = |id: &str, why: &str| {
            problems.push(format!("{DIRECTORY}/{id}.toml: {why}"));
        };
        for (number, (id, file)) in settled.iter().enumerate() {
            if number >= MAX_DOCUMENTS {
                problem(id, "not applied: there are more than 64 recordings");
                self.good.remove(id);
                continue;
            }
            match file.as_ref().map(|text| read(id, text)) {
                Ok(Ok(recording)) => {
                    self.good.insert(id.clone(), recording);
                }
                Ok(Err(found)) => found.iter().for_each(|why| problem(id, why)),
                Err(why) => problem(id, why),
            }
        }
        for recording in self.good.values() {
            for wanted in recording.connections.iter().flatten() {
                if !connections.contains(wanted) {
                    problem(
                        &recording.id,
                        &format!("connections: there is no connection {wanted}"),
                    );
                }
            }
        }
        let recordings: Vec<Recording> = self.good.values().cloned().collect();
        let new = problems
            .iter()
            .filter(|p| !self.said.contains(*p))
            .cloned()
            .collect();
        self.said = problems.into_iter().collect();
        Update {
            recordings,
            problems: new,
        }
    }
}

#[cfg(test)]
mod tests;
