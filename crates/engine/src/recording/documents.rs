//! Recording documents (SPEC-0095): one file for each recording in the data directory, and the built-in
//! recording that runs without one. Pure but for what [`crate::inputs::documents`] reads.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use config::document::DocumentType;
use config::{Kind as Holds, Literal};
use engine_api::Path;

pub use crate::inputs::documents::Reading;
use crate::inputs::documents::{MAX_DOCUMENTS, Settled, field, label, or, required, text};

/// The path that every track records.
const POSITION: &str = "navigation.position";

/// The folder of the documents in the data directory.
pub const DIRECTORY: &str = "recordings";

/// The id of the recording that runs without a file.
pub const DEFAULT_ID: &str = "default";

/// The interval of a track that says none.
const INTERVAL: i64 = 10;
/// The time in one file that says none.
const SEGMENT: i64 = 3600;
/// The bytes of a recording that says no limit.
const LIMIT: i64 = 1_000_000_000;

/// The paths of a track that names none.
const DEFAULT_PATHS: [&str; 14] = [
    POSITION,
    "navigation.courseOverGroundTrue",
    "navigation.speedOverGround",
    "navigation.headingTrue",
    "navigation.headingMagnetic",
    "navigation.speedThroughWater",
    "environment.depth.belowTransducer",
    "environment.wind.angleApparent",
    "environment.wind.speedApparent",
    "environment.wind.angleTrueWater",
    "environment.wind.speedTrue",
    "environment.wind.directionTrue",
    "environment.wind.speedOverGround",
    "navigation.courseRhumbline.crossTrackError",
];

/// The interval of a track that says none.
pub fn default_interval() -> Duration {
    Duration::from_secs(INTERVAL.unsigned_abs())
}

/// [`DEFAULT_PATHS`].
pub fn default_paths() -> Vec<String> {
    DEFAULT_PATHS.iter().map(|&path| path.to_owned()).collect()
}

/// What a recording keeps, and in which form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Detail {
    /// Every NMEA 2000 frame, as a `candump` log.
    Candump,
    /// Every sentence, behind a tag block.
    Nmea0183,
    /// The values of these paths, at this interval, as CSV; the position always among them.
    Track {
        /// Between two rows.
        interval: Duration,
        /// The columns.
        paths: Vec<String>,
    },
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
    pub detail: Detail,
}

/// The recording that runs when no file has its id.
pub fn default_recording() -> Recording {
    Recording {
        id: DEFAULT_ID.to_owned(),
        label: DEFAULT_ID.to_owned(),
        enabled: true,
        connections: None,
        segment: Duration::from_secs(SEGMENT.unsigned_abs()),
        limit: LIMIT.unsigned_abs(),
        compress: false,
        detail: Detail::Track {
            interval: Duration::from_secs(INTERVAL.unsigned_abs()),
            paths: default_paths(),
        },
    }
}

pub fn connection_id(text: &str) -> bool {
    (1..=32).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn path(text: &str) -> bool {
    Path::new(text).is_ok()
}

/// What a recording document is made of.
pub const DOCUMENT: DocumentType = DocumentType {
    title: "recording",
    fields: &[
        field("name", text("^.{1,64}$", label), "What the crew calls it."),
        required(
            "detail",
            Holds::Choice(&["full", "track"]),
            "Everything received, or values at an interval.",
        ),
        required(
            "format",
            Holds::Choice(&["candump", "nmea0183", "csv"]),
            "full: candump or nmea0183; track: csv.",
        ),
        or(
            Literal::Bool(true),
            field("enabled", Holds::Bool, "Whether it records."),
        ),
        field(
            "connections",
            Holds::List {
                pattern: "^[A-Za-z0-9_-]{1,32}$",
                check: connection_id,
                max: 64,
            },
            "The connections it records; all when absent.",
        ),
        field(
            "interval",
            Holds::Integer { min: 1, max: 3600 },
            "track: seconds between rows, 10 when absent.",
        ),
        field(
            "paths",
            Holds::List {
                pattern: "^[A-Za-z0-9_.]+$",
                check: path,
                max: 256,
            },
            "track: the Signal K paths recorded besides the position; a navigation set when absent.",
        ),
        or(
            Literal::Integer(SEGMENT),
            field(
                "segment",
                Holds::Integer {
                    min: 60,
                    max: 86_400,
                },
                "Seconds in one file.",
            ),
        ),
        or(
            Literal::Integer(LIMIT),
            field(
                "limit",
                Holds::Integer {
                    min: 10_000_000,
                    max: 1_000_000_000_000,
                },
                "The most bytes its files take; the oldest goes first.",
            ),
        ),
        field(
            "compress",
            Holds::Bool,
            "Whether closed files are gzip; yes for full and no for a track when absent.",
        ),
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
    let mut problems = Vec::new();
    let seconds = |name: &str, or: i64| {
        Duration::from_secs(fields.integer(name).unwrap_or(or).unsigned_abs())
    };
    let track = fields.text("detail") == Some("track");
    let detail = match (track, fields.text("format")) {
        (false, Some("candump")) => Some(Detail::Candump),
        (false, Some("nmea0183")) => Some(Detail::Nmea0183),
        (true, Some("csv")) => {
            let mut paths = fields
                .list("paths")
                .map_or_else(default_paths, <[String]>::to_vec);
            // A track without the position would be none.
            if !paths.iter().any(|p| p == POSITION) {
                paths.insert(0, POSITION.to_owned());
            }
            Some(Detail::Track {
                interval: seconds("interval", INTERVAL),
                paths,
            })
        }
        _ => {
            problems.push("format: not a format of this detail".to_owned());
            None
        }
    };
    if !track {
        for name in ["interval", "paths"] {
            if fields.given().contains(&name) {
                problems.push(format!("{name}: only for a track"));
            }
        }
    }
    match detail {
        Some(detail) if problems.is_empty() => Ok(Recording {
            id: id.to_owned(),
            label: fields.text("name").unwrap_or(id).to_owned(),
            enabled: fields.yes("enabled").unwrap_or(true),
            connections: fields.list("connections").map(<[String]>::to_vec),
            segment: seconds("segment", SEGMENT),
            limit: fields.integer("limit").unwrap_or(LIMIT).unsigned_abs(),
            compress: fields.yes("compress").unwrap_or(!track),
            detail,
        }),
        _ => Err(problems),
    }
}

/// What is in force after a reading.
#[derive(Debug, Default, PartialEq)]
pub struct Update {
    /// The recordings, by id, the built-in one included unless a file has its id.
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
        let mut recordings: Vec<Recording> = self.good.values().cloned().collect();
        if !self.good.contains_key(DEFAULT_ID) {
            recordings.push(default_recording());
            recordings.sort_by(|a, b| a.id.cmp(&b.id));
        }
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
