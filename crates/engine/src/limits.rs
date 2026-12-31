//! Limit documents (SPEC-0110): one file for each limit in `limits/` of the data directory. Pure but
//! for what [`crate::inputs::documents`] reads.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use config::document::DocumentType;
use config::reference::Doc;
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

const fn angle() -> Holds {
    Holds::Number {
        unit: "rad",
        min: -TAU,
        max: TAU,
    }
}

/// What a limit document is made of.
pub const DOCUMENT: DocumentType = DocumentType {
    title: "limit",
    fields: &[
        required(
            "path",
            text("^[a-zA-Z0-9.]+$", path),
            "A number of the own vessel, such as environment.depth.belowKeel.", Doc::new("value", "The number of the own vessel that the limit watches. It decides which of the defaults of margin applies.").related(&["below", "above", "falls", "rises", "from"])),
        field(
            "below",
            number(-HUGE),
            "Less than this is past the limit, in SI units.", Doc::new("bound", "An alert is raised when the value stays under this for delay seconds. Larger alerts sooner. A limit states one kind of bound.").absent("no lower bound").related(&["above", "margin", "delay"])),
        field(
            "above",
            number(-HUGE),
            "More than this is past the limit, in SI units.", Doc::new("bound", "An alert is raised when the value stays over this for delay seconds. Smaller alerts sooner. A limit states one kind of bound.").absent("no upper bound").related(&["below", "margin", "delay"])),
        field(
            "falls",
            number(0.0),
            "A fall of more than this within `over` is past the limit, in SI units.", Doc::new("bound", "An alert is raised when the value drops by more than this within over. Smaller alerts on smaller drops.").absent("falls are not watched").related(&["over", "rises"])),
        field(
            "rises",
            number(0.0),
            "A rise of more than this within `over` is past the limit, in SI units.", Doc::new("bound", "An alert is raised when the value climbs by more than this within over. Smaller alerts on smaller climbs.").absent("rises are not watched").related(&["over", "falls"])),
        field(
            "over",
            Holds::Integer {
                min: 60,
                max: 21_600,
            },
            "The seconds that `falls` and `rises` look back.", Doc::new("bound", "How far back falls and rises compare with. Longer also catches slower changes.").absent("there is nothing to look back over").related(&["falls", "rises"])),
        field(
            "from",
            angle(),
            "With `to`: an angle outside the arc clockwise from `from` to `to` is past the limit, in radians.", Doc::new("bound", "The start of the arc of allowed angles, which runs clockwise to to. An alert is raised when the angle is outside it.").absent("no arc is watched").related(&["to"])),
        field("to", angle(), "Where the arc of `from` ends, in radians.", Doc::new("bound", "The end of the arc of allowed angles that starts at from.").absent("no arc is watched").related(&["from"])),
        or(
            Literal::Text("alarm"),
            field(
                "priority",
                Holds::Choice(&["alarm", "warning", "caution"]),
                "How urgent the alert is.", Doc::new("alert", "How urgent the raised alert is, which decides how it sounds and which rules take it.")),
        ),
        or(
            Literal::Integer(5),
            field(
                "delay",
                Holds::Integer { min: 0, max: 600 },
                "Seconds past the limit before the alert.", Doc::new("alert", "The value must stay past the limit this long before the alert. Longer ignores brief excursions and warns later.")),
        ),
        field(
            "margin",
            number(0.0),
            "How far back inside the limit the value must come to end the alert.",
            Doc::new("alert", "The value must come back this far inside the limit before the alert ends. Larger stops an alert from ending and returning as the value wavers.").absent("0.3 m on a depth, 2 kn on a wind speed, 5 degrees on an angle (a quarter of the arc if less), 2 K on a temperature, 100 Pa on outside pressure, 5% of a fall or rise, else 5% of the limit"),
        ),
        or(
            Literal::Bool(false),
            field(
                "magnitude",
                Holds::Bool,
                "Whether the absolute value is compared.", Doc::new("value", "Compares the value without its sign, so that one limit covers both sides, as for a rate of turn or a cross-track error.")),
        ),
    ],
    tables: &[],
};

fn wrong(why: &str) -> Vec<String> {
    vec![why.to_owned()]
}

/// Whether the last part of a path names an angle.
fn is_angle(path: &str) -> bool {
    let last = path.rsplit('.').next().unwrap_or(path);
    ["heading", "courseOverGround", "roll", "pitch", "yaw"]
        .iter()
        .any(|start| last.starts_with(start))
        || last.contains("angle")
        || last.contains("Angle")
}

/// The margin of a limit that names none (SPEC-0110), so that a value that hovers at the limit
/// is one alert.
fn default_margin(path: &str, bound: Bound) -> f64 {
    let angle = 5f64.to_radians();
    let last = path.rsplit('.').next().unwrap_or(path).to_ascii_lowercase();
    match bound {
        Bound::Outside { from, to } => angle.min((to - from).rem_euclid(TAU) / 4.0),
        Bound::Falls { by, .. } | Bound::Rises { by, .. } => by * 0.05,
        Bound::Below(_) | Bound::Above(_) if path.starts_with("environment.depth.") => 0.3,
        Bound::Below(_) | Bound::Above(_) if path.starts_with("environment.wind.speed") => {
            2.0 * 1852.0 / 3600.0
        }
        Bound::Below(_) | Bound::Above(_) if is_angle(path) => angle,
        // Counted from far below what is read, so a share of the limit would be far too much.
        Bound::Below(_) | Bound::Above(_) if last.ends_with("temperature") => 2.0,
        Bound::Below(_) | Bound::Above(_) if path == "environment.outside.pressure" => 100.0,
        Bound::Below(limit) | Bound::Above(limit) => limit.abs() * 0.05,
    }
}

/// The limit that the document of this name describes, or everything that is wrong with it, each as
/// `field: why`.
pub fn read(name: &str, text: &str) -> Result<Limit, Vec<String>> {
    if !label(name) {
        return Err(vec![
            "the name of the file is 1 to 64 characters".to_owned(),
        ]);
    }
    let fields = DOCUMENT.parse(text)?.fields;
    let over = fields
        .integer("over")
        .map(|s| Duration::from_secs(s.unsigned_abs()));
    let sides = (
        fields.number("below"),
        fields.number("above"),
        fields.number("falls"),
        fields.number("rises"),
        (fields.number("from"), fields.number("to")),
    );
    let bound = match sides {
        (Some(below), None, None, None, (None, None)) => Bound::Below(below),
        (None, Some(above), None, None, (None, None)) => Bound::Above(above),
        (None, None, Some(by), None, (None, None)) => Bound::Falls {
            by,
            over: over.ok_or_else(|| wrong("over: needed with falls"))?,
        },
        (None, None, None, Some(by), (None, None)) => Bound::Rises {
            by,
            over: over.ok_or_else(|| wrong("over: needed with rises"))?,
        },
        (None, None, None, None, (Some(from), Some(to))) => Bound::Outside { from, to },
        _ => {
            return Err(wrong(
                "below, above, falls, rises, from and to: exactly one of them, or from with to",
            ));
        }
    };
    let path = fields.text("path").unwrap_or_default();
    let margin = fields
        .number("margin")
        .unwrap_or_else(|| default_margin(path, bound));
    let magnitude = fields.yes("magnitude").unwrap_or(false);
    let rate = matches!(bound, Bound::Falls { .. } | Bound::Rises { .. });
    if over.is_some() && !rate {
        return Err(wrong("over: only with falls or rises"));
    }
    if magnitude && !matches!(bound, Bound::Below(_) | Bound::Above(_)) {
        return Err(wrong("magnitude: only with below or above"));
    }
    match bound {
        Bound::Falls { by, .. } | Bound::Rises { by, .. } if by <= 0.0 => {
            return Err(wrong("falls, rises: more than 0"));
        }
        Bound::Falls { by, .. } | Bound::Rises { by, .. } if margin > by => {
            return Err(wrong("margin: not more than the fall or rise"));
        }
        Bound::Outside { from, to } => {
            let width = (to - from).rem_euclid(TAU);
            if width == 0.0 {
                return Err(wrong("from, to: two different directions"));
            }
            if 2.0 * margin > width {
                return Err(wrong("margin: not more than half the arc"));
            }
        }
        _ => {}
    }
    let priority = match fields.text("priority") {
        Some("warning") => Priority::Warning,
        Some("caution") => Priority::Caution,
        _ => Priority::Alarm,
    };
    Ok(Limit {
        name: name.to_owned(),
        path: path.to_owned(),
        bound,
        priority,
        delay: Duration::from_secs(fields.integer("delay").unwrap_or(5).unsigned_abs()),
        margin,
        magnitude,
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
            Bound::Falls { by, over } => LimitBound::Falls { by, over },
            Bound::Rises { by, over } => LimitBound::Rises { by, over },
            Bound::Outside { from, to } => LimitBound::Outside { from, to },
        },
        priority: limit.priority,
        delay: limit.delay,
        margin: Some(limit.margin),
        magnitude: limit.magnitude,
    }
}

/// The fields of the document that say what is past, each with its number, and the time of a rate.
fn bound(bound: LimitBound) -> (Vec<(&'static str, f64)>, Option<Duration>) {
    match bound {
        LimitBound::Below(number) => (vec![("below", number)], None),
        LimitBound::Above(number) => (vec![("above", number)], None),
        LimitBound::Falls { by, over } => (vec![("falls", by)], Some(over)),
        LimitBound::Rises { by, over } => (vec![("rises", by)], Some(over)),
        LimitBound::Outside { from, to } => (vec![("from", from), ("to", to)], None),
    }
}

/// The document that says `limit`.
fn document(limit: &LimitSetting) -> String {
    let (numbers, over) = bound(limit.bound);
    let mut bounds: String = numbers
        .iter()
        .map(|(field, number)| format!("{field} = {number:?}\n"))
        .collect();
    if let Some(over) = over {
        bounds += &format!("over = {}\n", over.as_secs());
    }
    let priority = match limit.priority {
        Priority::Caution => "caution",
        Priority::Warning => "warning",
        Priority::Alarm => "alarm",
        // Not one a limit can have: the reading refuses it.
        Priority::Emergency => "emergency",
    };
    let margin = limit
        .margin
        .map(|margin| format!("margin = {margin:?}\n"))
        .unwrap_or_default();
    format!(
        "schema = 1\npath = {:?}\n{bounds}priority = \"{priority}\"\ndelay = {}\n\
         {margin}magnitude = {}\n",
        limit.path,
        limit.delay.as_secs(),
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
    let (numbers, over) = bound(limit.bound);
    for (field, number) in numbers {
        if !number.is_finite() {
            wrong.push(format!("{field}: not a finite number"));
        }
    }
    if over.is_some_and(|over| over.subsec_nanos() != 0) {
        wrong.push("over: whole seconds".to_owned());
    }
    if limit.margin.is_some_and(|margin| !margin.is_finite()) {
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
